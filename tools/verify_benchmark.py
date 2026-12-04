from __future__ import annotations

import hashlib
import json
import os
import re
import secrets
import shutil
import sys
import threading
import time
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Sequence

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from tools import native_staging, sample_manifest, verify_samples
from tools.verify_timed import (
    BOUNDED_STEP_START_ERROR_EXIT_CODE,
    BOUNDED_STEP_TIMEOUT_EXIT_CODE,
    StepOptions,
    run_bounded_step,
)

REPO_ROOT = Path(__file__).resolve().parent.parent
SAMPLES_DIR = REPO_ROOT / "samples"
WORKSPACE_ROOT = REPO_ROOT / "target" / "benchmark-workspace"
REPORT_DIR = REPO_ROOT / "target" / "benchmark-lane"
SCENARIO_REPORT_DIR = REPORT_DIR / "scenarios"
PERSIST_DIR = REPORT_DIR / "persist"
LANE_REPORT = REPORT_DIR / "report.json"
BENCHMARK_PROJECT_DIR = REPO_ROOT / "editor" / "Unitas.Benchmark"
BENCHMARK_DLL = BENCHMARK_PROJECT_DIR / "bin" / "Release" / "net8.0" / "Unitas.Benchmark.dll"
EDITOR_DLL = (
    REPO_ROOT / "editor" / "Unitas.Editor" / "bin" / "Release" / "net8.0" / "Unitas.Editor.dll"
)
SOLUTION = REPO_ROOT / "bridge" / "Unitas.sln"
RUNTIME_LIBRARY = REPO_ROOT / "target" / "debug" / "libunitas_runtime.dylib"
EDITOR_ABI_LIBRARY = REPO_ROOT / "target" / "debug" / "libunitas_editor_abi.dylib"
NATIVE_DIR = REPORT_DIR / "native"
RUNTIME_LIBRARY_SNAPSHOT = NATIVE_DIR / RUNTIME_LIBRARY.name
EDITOR_ABI_LIBRARY_SNAPSHOT = NATIVE_DIR / EDITOR_ABI_LIBRARY.name
PLAYER_BINARY = REPO_ROOT / "target" / "debug" / "unitas-player"
POLICY_CITATION = "docs/ralph-workflow-policy/verification-policy.md § Gate lanes"
GATE_SCRIPT_CITATION = "docs/ralph-workflow-policy/gate-script-policy.md § Failure output"
REQUEST_NAME = "REQUEST.md"
PLAN_NAME = "agent-steps.json"
ACCEPTANCE_NAME = "acceptance.scenario.json"
EXPECTED_FILES_NAME = "expected-files.json"
PAYLOADS_NAME = "acceptance-payloads.json"
CREDENTIAL_VARIABLE = "UNITAS_PERSON_CREDENTIAL"
BUILD_BUDGET_SECONDS = 900.0
BENCHMARK_BUDGET_SECONDS = 900.0
SCENARIO_BUDGET_SECONDS = 300.0
ARTIFACT_DIRECTORIES = frozenset({"Library", "Logs", "Temp", "UserSettings", "bin", "obj"})
ASSET_PATH_PATTERN = re.compile(r"^samples/[A-Za-z0-9_.\-/]+\.[A-Za-z0-9]+$")
EXPECTED_FILE_KEYS = ("files", "paths", "expectedFiles", "expected_files")


@dataclass(frozen=True)
class BenchmarkSample:
    name: str
    data_relative: Path
    case: str = ""

    @property
    def identity(self) -> str:
        return f"{self.name}-{self.case}" if self.case else self.name

    @property
    def asset_prefix(self) -> str:
        return f"samples/{self.name}/"

    @property
    def data_prefix(self) -> str:
        return f"samples/{self.name}/Benchmarks/"

    @property
    def data_dir(self) -> Path:
        return REPO_ROOT / self.data_relative

    @property
    def workspace_root(self) -> Path:
        return WORKSPACE_ROOT / self.identity

    @property
    def workspace_samples(self) -> Path:
        return self.workspace_root / "samples"

    @property
    def workspace_data_dir(self) -> Path:
        return self.workspace_root / self.data_relative

    @property
    def lane_report(self) -> Path:
        return REPORT_DIR / f"report-{self.identity}.json"

    @property
    def benchmark_report(self) -> Path:
        return REPORT_DIR / f"benchmark-report-{self.identity}.json"

    @property
    def scenario_report_dir(self) -> Path:
        return SCENARIO_REPORT_DIR / self.identity

    @property
    def persist_dir(self) -> Path:
        return PERSIST_DIR / self.identity


BENCHMARK_SAMPLES: tuple[BenchmarkSample, ...] = (
    BenchmarkSample(
        name="marble-rush",
        data_relative=Path("samples/marble-rush/Benchmarks/agent-authoring/bonus-pickup"),
    ),
    BenchmarkSample(
        name="roll-a-ball-urp",
        data_relative=Path("samples/roll-a-ball-urp/Benchmarks/agent-authoring/bonus-pickup"),
    ),
    BenchmarkSample(
        name="marble-rush",
        data_relative=Path("samples/marble-rush/Benchmarks/agent-authoring/code-loop"),
        case="code-loop",
    ),
)

LANE_METADATA: tuple[tuple[str, str], ...] = (
    ("owner", "editor and engine proof"),
    (
        "trigger",
        "changes to the editor's MCP tool surface, the agent-authoring benchmark, "
        "or the change-review policy",
    ),
    ("lane", "make verify-benchmark"),
    (
        "evidence",
        "the lane report at target/benchmark-lane/report.json, its per-criterion "
        "OK/FAIL lines, and the lane exit status",
    ),
    (
        "review",
        "when the agent-authoring benchmark, its acceptance scenario, or the "
        "change-review policy changes",
    ),
)


@dataclass
class Criterion:
    name: str
    status: str
    detail: str

    @property
    def ok(self) -> bool:
        return self.status == "passed"


@dataclass(frozen=True)
class PayloadAssertion:
    tool: str
    contains: tuple[str, ...]


def emit(text: str) -> None:
    sys.stdout.write(text + "\n")
    sys.stdout.flush()


def metadata_text() -> str:
    lines = [f"{key}: {value}" for key, value in LANE_METADATA]
    lines.append("samples: " + ", ".join(sample.identity for sample in BENCHMARK_SAMPLES))
    return "\n".join(lines)


def help_text() -> str:
    usage = "usage: python3 -m tools.verify_benchmark [--help] [--metadata]"
    return f"{usage}\nlane metadata:\n{metadata_text()}"


def record(criteria: list[Criterion], name: str, *, ok: bool, detail: str) -> bool:
    criterion = Criterion(name, "passed" if ok else "failed", detail)
    criteria.append(criterion)
    emit(f"criterion {name}: {criterion.status} ({detail})")
    return criterion.ok


def sample_record(
    criteria: list[Criterion],
    sample: BenchmarkSample,
    name: str,
    *,
    ok: bool,
    detail: str,
) -> bool:
    return record(criteria, name, ok=ok, detail=f"{sample.name}: {detail}")


def finish(criteria: list[Criterion], started: float) -> int:
    failed = [criterion for criterion in criteria if not criterion.ok]
    duration = time.monotonic() - started
    write_report(LANE_REPORT, criteria, duration)
    emit(f"lane report: {LANE_REPORT}")
    if failed:
        names = ", ".join(criterion.name for criterion in failed)
        emit(f"verify-benchmark failed: {names}")
        emit(
            "a red lane is a red lane: fix the failing criterion and run the lane again "
            "(docs/ralph-workflow-policy/gate-script-policy.md Failure output; "
            "docs/ralph-workflow-policy/verification-policy.md Gate lanes)"
        )
        return 1
    emit(f"verify-benchmark passed in {duration:.1f}s")
    return 0


def lane_environment() -> dict[str, str]:
    env = dict(os.environ)
    env["UNITAS_RUNTIME_LIBRARY"] = str(RUNTIME_LIBRARY)
    env.pop("UNITAS_PERSISTENT_DATA_PATH", None)
    return env


def point_lane_at_private_native_copies(env: dict[str, str]) -> None:
    for source, snapshot, variable in (
        (RUNTIME_LIBRARY, RUNTIME_LIBRARY_SNAPSHOT, "UNITAS_RUNTIME_LIBRARY"),
        (EDITOR_ABI_LIBRARY, EDITOR_ABI_LIBRARY_SNAPSHOT, "UNITAS_EDITOR_ABI_LIBRARY"),
    ):
        native_staging.stage_native_library(source, snapshot)
        env[variable] = str(snapshot)


def missing_inputs() -> list[str]:
    missing: list[str] = []
    if not BENCHMARK_PROJECT_DIR.is_dir():
        missing.append("editor/Unitas.Benchmark/")
    if not EDITOR_DLL.is_file():
        missing.append("editor/Unitas.Editor/bin/Release/net8.0/Unitas.Editor.dll")
    if not RUNTIME_LIBRARY.is_file():
        missing.append("target/debug/libunitas_runtime.dylib")
    if not EDITOR_ABI_LIBRARY.is_file():
        missing.append("target/debug/libunitas_editor_abi.dylib")
    return missing


def sample_missing_inputs(sample: BenchmarkSample) -> list[str]:
    return [
        f"{sample.data_relative.as_posix()}/{name}"
        for name in (REQUEST_NAME, PLAN_NAME, ACCEPTANCE_NAME, EXPECTED_FILES_NAME)
        if not (sample.data_dir / name).is_file()
    ]


def run_command(
    command: list[str],
    cwd: Path,
    env: dict[str, str],
    budget: float,
) -> tuple[int, str]:
    returncode, output = run_bounded_step(
        f"verify-benchmark ({' '.join(command)})",
        command,
        budget,
        StepOptions(cwd=cwd, env=env),
    )
    if returncode == BOUNDED_STEP_TIMEOUT_EXIT_CODE:
        return (
            1,
            f"the command exceeded its {budget:.0f}s budget ({GATE_SCRIPT_CITATION})\n{output}",
        )
    if returncode == BOUNDED_STEP_START_ERROR_EXIT_CODE:
        return (1, f"the command could not run: {output} ({GATE_SCRIPT_CITATION})")
    return returncode, output


def file_digest(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(65536), b""):
            digest.update(block)
    return digest.hexdigest()


def content_snapshot(root: Path) -> dict[str, str]:
    snapshot: dict[str, str] = {}
    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        relative = path.relative_to(root)
        if any(part in ARTIFACT_DIRECTORIES for part in relative.parts[:-1]):
            continue
        snapshot[relative.as_posix()] = file_digest(path)
    return snapshot


def changed_paths(before: dict[str, str], after: dict[str, str]) -> list[str]:
    changed = [path for path, digest in before.items() if after.get(path) != digest]
    changed.extend(path for path in after if path not in before)
    return sorted(changed)


def read_report(path: Path) -> dict[str, object] | None:
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    if isinstance(document, dict):
        return document
    return None


def normalize_path(value: str) -> str:
    return value.strip().replace("\\", "/").removeprefix("./")


def read_expected_paths(sample: BenchmarkSample) -> set[str] | None:
    try:
        document = json.loads((sample.data_dir / EXPECTED_FILES_NAME).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    entries: object = document
    if isinstance(document, dict):
        for key in EXPECTED_FILE_KEYS:
            if key in document:
                entries = document[key]
                break
        else:
            return None
    if not isinstance(entries, list):
        return None
    paths: set[str] = set()
    for entry in entries:
        if isinstance(entry, str):
            paths.add(normalize_path(entry))
        elif isinstance(entry, dict):
            value = entry.get("path")
            if isinstance(value, str):
                paths.add(normalize_path(value))
    return paths


def collect_asset_paths(node: object, paths: set[str], sample: BenchmarkSample) -> None:
    if isinstance(node, str):
        normalized = normalize_path(node)
        if normalized.startswith("Assets/"):
            normalized = sample.asset_prefix + normalized
        if ASSET_PATH_PATTERN.match(normalized) and not normalized.startswith(sample.data_prefix):
            paths.add(normalized)
        return
    if isinstance(node, dict):
        for value in node.values():
            collect_asset_paths(value, paths, sample)
        return
    if isinstance(node, list):
        for value in node:
            collect_asset_paths(value, paths, sample)


def change_set_paths(report: dict[str, object], sample: BenchmarkSample) -> set[str]:
    paths: set[str] = set()
    steps = report.get("steps")
    for step in steps if isinstance(steps, list) else []:
        if not isinstance(step, dict):
            continue
        if step.get("tool") != "changes.show":
            continue
        result = step.get("result")
        if not isinstance(result, dict):
            continue
        content = result.get("content")
        if not isinstance(content, dict):
            continue
        operations = content.get("operations")
        if not isinstance(operations, list):
            continue
        for operation in operations:
            if isinstance(operation, dict):
                collect_asset_paths(operation.get("path"), paths, sample)
    return paths


def describe(paths: set[str]) -> str:
    return ", ".join(sorted(paths)) if paths else "no path"


def check_steps(steps: object) -> tuple[bool, str]:
    if not isinstance(steps, list) or not steps:
        return False, "the benchmark report carries no steps"
    failures: list[str] = []
    for index, step in enumerate(steps):
        if not isinstance(step, dict):
            failures.append(f"step {index} is not an object")
            continue
        if step.get("ok") is not True:
            failures.append(
                f"step {index} ({step.get('tool')}) did not succeed: {step.get('error')}"
            )
    if failures:
        return False, "; ".join(failures)
    return True, f"all {len(steps)} steps succeeded"


def check_tools(report: dict[str, object], steps: object) -> tuple[bool, str]:
    tools = report.get("tools")
    if not isinstance(tools, list) or not tools:
        return False, "the benchmark report advertises no tools"
    advertised = {name for name in tools if isinstance(name, str)}
    if not isinstance(steps, list):
        steps = []
    used = {
        step["tool"]
        for step in steps
        if isinstance(step, dict) and isinstance(step.get("tool"), str)
    }
    missing = sorted(used - advertised)
    if missing:
        return False, "the run called tools the editor does not advertise: " + ", ".join(missing)
    return True, f"{len(advertised)} advertised tools cover every tool the run called"


def check_expected_files(report: dict[str, object], sample: BenchmarkSample) -> tuple[bool, str]:
    expected = read_expected_paths(sample)
    if expected is None:
        return (
            False,
            "expected-files.json carries no path list; it must hold a JSON array of "
            "paths or an object with a files, paths, expectedFiles or expected_files array",
        )
    actual = change_set_paths(report, sample)
    if not actual:
        return False, "the benchmark report names no change-set path to compare"
    if actual != expected:
        return (
            False,
            f"the change set touches {describe(actual)} but expected-files.json names "
            f"{describe(expected)}",
        )
    return True, "the change set touches exactly the paths expected-files.json names"


def check_rejected(steps: object) -> tuple[bool, str]:
    if isinstance(steps, list):
        for step in steps:
            if not isinstance(step, dict):
                continue
            if step.get("tool") == "changes.reject" and step.get("ok") is True:
                return True, "the report records the rejection of the change set"
    return (
        False,
        "the report records no successful changes.reject step; the plan must reject the "
        "change set as its person step",
    )


def redact(text: str, credential: str) -> str:
    if not credential:
        return text
    return text.replace(credential, "<redacted>")


def check_inputs(criteria: list[Criterion]) -> bool:
    missing = missing_inputs()
    for sample in BENCHMARK_SAMPLES:
        missing.extend(sample_missing_inputs(sample))
    if missing:
        return record(criteria, "inputs-present", ok=False, detail="missing " + ", ".join(missing))
    return record(
        criteria,
        "inputs-present",
        ok=True,
        detail=(
            "the benchmark project, the benchmark data of every sample, the editor "
            "assembly, the runtime library and the editor-ABI library are in the tree"
        ),
    )


def build_lane(criteria: list[Criterion], env: dict[str, str]) -> bool:
    for name, command in (
        ("runtime-build", ["cargo", "build", "-p", "unitas-runtime"]),
        (
            "player-build",
            ["cargo", "build", "-p", "unitas-build", "--bin", "unitas-player"],
        ),
    ):
        build_rc, build_output = run_command(
            command,
            REPO_ROOT,
            env,
            BUILD_BUDGET_SECONDS,
        )
        if build_rc != 0:
            emit(build_output)
            return record(
                criteria,
                "build",
                ok=False,
                detail=f"the {name} step exited {build_rc} ({POLICY_CITATION})",
            )
    if not PLAYER_BINARY.is_file():
        return record(
            criteria,
            "build",
            ok=False,
            detail=f"the player build produced no binary at {PLAYER_BINARY}",
        )
    try:
        point_lane_at_private_native_copies(env)
    except native_staging.StagingError as error:
        emit(str(error))
        return record(criteria, "native-staging", ok=False, detail=str(error))
    build_rc, build_output = run_command(
        ["dotnet", "build", str(SOLUTION), "--configuration", "Release"],
        REPO_ROOT,
        env,
        BUILD_BUDGET_SECONDS,
    )
    if build_rc != 0:
        emit(build_output)
        return record(
            criteria,
            "build",
            ok=False,
            detail=f"the solution build exited {build_rc} ({POLICY_CITATION})",
        )
    record(criteria, "build", ok=True, detail="the solution built in Release")
    if not BENCHMARK_DLL.is_file():
        return record(
            criteria,
            "benchmark-assembly",
            ok=False,
            detail=f"the build produced no benchmark assembly at {BENCHMARK_DLL}",
        )
    return record(
        criteria,
        "benchmark-assembly",
        ok=True,
        detail=f"the benchmark assembly is at {BENCHMARK_DLL}",
    )


def prepare_workspace(criteria: list[Criterion], sample: BenchmarkSample) -> bool:
    try:
        if sample.workspace_root.exists():
            shutil.rmtree(sample.workspace_root)
        sample.workspace_root.mkdir(parents=True)
        shutil.copytree(
            SAMPLES_DIR,
            sample.workspace_samples,
            ignore=shutil.ignore_patterns(*ARTIFACT_DIRECTORIES),
        )
    except OSError as error:
        return sample_record(
            criteria,
            sample,
            "workspace-copied",
            ok=False,
            detail=f"the workspace copy failed: {error}",
        )
    return sample_record(
        criteria,
        sample,
        "workspace-copied",
        ok=True,
        detail=f"samples/ copied into {sample.workspace_root}/samples/",
    )


def run_benchmark(
    criteria: list[Criterion],
    sample: BenchmarkSample,
    env: dict[str, str],
) -> dict[str, object] | None:
    credential = secrets.token_urlsafe(32)
    child_env = dict(env)
    child_env[CREDENTIAL_VARIABLE] = credential
    command = [
        "dotnet",
        str(BENCHMARK_DLL),
        "--editor",
        str(EDITOR_DLL),
        "--project",
        str(sample.workspace_root),
        "--plan",
        str(sample.workspace_data_dir / PLAN_NAME),
        "--report",
        str(sample.benchmark_report),
    ]
    emit("step benchmark: " + " ".join(command))
    if sample.benchmark_report.is_file():
        sample.benchmark_report.unlink()
    benchmark_rc, benchmark_output = run_command(
        command,
        sample.workspace_root,
        child_env,
        BENCHMARK_BUDGET_SECONDS,
    )
    report_text = ""
    if sample.benchmark_report.is_file():
        report_text = sample.benchmark_report.read_text(encoding="utf-8", errors="replace")
    leaked = credential in benchmark_output or credential in report_text
    emit(redact(benchmark_output, credential))
    sample_record(
        criteria,
        sample,
        "benchmark-exit",
        ok=benchmark_rc == 0,
        detail=f"the benchmark exited {benchmark_rc} ({POLICY_CITATION})",
    )
    sample_record(
        criteria,
        sample,
        "credential-not-leaked",
        ok=not leaked,
        detail=(
            "the person credential reached neither the benchmark output nor its report"
            if not leaked
            else "the person credential reached the benchmark output or its report"
        ),
    )
    report = read_report(sample.benchmark_report)
    if report is None:
        sample_record(
            criteria,
            sample,
            "benchmark-report",
            ok=False,
            detail=f"the benchmark wrote no report object at {sample.benchmark_report}",
        )
        return None
    sample_record(
        criteria,
        sample,
        "benchmark-report",
        ok=True,
        detail=(
            f"the benchmark report at {sample.benchmark_report} carries steps, tools and a summary"
        ),
    )
    return report


def check_acceptance_step(steps: object) -> tuple[bool, str]:
    if isinstance(steps, list):
        for step in steps:
            if not isinstance(step, dict) or step.get("tool") != "scenario.run":
                continue
            result = step.get("result")
            content = result.get("content") if isinstance(result, dict) else None
            if isinstance(content, dict) and content.get("status") == "passed":
                return True, "the acceptance scenario passed in editor play mode"
            return False, f"the acceptance scenario did not pass: {content}"
    return False, "the report records no scenario.run step"


def payload_assertion(entry: object) -> PayloadAssertion | None:
    if not isinstance(entry, dict):
        return None
    tool = entry.get("tool")
    contains = entry.get("contains")
    if not isinstance(tool, str) or not isinstance(contains, list):
        return None
    fragments = [item for item in contains if isinstance(item, str)]
    if len(fragments) != len(contains):
        return None
    return PayloadAssertion(tool=tool, contains=tuple(fragments))


def read_payload_assertions(path: Path) -> list[PayloadAssertion] | None:
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    if not isinstance(document, dict):
        return None
    entries = document.get("payloads")
    if not isinstance(entries, list) or not entries:
        return None
    assertions: list[PayloadAssertion] = []
    for entry in entries:
        assertion = payload_assertion(entry)
        if assertion is None:
            return None
        assertions.append(assertion)
    return assertions


def first_step_for_tool(steps: object, tool: str) -> dict[str, object] | None:
    if not isinstance(steps, list):
        return None
    for step in steps:
        if isinstance(step, dict) and step.get("tool") == tool:
            return step
    return None


def check_payloads(
    report: dict[str, object],
    assertions: list[PayloadAssertion],
) -> tuple[bool, str]:
    steps = report.get("steps")
    for assertion in assertions:
        step = first_step_for_tool(steps, assertion.tool)
        if step is None:
            return False, f"the report records no {assertion.tool} step"
        text = json.dumps(step.get("result"), sort_keys=True)
        for fragment in assertion.contains:
            if fragment not in text:
                return False, f"the {assertion.tool} result carries no {fragment}"
    return True, f"every one of the {len(assertions)} asserted payloads is in the report"


def record_payload_criterion(
    criteria: list[Criterion],
    sample: BenchmarkSample,
    report: dict[str, object] | None,
) -> None:
    path = sample.data_dir / PAYLOADS_NAME
    if not path.is_file():
        return
    if report is None:
        sample_record(
            criteria,
            sample,
            "payloads-asserted",
            ok=False,
            detail="the benchmark wrote no report, so the payloads could not be checked",
        )
        return
    assertions = read_payload_assertions(path)
    if assertions is None:
        sample_record(
            criteria,
            sample,
            "payloads-asserted",
            ok=False,
            detail=(
                f"{PAYLOADS_NAME} must hold a payloads array whose entries name a tool and "
                "a contains array of strings"
            ),
        )
        return
    payloads_ok, payloads_detail = check_payloads(report, assertions)
    sample_record(criteria, sample, "payloads-asserted", ok=payloads_ok, detail=payloads_detail)


def check_report_criteria(
    criteria: list[Criterion],
    sample: BenchmarkSample,
    report: dict[str, object] | None,
) -> None:
    if report is None:
        for name in (
            "steps-succeeded",
            "tools-advertised",
            "acceptance-scenario",
            "expected-files",
            "change-set-rejected",
        ):
            sample_record(
                criteria,
                sample,
                name,
                ok=False,
                detail="the benchmark wrote no report, so the criterion could not be checked",
            )
        record_payload_criterion(criteria, sample, report)
        return
    steps = report.get("steps")
    steps_ok, steps_detail = check_steps(steps)
    sample_record(criteria, sample, "steps-succeeded", ok=steps_ok, detail=steps_detail)
    tools_ok, tools_detail = check_tools(report, steps)
    sample_record(criteria, sample, "tools-advertised", ok=tools_ok, detail=tools_detail)
    acceptance_ok, acceptance_detail = check_acceptance_step(steps)
    sample_record(
        criteria, sample, "acceptance-scenario", ok=acceptance_ok, detail=acceptance_detail
    )
    files_ok, files_detail = check_expected_files(report, sample)
    sample_record(criteria, sample, "expected-files", ok=files_ok, detail=files_detail)
    rejected_ok, rejected_detail = check_rejected(steps)
    sample_record(criteria, sample, "change-set-rejected", ok=rejected_ok, detail=rejected_detail)
    record_payload_criterion(criteria, sample, report)


def workspace_scripted_records(workspace_root: Path) -> list[verify_samples.ScenarioRecord]:
    try:
        manifests = sample_manifest.load_manifests(workspace_root)
    except sample_manifest.ManifestError as error:
        emit(f"sample proof manifests are invalid: {error}")
        return []
    return verify_samples.scripted_records(manifests, workspace_root)


def records_within_workspace(
    records: list[verify_samples.ScenarioRecord],
    workspace_root: Path,
) -> tuple[bool, str]:
    root = workspace_root.resolve()
    for record in records:
        for path in (record.sample_root, record.scenario_path):
            if not path.resolve().is_relative_to(root):
                return (
                    False,
                    f"{verify_samples.record_key(record)} resolves outside the workspace: {path}",
                )
    return True, f"all {len(records)} scenario records resolve under {root}"


def sample_records(
    sample: BenchmarkSample,
    records: list[verify_samples.ScenarioRecord],
) -> list[verify_samples.ScenarioRecord]:
    return [record for record in records if record.project == sample.name]


def run_scenario_within_budget(
    record: verify_samples.ScenarioRecord,
    scenario_env: dict[str, str],
    report_dir: Path,
    budget: float,
) -> tuple[int, str]:
    outcome: list[int] = []

    def worker() -> None:
        outcome.append(verify_samples.run_scenario(record, scenario_env, report_dir))

    thread = threading.Thread(target=worker, daemon=True)
    thread.start()
    thread.join(budget)
    if thread.is_alive():
        return 1, f"the scenario exceeded its {budget:.0f}s budget"
    return outcome[0], ""


def rerun_sample_scenarios(
    sample: BenchmarkSample,
    env: dict[str, str],
) -> tuple[bool, str]:
    verify_samples.REPORT_DIR = sample.scenario_report_dir
    records = sample_records(sample, workspace_scripted_records(sample.workspace_root))
    if not records:
        return False, (
            f"the {sample.name} workspace sample-proof manifest did not load or declares "
            "no scripted scenarios"
        )
    contained, containment_detail = records_within_workspace(records, sample.workspace_root)
    if not contained:
        return False, containment_detail
    if sample.persist_dir.exists():
        shutil.rmtree(sample.persist_dir)
    sample.persist_dir.mkdir(parents=True, exist_ok=True)
    environments = verify_samples.scenario_environments(records, env, sample.persist_dir)
    failures: list[str] = []
    for record in records:
        rc, detail = run_scenario_within_budget(
            record,
            environments[verify_samples.record_key(record)],
            sample.scenario_report_dir,
            SCENARIO_BUDGET_SECONDS,
        )
        if rc != 0:
            failure = f"{verify_samples.record_key(record)} (exit {rc})"
            failures.append(f"{failure}: {detail}" if detail else failure)
    if failures:
        return False, "the workspace scenarios failed: " + ", ".join(failures)
    return True, f"all {len(records)} sample scenarios passed in the workspace"


def check_workspace_criteria(
    criteria: list[Criterion],
    sample: BenchmarkSample,
    workspace_snapshot: dict[str, str],
    repository_snapshot: dict[str, str],
) -> None:
    workspace_changes = changed_paths(
        workspace_snapshot, content_snapshot(sample.workspace_samples)
    )
    sample_record(
        criteria,
        sample,
        "workspace-unchanged",
        ok=not workspace_changes,
        detail=(
            "the workspace holds the content it started with"
            if not workspace_changes
            else "the workspace changed: " + ", ".join(workspace_changes)
        ),
    )
    repository_changes = changed_paths(repository_snapshot, content_snapshot(SAMPLES_DIR))
    sample_record(
        criteria,
        sample,
        "repository-samples-untouched",
        ok=not repository_changes,
        detail=(
            "the repository samples/ tree is untouched"
            if not repository_changes
            else "the repository samples/ tree changed: " + ", ".join(repository_changes)
        ),
    )


def merge_criteria(groups: list[list[Criterion]]) -> list[Criterion]:
    merged: list[Criterion] = []
    for group in groups:
        for criterion in group:
            for index, existing in enumerate(merged):
                if existing.name != criterion.name:
                    continue
                merged[index] = Criterion(
                    existing.name,
                    "passed" if existing.ok and criterion.ok else "failed",
                    f"{existing.detail} | {criterion.detail}",
                )
                break
            else:
                merged.append(criterion)
    return merged


def write_report(path: Path, criteria: list[Criterion], duration: float) -> None:
    document = {
        "lane": "make verify-benchmark",
        "criteria": [
            {"name": criterion.name, "ok": criterion.ok, "detail": criterion.detail}
            for criterion in criteria
        ],
        "ok": all(criterion.ok for criterion in criteria),
        "durationSeconds": round(duration, 3),
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(document, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def run_sample(
    sample: BenchmarkSample,
    env: dict[str, str],
    repository_snapshot: dict[str, str],
) -> list[Criterion]:
    criteria: list[Criterion] = []
    started = time.monotonic()
    prepare_workspace(criteria, sample)
    workspace_snapshot = content_snapshot(sample.workspace_samples)
    report = run_benchmark(criteria, sample, env)
    check_report_criteria(criteria, sample, report)
    if not sample.case:
        scenarios_ok, scenarios_detail = rerun_sample_scenarios(sample, env)
        sample_record(
            criteria, sample, "sample-scenarios", ok=scenarios_ok, detail=scenarios_detail
        )
    check_workspace_criteria(criteria, sample, workspace_snapshot, repository_snapshot)
    write_report(sample.lane_report, criteria, time.monotonic() - started)
    emit(f"sample report: {sample.lane_report}")
    return criteria


def run_lane() -> int:
    emit(metadata_text())
    started = time.monotonic()
    criteria: list[Criterion] = []
    env = lane_environment()
    if not check_inputs(criteria):
        return finish(criteria, started)
    if not build_lane(criteria, env):
        return finish(criteria, started)
    repository_snapshot = content_snapshot(SAMPLES_DIR)
    sample_criteria = [run_sample(sample, env, repository_snapshot) for sample in BENCHMARK_SAMPLES]
    criteria.extend(merge_criteria(sample_criteria))
    return finish(criteria, started)


def main(argv: Sequence[str]) -> int:
    args = list(argv)
    if "--help" in args:
        emit(help_text())
        return 0
    if "--metadata" in args:
        emit(metadata_text())
        return 0
    if args:
        emit(help_text())
        return 2
    return run_lane()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
