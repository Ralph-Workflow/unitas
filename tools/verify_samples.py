from __future__ import annotations

import contextlib
import json
import os
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from dataclasses import dataclass, replace
from pathlib import Path
from typing import TYPE_CHECKING, NamedTuple

if TYPE_CHECKING:
    from collections.abc import Sequence

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from tools import native_staging, sample_manifest
from tools.verify_timed import (
    BOUNDED_STEP_TIMEOUT_EXIT_CODE,
    HostContention,
    StepOptions,
    run_bounded_step,
)

REPO_ROOT = Path(__file__).resolve().parent.parent
SAMPLES_DIR = REPO_ROOT / "samples"
EDITOR_CLI = (
    REPO_ROOT / "editor" / "Unitas.Editor" / "bin" / "Release" / "net8.0" / "Unitas.Editor.dll"
)
RUNTIME_LIBRARY_SOURCE = REPO_ROOT / "target" / "debug" / "libunitas_runtime.dylib"
PLAYER_BINARY = REPO_ROOT / "target" / "release" / "unitas-player"
REPORT_DIR = REPO_ROOT / "target" / "samples-lane"
NATIVE_DIR = REPORT_DIR / "native"
RUNTIME_LIBRARY = NATIVE_DIR / RUNTIME_LIBRARY_SOURCE.name
PACKAGED_DIR = REPORT_DIR / "packaged"
BUILD_BUDGET_SECONDS = 600.0
RUN_BUDGET_SECONDS = 300.0
CONTROL_STDIO_STOP_TIMEOUT_SECONDS = 5.0
SCENARIO_CONTROL_STOP_TIMEOUT_SECONDS = 20.0
NATIVE_LAUNCH_FRAMES = 120
BUNDLE_MANIFEST_NAME = "bundle.manifest"
BUNDLE_ENTRY_FIELD_RE = re.compile(r"^entry\.(\d+)\.(\w+)=(.*)$")
RUNTIME_LIBRARY_FILENAME = RUNTIME_LIBRARY.name
MAX_CONTENTION_DISCOUNT = 0.75
CONTENTION_SAMPLE_INTERVAL_SECONDS = 0.25
PACKAGED_RUN = "run"
PACKAGED_SKIP = "skip"
PACKAGED_FAIL = "fail"
PACKAGED_SCENARIO_REPEAT = 2
PERF_ASSERT_MAX_RE = re.compile(r"max_frame_ms <= ([0-9.]+)")
PERF_ASSERT_AVG_RE = re.compile(r"avg_frame_ms <= ([0-9.]+)")
PERF_OBSERVED_MAX_RE = re.compile(r"max ([0-9.]+) ms")
PERF_OBSERVED_AVG_RE = re.compile(r"avg ([0-9.]+) ms")
POLICY_CITATION = "docs/ralph-workflow-policy/verification-policy.md § Gate lanes"
GATE_SCRIPT_CITATION = "docs/ralph-workflow-policy/gate-script-policy.md § Failure output"


class PackagedProofError(Exception):
    pass


class ScenarioControlError(Exception):
    pass


class SelectionError(Exception):
    pass


@dataclass(frozen=True)
class ScenarioRecord:
    project: str
    entry_id: str
    sample_root: Path
    scenario_path: Path
    arguments: tuple[str, ...]
    persistence: str | None


@dataclass(frozen=True)
class LaneSelection:
    projects: tuple[str, ...] = ()
    ids: tuple[str, ...] = ()

    @property
    def requested(self) -> bool:
        return bool(self.projects or self.ids)


def record_key(record: ScenarioRecord) -> str:
    return f"{record.project}:{record.entry_id}"


def load_lane_manifests() -> list[sample_manifest.SampleManifest] | None:
    try:
        return sample_manifest.load_manifests(REPO_ROOT)
    except sample_manifest.ManifestError as error:
        emit(f"sample proof manifests are invalid: {error}")
        return None


def project_dir_of(manifest: sample_manifest.SampleManifest, repo_root: Path) -> Path:
    return (repo_root / manifest.path).parent.parent


def select_manifests(
    manifests: list[sample_manifest.SampleManifest],
    selection: LaneSelection,
) -> list[sample_manifest.SampleManifest]:
    if not selection.requested:
        return list(manifests)
    known_projects = {manifest.project for manifest in manifests}
    unknown_projects = [name for name in selection.projects if name not in known_projects]
    if unknown_projects:
        message = f"unknown project(s): {', '.join(unknown_projects)}"
        raise SelectionError(message)
    known_ids = {entry.id for manifest in manifests for entry in manifest.entries}
    unknown_ids = [name for name in selection.ids if name not in known_ids]
    if unknown_ids:
        message = f"unknown id(s): {', '.join(unknown_ids)}"
        raise SelectionError(message)
    selected: list[sample_manifest.SampleManifest] = []
    for manifest in manifests:
        if selection.projects and manifest.project not in selection.projects:
            continue
        entries = tuple(
            entry for entry in manifest.entries if not selection.ids or entry.id in selection.ids
        )
        if not entries:
            continue
        selected.append(replace(manifest, entries=entries))
    if not selected:
        message = (
            "selection matched no scenario: "
            f"project(s) {', '.join(selection.projects) or '-'}, "
            f"id(s) {', '.join(selection.ids) or '-'}"
        )
        raise SelectionError(message)
    return selected


def parse_selection(args: Sequence[str]) -> LaneSelection:
    projects: list[str] = []
    ids: list[str] = []
    index = 0
    while index < len(args):
        argument = args[index]
        if argument not in ("--project", "--id"):
            message = f"unknown argument {argument!r}"
            raise SelectionError(message)
        if index + 1 >= len(args) or not args[index + 1]:
            message = f"{argument} needs a value"
            raise SelectionError(message)
        value = args[index + 1]
        if argument == "--project":
            projects.append(value)
        else:
            ids.append(value)
        index += 2
    return LaneSelection(tuple(projects), tuple(ids))


def scripted_records(
    manifests: list[sample_manifest.SampleManifest], repo_root: Path
) -> list[ScenarioRecord]:
    records: list[ScenarioRecord] = []
    for manifest in manifests:
        sample_root = project_dir_of(manifest, repo_root)
        records.extend(
            ScenarioRecord(
                project=manifest.project,
                entry_id=entry.id,
                sample_root=sample_root,
                scenario_path=(sample_root / entry.scenario).resolve(),
                arguments=entry.arguments,
                persistence=entry.persistence,
            )
            for entry in sample_manifest.entries_for_front_end(manifest, "scripted")
        )
    return records


def scenario_environments(
    records: list[ScenarioRecord],
    env: dict[str, str],
    shared_persist_dir: Path,
) -> dict[str, dict[str, str]]:
    isolated_dirs = {
        record_key(record): Path(tempfile.mkdtemp(prefix="prefs-", dir=shared_persist_dir.parent))
        for record in records
        if record.persistence == "isolated"
    }
    environments: dict[str, dict[str, str]] = {}
    for record in records:
        scenario_env = env
        if record.persistence == "shared":
            scenario_env = dict(env)
            scenario_env["UNITAS_PERSISTENT_DATA_PATH"] = str(shared_persist_dir)
        elif record.persistence == "isolated":
            scenario_env = dict(env)
            scenario_env["UNITAS_PERSISTENT_DATA_PATH"] = str(isolated_dirs[record_key(record)])
        environments[record_key(record)] = scenario_env
    return environments


class EditorStep(NamedTuple):
    name: str
    command: list[str]
    budget: float
    capture_path: Path
    cwd: Path


def editor_lane_steps(
    manifests: list[sample_manifest.SampleManifest], repo_root: Path
) -> list[EditorStep]:
    steps: list[EditorStep] = []
    for manifest in manifests:
        project_dir = project_dir_of(manifest, repo_root)
        for entry in sample_manifest.entries_for_front_end(manifest, "headless_editor"):
            scenario_path = (project_dir / entry.scenario).resolve()
            name = f"editor-scenario-{manifest.project}:{entry.id}"
            steps.append(
                EditorStep(
                    name,
                    [
                        "dotnet",
                        str(EDITOR_CLI),
                        "-batchmode",
                        "-nographics",
                        "-quit",
                        "-runScenario",
                        str(scenario_path),
                    ],
                    RUN_BUDGET_SECONDS,
                    REPORT_DIR / f"{name}.log",
                    project_dir,
                )
            )
    return steps


def editor_scenario_path(step: EditorStep) -> Path:
    return Path(step.command[step.command.index("-runScenario") + 1])


def coverage_lines(manifests: list[sample_manifest.SampleManifest]) -> list[str]:
    lines: list[str] = []
    for manifest in manifests:
        for front_end in sorted(sample_manifest.FRONT_ENDS):
            state = sample_manifest.coverage_state(manifest, front_end)
            if front_end == "packaged_replay" and state == "disabled":
                lines.append(f"coverage {manifest.project} {front_end}: not_configured")
            elif state == "configured":
                enabled = len(sample_manifest.entries_for_front_end(manifest, front_end))
                disabled = sum(
                    1
                    for entry in manifest.entries
                    if not entry.enabled and front_end in entry.front_ends
                )
                lines.append(
                    f"coverage {manifest.project} {front_end}: {enabled} enabled, "
                    f"{disabled} disabled"
                )
            else:
                lines.append(f"coverage {manifest.project} {front_end}: {state}")
    return lines


def summary_lines(results: list[tuple[str, int]]) -> list[str]:
    return [f"{name}: {'passed' if rc == 0 else f'FAILED (exit {rc})'}" for name, rc in results]


def packaged_contracts(
    manifests: list[sample_manifest.SampleManifest],
) -> list[tuple[str, sample_manifest.ScenarioEntry]]:
    return [
        (manifest.project, entry)
        for manifest in manifests
        for entry in sample_manifest.entries_for_front_end(manifest, "packaged_replay")
    ]


def compile_assertions(assertions: Sequence[str]) -> tuple[re.Pattern[str], ...]:
    return tuple(re.compile(assertion) for assertion in assertions)


LANE_METADATA: tuple[tuple[str, str], ...] = (
    ("owner", "editor and engine proof"),
    ("trigger", "changes to bridge script compilation/play pipeline or samples/"),
    ("lane", "make verify-samples"),
    (
        "evidence",
        "manifest coverage lines, per-scenario report JSONs, the packaged-player "
        "build report, the packaged artifact-identity assertion and the replay "
        "verdict, and lane exit status",
    ),
    ("review", "when a second sample game gains real scripts"),
)


def emit(text: str) -> None:
    sys.stdout.write(text + "\n")
    sys.stdout.flush()


def metadata_text() -> str:
    lines = [f"{key}: {value}" for key, value in LANE_METADATA]
    lines.extend(coverage_lines(sample_manifest.load_manifests(REPO_ROOT)))
    return "\n".join(lines)


def help_text() -> str:
    usage = "usage: verify_samples.py [--help] [--metadata] [--project NAME]... [--id ID]..."
    flags = (
        "  --project NAME  run only the named sample project (repeatable)\n"
        "  --id ID          run only the named scenario id (repeatable, scoped to the projects)"
    )
    return f"{usage}\n{flags}\nlane metadata:\n{metadata_text()}"


def run_step(
    step: tuple[str, list[str], float, Path | None, Path],
    env: dict[str, str],
) -> int:
    name, command, budget, capture_path, cwd = step
    started = time.monotonic()
    emit(f"step {name}: {' '.join(command)}")
    returncode, output = run_bounded_step(
        f"verify-samples ({name})",
        command,
        budget,
        StepOptions(cwd=cwd, env=env, capture=capture_path is not None),
    )
    if returncode == BOUNDED_STEP_TIMEOUT_EXIT_CODE:
        emit(f"step {name}: exceeded {budget:.0f}s budget ({GATE_SCRIPT_CITATION})")
        return 1
    elapsed = time.monotonic() - started
    if capture_path is not None:
        emit(output)
        capture_path.parent.mkdir(parents=True, exist_ok=True)
        capture_path.write_text(output, encoding="utf-8")
    if returncode != 0:
        emit(f"step {name}: exit {returncode} in {elapsed:.1f}s ({POLICY_CITATION})")
        return 1
    emit(f"step {name}: exit {returncode} in {elapsed:.1f}s")
    return returncode


def run_editor_steps(steps: list[EditorStep], env: dict[str, str]) -> list[tuple[str, int]]:
    results: list[tuple[str, int]] = []
    for step in steps:
        rc = run_step(step, env)
        if rc == 0:
            rc = check_absent_logs(editor_scenario_path(step), step.capture_path)
        results.append((step.name, rc))
    return results


def scenario_report_in(node: object) -> dict[str, object] | None:
    if isinstance(node, dict):
        if "status" in node and "messages" in node:
            return node
        for value in node.values():
            found = scenario_report_in(value)
            if found is not None:
                return found
    elif isinstance(node, list):
        for item in node:
            found = scenario_report_in(item)
            if found is not None:
                return found
    return None


def read_report_text(text: str) -> dict[str, object] | None:
    decoder = json.JSONDecoder()
    report: dict[str, object] | None = None
    for match in re.finditer(r"\{", text):
        try:
            parsed, _ = decoder.raw_decode(text[match.start() :])
        except json.JSONDecodeError:
            continue
        if not isinstance(parsed, dict):
            continue
        found = scenario_report_in(parsed)
        if found is not None:
            report = found
        elif "status" in parsed and report is None:
            report = parsed
    return report


def read_report(report_path: Path) -> dict[str, object] | None:
    try:
        report_text = report_path.read_text(encoding="utf-8")
    except OSError:
        return None
    return read_report_text(report_text)


def report_messages(report: dict[str, object]) -> list[str]:
    messages = report.get("messages")
    if not isinstance(messages, list):
        return []
    texts: list[str] = []
    for entry in messages:
        if isinstance(entry, dict):
            message = entry.get("message")
            if isinstance(message, str):
                texts.append(message)
    return texts


def scenario_scene_paths(scenario_path: Path) -> tuple[str, ...]:
    document = json.loads(scenario_path.read_text(encoding="utf-8"))
    paths: list[str] = []
    scene = document.get("scene")
    if isinstance(scene, str):
        paths.append(scene)
    steps = document.get("steps", [])
    if isinstance(steps, list):
        for step in steps:
            if not isinstance(step, dict):
                continue
            load_scene = step.get("load_scene")
            if isinstance(load_scene, dict) and isinstance(load_scene.get("path"), str):
                paths.append(load_scene["path"])
    return tuple(paths)


def scenario_working_directory(scenario_path: Path, sample_root: Path) -> Path:
    scene_paths = scenario_scene_paths(scenario_path)
    if scene_paths and all((sample_root / path).is_file() for path in scene_paths):
        return sample_root
    return REPO_ROOT


def scenario_absent_logs(scenario_path: Path) -> tuple[str, ...]:
    document = json.loads(scenario_path.read_text(encoding="utf-8"))
    absent = document.get("absent_logs", [])
    if not isinstance(absent, list):
        return ()
    return tuple(item for item in absent if isinstance(item, str))


def check_absent_logs(scenario_path: Path, report_path: Path) -> int:
    forbidden = scenario_absent_logs(scenario_path)
    if not forbidden:
        return 0
    if not report_path.is_file():
        emit(f"{scenario_path.stem}: no run report to check for absent logs at {report_path}")
        return 1
    report = read_report(report_path)
    if report is None:
        emit(f"{scenario_path.stem}: the report carries no result to check for absent logs")
        return 1
    for message in report_messages(report):
        for literal in forbidden:
            if literal in message:
                emit(f"{scenario_path.stem}: the run produced the absent log line: {message}")
                return 1
    return 0


def judged_frame_ms(measured: float, share: float) -> float:
    return measured * (1.0 - min(MAX_CONTENTION_DISCOUNT, max(0.0, share)))


def parse_perf_assert_metrics(checkpoint: dict[str, object]) -> dict[str, float] | None:
    expected = checkpoint.get("expected")
    observed = checkpoint.get("observed")
    if not isinstance(expected, str) or not isinstance(observed, str):
        return None
    max_ceiling = PERF_ASSERT_MAX_RE.search(expected)
    max_observed = PERF_OBSERVED_MAX_RE.search(observed)
    if max_ceiling is None or max_observed is None:
        return None
    metrics = {
        "max_ceiling": float(max_ceiling.group(1)),
        "max_observed": float(max_observed.group(1)),
    }
    avg_ceiling = PERF_ASSERT_AVG_RE.search(expected)
    avg_observed = PERF_OBSERVED_AVG_RE.search(observed)
    if avg_ceiling is not None and avg_observed is not None:
        metrics["avg_ceiling"] = float(avg_ceiling.group(1))
        metrics["avg_observed"] = float(avg_observed.group(1))
    elif avg_ceiling is not None or avg_observed is not None:
        return None
    return metrics


def failed_checkpoints(report: dict[str, object]) -> list[dict[str, object]]:
    checkpoints = report.get("checkpoints")
    if not isinstance(checkpoints, list):
        return []
    failed: list[dict[str, object]] = []
    for checkpoint in checkpoints:
        if not isinstance(checkpoint, dict):
            continue
        if checkpoint.get("status") == "failed":
            failed.append(checkpoint)
    return failed


def failed_checkpoints_are_perf_only(report: dict[str, object]) -> bool:
    failed = failed_checkpoints(report)
    if not failed:
        return False
    return all(parse_perf_assert_metrics(checkpoint) is not None for checkpoint in failed)


def perf_passes_under_contention(checkpoint: dict[str, object], share: float) -> bool:
    metrics = parse_perf_assert_metrics(checkpoint)
    if metrics is None:
        return False
    if judged_frame_ms(metrics["max_observed"], share) > metrics["max_ceiling"]:
        return False
    if "avg_ceiling" not in metrics:
        return True
    judged_avg = judged_frame_ms(metrics["avg_observed"], share)
    return judged_avg <= metrics["avg_ceiling"]


def accept_perf_under_contention(
    report: dict[str, object],
    share: float,
    report_path: Path,
) -> bool:
    failed = failed_checkpoints(report)
    if not failed or not failed_checkpoints_are_perf_only(report):
        return False
    if not all(perf_passes_under_contention(checkpoint, share) for checkpoint in failed):
        return False
    for checkpoint in failed:
        metrics = parse_perf_assert_metrics(checkpoint)
        if metrics is None:
            return False
        judged_max = judged_frame_ms(metrics["max_observed"], share)
        observed = f"max {metrics['max_observed']:.4f} ms"
        judged = f"judged max {judged_max:.4f} ms"
        if "avg_observed" in metrics:
            judged_avg = judged_frame_ms(metrics["avg_observed"], share)
            observed += f", avg {metrics['avg_observed']:.4f} ms"
            judged += f", judged avg {judged_avg:.4f} ms"
        checkpoint["status"] = "passed"
        checkpoint["observed"] = f"{observed}; contention_share={share:.3f}; {judged}"
        checkpoint["reason"] = None
    report["status"] = "passed"
    report["contention_share"] = round(share, 4)
    report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    emit(f"perf_assert accepted on contention-adjusted time (contention_share={share:.3f})")
    return True


def sample_host(contention: HostContention, ours: set[int]) -> None:
    contention.sample()
    ours.update(contention.gate_pids())


def sample_host_until_stopped(
    contention: HostContention,
    ours: set[int],
    stop: threading.Event,
) -> None:
    while not stop.wait(CONTENTION_SAMPLE_INTERVAL_SECONDS):
        sample_host(contention, ours)


def check_report(report_path: Path, captured_path: Path | None = None) -> int:
    if not report_path.is_file():
        emit(f"scenario report missing at {report_path}")
        return 1
    report = read_report(report_path)
    report_status = report.get("status") if report is not None else None
    emit(f"scenario report status: {report_status}")
    if report_status != "passed":
        return 1
    if captured_path is not None:
        captured = captured_path.read_text(encoding="utf-8") if captured_path.is_file() else ""
        if "sweep: pass" not in captured:
            messages = report_messages(report) if report is not None else ()
            if not any("sweep: pass" in message for message in messages):
                emit(f"sweep verdict missing in {captured_path}")
                return 1
    return 0


def scenario_repeat(arguments: Sequence[str]) -> int:
    values = list(arguments)
    index = 0
    repeat = 1
    while index < len(values):
        argument = values[index]
        if argument == "--repeat" and index + 1 < len(values):
            repeat = int(values[index + 1])
            index += 2
            continue
        if argument == "--frame-rates" and index + 1 < len(values):
            index += 2
            continue
        index += 1
    return repeat


def scenario_frame_rates(arguments: Sequence[str]) -> list[float] | None:
    values = list(arguments)
    index = 0
    while index < len(values):
        argument = values[index]
        if argument == "--frame-rates" and index + 1 < len(values):
            rates: list[float] = []
            for part in values[index + 1].split(","):
                rate = float(part.strip())
                if rate <= 0:
                    message = f"invalid --frame-rates entry {part!r}"
                    raise ValueError(message)
                rates.append(rate)
            if not rates:
                message = "--frame-rates requires at least one rate"
                raise ValueError(message)
            return rates
        index += 1
    return None


def hosted_scenario_command(project_dir: Path) -> list[str]:
    return [str(PLAYER_BINARY), "--project", str(project_dir), "--control-stdio"]


def hosted_scenario_request(
    scenario_path: Path,
    repeat: int,
    frame_rates: list[float] | None = None,
) -> dict[str, object]:
    request: dict[str, object] = {
        "cmd": "scenario",
        "path": str(scenario_path),
        "repeat": repeat,
    }
    if frame_rates is not None:
        request["frame_rates"] = list(frame_rates)
    return request


def parse_scenario_cli_arguments(
    arguments: Sequence[str],
) -> tuple[int, list[float] | None]:
    repeat = 1
    frame_rates: list[float] | None = None
    index = 0
    while index < len(arguments):
        item = arguments[index]
        if item == "--repeat" and index + 1 < len(arguments):
            repeat = int(arguments[index + 1])
            index += 2
            continue
        if item == "--frame-rates" and index + 1 < len(arguments):
            frame_rates = [float(part) for part in arguments[index + 1].split(",") if part.strip()]
            if not frame_rates:
                message = "scenario --frame-rates requires at least one positive rate"
                raise ScenarioControlError(message)
            index += 2
            continue
        index += 1
    return repeat, frame_rates


def scenario_control_command(bundle_dir: Path) -> list[str]:
    return [str(PLAYER_BINARY), str(bundle_dir), "--control-stdio"]


def scenario_control_request(record: ScenarioRecord, base_directory: Path) -> dict[str, object]:
    repeat, frame_rates = parse_scenario_cli_arguments(record.arguments)
    request: dict[str, object] = {
        "cmd": "scenario",
        "path": str(record.scenario_path),
        "base_directory": str(base_directory),
        "repeat": repeat,
    }
    if frame_rates is not None:
        request["frame_rates"] = frame_rates
    return request


def write_scenario_report(
    report_path: Path,
    payload: dict[str, object],
    *,
    expect_sweep: bool,
) -> None:
    report = payload.get("report")
    if not isinstance(report, dict):
        message = "control-stdio scenario response lacks a report object"
        raise ScenarioControlError(message)
    report_path.parent.mkdir(parents=True, exist_ok=True)
    body = json.dumps(report, indent=2, sort_keys=True)
    if expect_sweep:
        sweep = payload.get("sweep")
        if sweep not in ("pass", "fail"):
            message = "control-stdio scenario response lacks a sweep verdict"
            raise ScenarioControlError(message)
        body = f"{body}\nsweep: {sweep}\n"
    report_path.write_text(body, encoding="utf-8")


def run_hosted_scenario_once(
    record: ScenarioRecord,
    env: dict[str, str],
    bundle_dir: Path,
    report_path: Path,
) -> tuple[int, float]:
    name = f"scenario-{record_key(record)}"
    cwd = scenario_working_directory(record.scenario_path, record.sample_root)
    command = scenario_control_command(bundle_dir)
    emit(f"step {name}: {' '.join(command)}")
    contention = HostContention(os.getpid())
    ours: set[int] = set()
    sample_host(contention, ours)
    stop = threading.Event()
    sampler = threading.Thread(
        target=sample_host_until_stopped,
        args=(contention, ours, stop),
        daemon=True,
    )
    sampler.start()
    started = time.monotonic()
    deadline = started + RUN_BUDGET_SECONDS
    responses: queue.Queue[str | None] = queue.Queue()
    process = subprocess.Popen(
        command,
        cwd=cwd,
        env=env,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    if process.pid is not None:
        ours.add(process.pid)
    threading.Thread(
        target=pump_control_responses,
        args=(process, responses),
        daemon=True,
    ).start()
    errors: list[str] = []
    threading.Thread(
        target=pump_control_errors,
        args=(process, errors),
        daemon=True,
    ).start()
    expect_sweep = "--frame-rates" in record.arguments
    try:
        request = scenario_control_request(record, cwd)
        payload = control_request(process, responses, deadline, request)
        write_scenario_report(report_path, payload, expect_sweep=expect_sweep)
    except (PackagedProofError, ScenarioControlError, ValueError) as error:
        emit(f"step {name}: {error}")
        if errors:
            emit("".join(errors))
        stop_control_process(process, SCENARIO_CONTROL_STOP_TIMEOUT_SECONDS)
        return 1, 0.0
    finally:
        stop.set()
        sampler.join()
        sample_host(contention, ours)
    stop_control_process(process, SCENARIO_CONTROL_STOP_TIMEOUT_SECONDS)
    elapsed = time.monotonic() - started
    share = contention.share(elapsed, extra_roots=tuple(ours))
    emit(f"step {name}: exit 0 in {elapsed:.1f}s (contention_share={share:.3f})")
    if errors:
        emit("".join(errors))
    captured_path = report_path if expect_sweep else None
    status = check_report(report_path, captured_path)
    return status, share


def run_hosted_scenario(
    record: ScenarioRecord,
    env: dict[str, str],
    bundle_dir: Path,
    report_path: Path,
) -> int:
    status, share = run_hosted_scenario_once(record, env, bundle_dir, report_path)
    if status == 0:
        return check_absent_logs(record.scenario_path, report_path)
    report = read_report(report_path)
    if report is None or not failed_checkpoints_are_perf_only(report):
        return status
    if accept_perf_under_contention(report, share, report_path):
        return check_absent_logs(record.scenario_path, report_path)
    emit(
        f"{record_key(record)} breached its frame budget; re-measuring once on "
        "contention-adjusted time"
    )
    status, share = run_hosted_scenario_once(record, env, bundle_dir, report_path)
    if status == 0:
        return check_absent_logs(record.scenario_path, report_path)
    report = read_report(report_path)
    if report is not None and accept_perf_under_contention(report, share, report_path):
        return check_absent_logs(record.scenario_path, report_path)
    return status


def run_scenario(
    record: ScenarioRecord,
    env: dict[str, str],
    report_dir: Path = REPORT_DIR,
    bundle_dir: Path | None = None,
) -> int:
    report_path = report_dir / f"{record_key(record)}_report.json"
    staged = bundle_dir
    if staged is None:
        stage_dir = native_stage_dir(record.project)
        staged = stage_project_bundle(record.sample_root, stage_dir, env)
        if staged is None:
            emit(f"scenario-{record_key(record)}: staging the sample bundle failed")
            return 1
    return run_hosted_scenario(record, env, staged, report_path)


def native_launch_projects(
    manifests: list[sample_manifest.SampleManifest], repo_root: Path
) -> list[tuple[str, Path]]:
    projects: list[tuple[str, Path]] = []
    for manifest in manifests:
        if not sample_manifest.entries_for_front_end(manifest, "scripted"):
            continue
        projects.append((manifest.project, project_dir_of(manifest, repo_root)))
    return projects


def native_stage_dir(project: str) -> Path:
    return REPORT_DIR / f"bundle-{project}"


def native_launch_stage_dir(project: str) -> Path:
    return REPORT_DIR / f"native-bundle-{project}"


def stage_command(project_dir: Path, stage_dir: Path) -> list[str]:
    return [str(PLAYER_BINARY), "--project", str(project_dir), "--stage", str(stage_dir)]


def native_launch_command(bundle_dir: Path) -> list[str]:
    return [str(PLAYER_BINARY), str(bundle_dir), "--frames", str(NATIVE_LAUNCH_FRAMES)]


def staged_bundle_path(output: str) -> Path | None:
    for line in output.splitlines():
        if not line.startswith("staged_bundle="):
            continue
        raw = line.removeprefix("staged_bundle=").strip()
        if not raw:
            return None
        path = Path(raw)
        if not path.is_absolute():
            path = REPO_ROOT / path
        return path.resolve()
    return None


def stage_project_bundle(project_dir: Path, stage_dir: Path, env: dict[str, str]) -> Path | None:
    name = f"stage-bundle-{project_dir.name}"
    command = stage_command(project_dir, stage_dir)
    emit(f"step {name}: {' '.join(command)}")
    started = time.monotonic()
    returncode, output = run_bounded_step(
        f"verify-samples ({name})",
        command,
        BUILD_BUDGET_SECONDS,
        StepOptions(env=env),
    )
    if returncode == BOUNDED_STEP_TIMEOUT_EXIT_CODE:
        emit(f"step {name}: exceeded {BUILD_BUDGET_SECONDS:.0f}s budget ({GATE_SCRIPT_CITATION})")
        return None
    elapsed = time.monotonic() - started
    emit(output)
    emit(f"step {name}: exit {returncode} in {elapsed:.1f}s")
    if returncode != 0:
        return None
    bundle_dir = staged_bundle_path(output)
    if bundle_dir is None:
        emit(f"step {name}: the player reported no staged bundle")
        return None
    if not (bundle_dir / BUNDLE_MANIFEST_NAME).is_file():
        emit(f"step {name}: the staged bundle at {bundle_dir} carries no {BUNDLE_MANIFEST_NAME}")
        return None
    return bundle_dir


def native_scripted_launch(bundle_dir: Path, env: dict[str, str], name: str) -> int:
    command = native_launch_command(bundle_dir)
    emit(f"step {name}: {' '.join(command)}")
    started = time.monotonic()
    returncode, output = run_bounded_step(
        f"verify-samples ({name})",
        command,
        RUN_BUDGET_SECONDS,
        StepOptions(env=env),
    )
    if returncode == BOUNDED_STEP_TIMEOUT_EXIT_CODE:
        emit(f"step {name}: exceeded {RUN_BUDGET_SECONDS:.0f}s budget ({GATE_SCRIPT_CITATION})")
        return 1
    elapsed = time.monotonic() - started
    emit(output)
    emit(f"step {name}: exit {returncode} in {elapsed:.1f}s")
    if returncode != 0:
        emit(f"step {name}: the launch failed ({POLICY_CITATION})")
        return returncode
    if "script_host=coreclr" not in output:
        emit(f"step {name}: the player did not report script_host=coreclr ({POLICY_CITATION})")
        return 1
    if f"frames_stepped={NATIVE_LAUNCH_FRAMES}" not in output:
        emit(
            f"step {name}: the player did not report frames_stepped={NATIVE_LAUNCH_FRAMES} "
            f"({POLICY_CITATION})"
        )
        return 1
    return 0


def native_scripted_launches(
    manifests: list[sample_manifest.SampleManifest],
    repo_root: Path,
    env: dict[str, str],
) -> list[tuple[str, int]]:
    results: list[tuple[str, int]] = []
    for project, project_dir in native_launch_projects(manifests, repo_root):
        name = f"native-scripted-launch:{project}"
        stage_dir = native_launch_stage_dir(project)
        stage_dir.parent.mkdir(parents=True, exist_ok=True)
        try:
            bundle_dir = stage_project_bundle(project_dir, stage_dir, env)
            if bundle_dir is None:
                results.append((name, 1))
                continue
            results.append((name, native_scripted_launch(bundle_dir, env, name)))
        finally:
            shutil.rmtree(stage_dir, ignore_errors=True)
    return results


def pump_control_responses(
    process: subprocess.Popen[str],
    responses: queue.Queue[str | None],
) -> None:
    if process.stdout is not None:
        for line in process.stdout:
            responses.put(line)
    responses.put(None)


def pump_control_errors(process: subprocess.Popen[str], errors: list[str]) -> None:
    if process.stderr is not None:
        errors.extend(process.stderr)


def stop_control_process(
    process: subprocess.Popen[str],
    timeout_seconds: float = CONTROL_STDIO_STOP_TIMEOUT_SECONDS,
) -> None:
    if process.stdin is not None:
        with contextlib.suppress(OSError):
            process.stdin.close()
    if process.poll() is None:
        try:
            process.wait(timeout=timeout_seconds)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def control_request(
    process: subprocess.Popen[str],
    responses: queue.Queue[str | None],
    deadline: float,
    command: dict[str, object],
) -> dict[str, object]:
    if process.stdin is None:
        message = "control-stdio stdin is closed"
        raise PackagedProofError(message)
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        message = "the packaged-player replay exceeded its time budget"
        raise PackagedProofError(message)
    try:
        process.stdin.write(json.dumps(command) + "\n")
        process.stdin.flush()
        line = responses.get(timeout=remaining)
    except OSError as error:
        message = f"control-stdio write failed: {error}"
        raise PackagedProofError(message) from error
    except queue.Empty as error:
        message = "control-stdio timed out without a response"
        raise PackagedProofError(message) from error
    if line is None:
        message = "control-stdio closed the connection without a response"
        raise PackagedProofError(message)
    try:
        payload = json.loads(line)
    except ValueError as error:
        message = f"control-stdio returned invalid JSON: {error}"
        raise PackagedProofError(message) from error
    if not isinstance(payload, dict):
        message = "control-stdio returned a non-object response"
        raise PackagedProofError(message)
    if payload.get("ok") is not True:
        detail = payload.get("error", "unknown error")
        message = f"control-stdio command {command['cmd']} failed: {detail}"
        raise PackagedProofError(message)
    return payload


def game_score(lines: Sequence[str], patterns: Sequence[re.Pattern[str]]) -> int | None:
    score: int | None = None
    for line in lines:
        for pattern in patterns:
            match = pattern.search(line)
            if match is None:
                continue
            try:
                value = int(match.group(1))
            except (IndexError, ValueError):
                continue
            if score is None or value > score:
                score = value
    return score


def missing_packaged_assertions(
    errors: Sequence[str],
    assertions: Sequence[str],
) -> tuple[str, ...]:
    patterns = compile_assertions(assertions)
    return tuple(
        pattern.pattern for pattern in patterns if not any(pattern.search(line) for line in errors)
    )


def packaged_run_failures(
    report: dict[str, object],
    errors: Sequence[str],
    assertions: Sequence[str],
) -> tuple[str, ...]:
    status = report.get("status")
    failures: list[str] = []
    if status != "passed":
        failures.append(f"the scenario report status is {status!r}")
    failures.extend(missing_packaged_assertions(errors, assertions))
    return tuple(failures)


def bundle_manifest_scene_paths(bundle_dir: Path) -> dict[str, str]:
    manifest = (bundle_dir / BUNDLE_MANIFEST_NAME).read_text(encoding="utf-8")
    entries: dict[str, dict[str, str]] = {}
    for line in manifest.splitlines():
        match = BUNDLE_ENTRY_FIELD_RE.match(line)
        if match is None:
            continue
        entries.setdefault(match.group(1), {})[match.group(2)] = match.group(3)
    return {
        fields["source_path"]: fields["staged_path"]
        for fields in entries.values()
        if "source_path" in fields and "staged_path" in fields
    }


def packaged_source_scene_path(scene_path: str, base_dir: Path, project_dir: Path) -> str:
    resolved = (base_dir / scene_path).resolve()
    try:
        relative = resolved.relative_to(project_dir.resolve())
    except ValueError as error:
        message = f"the scene {scene_path!r} resolves outside the project {project_dir}"
        raise PackagedProofError(message) from error
    return relative.as_posix()


def packaged_cooked_scene_path(
    scene_path: str,
    base_dir: Path,
    project_dir: Path,
    bundle_dir: Path,
    scenes: dict[str, str],
) -> str:
    source_path = packaged_source_scene_path(scene_path, base_dir, project_dir)
    staged_path = scenes.get(source_path)
    if staged_path is None:
        message = f"the packaged bundle carries no cooked scene for {source_path!r}"
        raise PackagedProofError(message)
    return str(bundle_dir.resolve() / staged_path)


def _rewrite_packaged_checkpoints(document: dict[str, object], scenario_dir: Path) -> None:
    checkpoints = document.get("checkpoints")
    if not isinstance(checkpoints, list):
        return
    for checkpoint in checkpoints:
        if not isinstance(checkpoint, dict):
            continue
        reference = checkpoint.get("reference")
        if not isinstance(reference, str) or Path(reference).is_absolute():
            continue
        checkpoint["reference"] = str((scenario_dir / reference).resolve())


def _resolve_packaged_steps(
    document: dict[str, object],
    base_dir: Path,
    project_dir: Path,
    bundle_dir: Path,
    scenes: dict[str, str],
) -> None:
    steps = document.get("steps")
    if not isinstance(steps, list):
        return
    for step in steps:
        if not isinstance(step, dict):
            continue
        load_scene = step.get("load_scene")
        if not isinstance(load_scene, dict):
            continue
        path = load_scene.get("path")
        if isinstance(path, str):
            load_scene["path"] = packaged_cooked_scene_path(
                path, base_dir, project_dir, bundle_dir, scenes
            )


def packaged_scenario_document(
    scenario_path: Path,
    project_dir: Path,
    bundle_dir: Path,
) -> dict[str, object]:
    document = json.loads(scenario_path.read_text(encoding="utf-8"))
    if not isinstance(document, dict):
        message = f"the scenario document at {scenario_path} is not a JSON object"
        raise PackagedProofError(message)
    base_dir = scenario_working_directory(scenario_path, project_dir)
    scenes = bundle_manifest_scene_paths(bundle_dir)
    _rewrite_packaged_checkpoints(document, scenario_path.parent)
    scene = document.get("scene")
    if isinstance(scene, str):
        document["scene"] = packaged_cooked_scene_path(
            scene, base_dir, project_dir, bundle_dir, scenes
        )
    _resolve_packaged_steps(document, base_dir, project_dir, bundle_dir, scenes)
    return document


def packaged_scenario_request(
    document: dict[str, object],
    project_dir: Path,
    repeat: int = PACKAGED_SCENARIO_REPEAT,
    frame_rates: list[float] | None = None,
) -> dict[str, object]:
    request: dict[str, object] = {
        "cmd": "scenario",
        "document": document,
        "base_directory": str(project_dir),
        "repeat": repeat,
    }
    if frame_rates is not None:
        request["frame_rates"] = list(frame_rates)
    return request


def packaged_replay_command(executable: Path) -> list[str]:
    return [str(executable), "--control-stdio"]


def drive_packaged_scenario(
    process: subprocess.Popen[str],
    responses: queue.Queue[str | None],
    deadline: float,
    request: dict[str, object],
) -> dict[str, object]:
    payload = control_request(process, responses, deadline, request)
    report = payload.get("report")
    if not isinstance(report, dict):
        message = "the packaged player's scenario response carries no report"
        raise PackagedProofError(message)
    if request.get("frame_rates") is not None:
        sweep = payload.get("sweep")
        if sweep not in ("pass", "fail"):
            message = "the packaged player's scenario response carries no sweep verdict"
            raise PackagedProofError(message)
        if sweep != "pass":
            message = f"the packaged player's frame-rate sweep failed: {sweep}"
            raise PackagedProofError(message)
    return report


def packaged_player_scenario(
    executable: Path,
    env: dict[str, str],
    name: str,
    request: dict[str, object],
    assertions: Sequence[str],
) -> int:
    command = packaged_replay_command(executable)
    emit(f"step {name}: {' '.join(command)}")
    started = time.monotonic()
    deadline = started + RUN_BUDGET_SECONDS
    responses: queue.Queue[str | None] = queue.Queue()
    process = subprocess.Popen(
        command,
        cwd=REPO_ROOT,
        env=env,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    threading.Thread(
        target=pump_control_responses,
        args=(process, responses),
        daemon=True,
    ).start()
    errors: list[str] = []
    error_pump = threading.Thread(
        target=pump_control_errors,
        args=(process, errors),
        daemon=True,
    )
    error_pump.start()
    try:
        report = drive_packaged_scenario(process, responses, deadline, request)
    except PackagedProofError as error:
        emit(f"step {name}: {error}")
        stop_control_process(process)
        error_pump.join(CONTROL_STDIO_STOP_TIMEOUT_SECONDS)
        return 1
    stop_control_process(process)
    error_pump.join(CONTROL_STDIO_STOP_TIMEOUT_SECONDS)
    elapsed = time.monotonic() - started
    failures = packaged_run_failures(report, errors, assertions)
    if failures:
        emit(f"step {name}: {'; '.join(failures)}")
        return 1
    emit(f"step {name}: the scenario passed and every assertion matched in {elapsed:.1f}s")
    return 0


PACKAGE_TARGETS: tuple[str, ...] = ("macos", "windows", "linux")
LAUNCHED_PACKAGE_TARGET: str = "macos"
PACKAGE_TARGET_RUNTIME_LIBRARY: dict[str, str] = {
    "macos": RUNTIME_LIBRARY_FILENAME,
    "windows": "unitas_runtime.dll",
    "linux": "libunitas_runtime.so",
}
PACKAGE_TARGET_ARTIFACT_MAGIC: dict[str, tuple[bytes, ...]] = {
    "macos": (
        b"\xcf\xfa\xed\xfe",
        b"\xce\xfa\xed\xfe",
        b"\xce\xed\xfa\xfe",
        b"\xfe\xed\xfa\xcf",
        b"\xca\xfe\xba\xbe",
        b"\xbe\xba\xfe\xca",
        b"\xca\xfe\xba\xbf",
        b"\xbf\xba\xfe\xca",
    ),
    "windows": (b"MZ",),
    "linux": (b"\x7fELF",),
}
EXTERNALLY_UNAVAILABLE_STATE = "externally_unavailable"
MACOS_LAUNCHER_BINARY_RE = re.compile(r'exec\s+"\$here/([^"]+)"')


def package_output_lines(lines: list[str], key: str, target: str) -> list[str]:
    prefix = f"{key}[{target}]="
    return [line for line in lines if line.startswith(prefix)]


def check_package_report_identity(target: str, report: dict[str, object]) -> None:
    identifier = report["build_identifier"]
    if not isinstance(identifier, str) or not identifier:
        message = f"the {target} build report has no build identifier"
        raise PackagedProofError(message)
    report_target = report["target"]
    if not isinstance(report_target, str) or not report_target.startswith(f"{target}-"):
        message = f"the {target} build report names target {report_target!r}"
        raise PackagedProofError(message)
    scenes = report["included_scenes"]
    if not isinstance(scenes, list) or not scenes:
        message = f"the {target} build report names no scenes"
        raise PackagedProofError(message)
    assets = report["assets"]
    if not isinstance(assets, list) or not assets:
        message = f"the {target} build report names no assets"
        raise PackagedProofError(message)


def check_package_report_sizes(target: str, report: dict[str, object]) -> None:
    total = report["total_size_bytes"]
    if not isinstance(total, int) or isinstance(total, bool) or total <= 0:
        message = f"the {target} build report carries no total size"
        raise PackagedProofError(message)
    contributors = report["major_contributors"]
    if not isinstance(contributors, list) or not contributors:
        message = f"the {target} build report carries no per-item sizes"
        raise PackagedProofError(message)
    for contributor in contributors:
        if not isinstance(contributor, dict):
            message = f"the {target} build report carries a malformed size entry"
            raise PackagedProofError(message)
        size = contributor.get("size_bytes")
        if not isinstance(size, int) or isinstance(size, bool):
            message = f"the {target} build report carries a malformed size entry"
            raise PackagedProofError(message)


def check_package_report_fields(target: str, report: dict[str, object]) -> None:
    required = (
        "build_identifier",
        "target",
        "included_scenes",
        "assets",
        "total_size_bytes",
        "major_contributors",
    )
    missing = [field for field in required if field not in report]
    if missing:
        names = ", ".join(missing)
        message = f"the {target} build report lacks fields: {names}"
        raise PackagedProofError(message)
    check_package_report_identity(target, report)
    check_package_report_sizes(target, report)


def check_package_not_launched(target: str, report: dict[str, object]) -> None:
    startup = report.get("startup_time")
    if not isinstance(startup, dict) or startup.get("status") != "unavailable":
        message = f"the {target} build report claims a launch this host never performed"
        raise PackagedProofError(message)
    warnings = report.get("warnings")
    if not isinstance(warnings, list):
        message = f"the {target} build report carries no warnings list"
        raise PackagedProofError(message)
    codes = [warning.get("code") for warning in warnings if isinstance(warning, dict)]
    if "package.not_launched" not in codes:
        message = f"the {target} build report does not record that it was not launched"
        raise PackagedProofError(message)


def packaged_bundle_dir(app_path: Path) -> Path | None:
    manifests = sorted(app_path.rglob(BUNDLE_MANIFEST_NAME))
    if len(manifests) != 1:
        return None
    return manifests[0].parent


def read_package_report(report_path: Path) -> dict[str, object]:
    try:
        report = json.loads(report_path.read_text(encoding="utf-8"))
    except ValueError as error:
        emit(f"build report at {report_path} does not parse: {error}")
        message = "build report does not parse"
        raise PackagedProofError(message) from error
    if not isinstance(report, dict):
        emit(f"build report at {report_path} is not a JSON object")
        message = "build report is not an object"
        raise PackagedProofError(message)
    return report


def check_packaged_runtime_library(target: str, app_path: Path) -> None:
    bundle_dir = packaged_bundle_dir(app_path)
    if bundle_dir is None:
        emit(f"packaged {target} artifact carries no {BUNDLE_MANIFEST_NAME}")
        message = f"packaged {target} artifact carries no bundle manifest"
        raise PackagedProofError(message)
    filename = PACKAGE_TARGET_RUNTIME_LIBRARY[target]
    runtime_library = bundle_dir / filename
    if not runtime_library.is_file():
        emit(f"packaged {target} layout at {bundle_dir} lacks {filename}")
        message = f"packaged {target} layout lacks the runtime library"
        raise PackagedProofError(message)
    emit(f"packaged {target} layout carries {filename} at {runtime_library}")


def artifact_magic(path: Path) -> bytes:
    try:
        with path.open("rb") as handle:
            return handle.read(4)
    except OSError as error:
        emit(f"artifact at {path} does not read: {error}")
        message = "artifact does not read"
        raise PackagedProofError(message) from error


def launched_binary(target: str, path: Path) -> Path | None:
    if target != "macos":
        return None
    try:
        script = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    match = MACOS_LAUNCHER_BINARY_RE.search(script)
    if match is None:
        return None
    candidate = path.parent / match.group(1)
    return candidate if candidate.is_file() else None


def check_artifact_magic(target: str, path: Path) -> None:
    expected = PACKAGE_TARGET_ARTIFACT_MAGIC[target]
    magic = artifact_magic(path)
    if any(magic.startswith(candidate) for candidate in expected):
        return
    binary = launched_binary(target, path)
    if binary is not None:
        binary_magic = artifact_magic(binary)
        if any(binary_magic.startswith(candidate) for candidate in expected):
            emit(
                f"the {target} launcher at {path} runs {binary}, "
                f"which carries the target's file magic"
            )
            return
    emit(f"the {target} launch artifact at {path} carries foreign file magic {magic!r}")
    message = f"the {target} launch artifact is not a {target} executable"
    raise PackagedProofError(message)


def report_target_entry(
    report: dict[str, object], key: str, target: str
) -> dict[str, object] | None:
    entries = report.get(key)
    if not isinstance(entries, list):
        return None
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        identifier = entry.get("target")
        if isinstance(identifier, str) and identifier.startswith(f"{target}-"):
            record: dict[str, object] = {str(name): value for name, value in entry.items()}
            return record
    return None


def unavailable_report_record(target: str, report: dict[str, object]) -> dict[str, object] | None:
    for key in ("desktop_packaging", "target_availability"):
        entry = report_target_entry(report, key, target)
        if entry is not None and entry.get("state") == EXTERNALLY_UNAVAILABLE_STATE:
            return entry
    return None


def check_unavailable_report(target: str, report: dict[str, object]) -> None:
    report_target = report.get("target")
    if not isinstance(report_target, str) or not report_target.startswith(f"{target}-"):
        emit(f"the {target} build report names target {report_target!r}")
        message = f"the {target} build report names another target"
        raise PackagedProofError(message)
    record = unavailable_report_record(target, report)
    if record is None:
        emit(f"the {target} build report records no unavailable toolchain")
        message = f"the {target} build report records no unavailable toolchain"
        raise PackagedProofError(message)
    recorded_tool = record.get("tool")
    required_range = record.get("required_range")
    recorded_action = record.get("resolving_action")
    if not isinstance(recorded_tool, str) or not recorded_tool.strip():
        emit(f"the {target} build report records no unavailable tool")
        message = f"the {target} build report records no unavailable tool"
        raise PackagedProofError(message)
    if not isinstance(required_range, str) or not required_range.strip():
        emit(f"the {target} build report records no required toolchain range")
        message = f"the {target} build report records no required toolchain range"
        raise PackagedProofError(message)
    if not isinstance(recorded_action, str) or not recorded_action.strip():
        emit(f"the {target} build report records no resolving action")
        message = f"the {target} build report records no resolving action"
        raise PackagedProofError(message)
    presented = (
        record.get("app_path"),
        record.get("launch_artifact"),
        report.get("output_location"),
        report.get("launch_artifact"),
    )
    if any(presented):
        emit(f"the {target} build report presents an artifact for an unavailable target")
        message = f"the {target} build report presents an artifact for an unavailable target"
        raise PackagedProofError(message)
    emit(
        f"unavailable {target}: {recorded_tool} requires {required_range}; "
        f"resolving action: {recorded_action}"
    )


def check_unavailable_target(
    target: str,
    reports: list[str],
    unavailable: list[str],
    resolving: list[str],
) -> None:
    if len(reports) != 1:
        message = f"packaging output lacks one build_report for {target}"
        raise PackagedProofError(message)
    if len(unavailable) != 1 or len(resolving) != 1:
        emit(f"the unavailable claim for {target} lacks its tool or resolving action")
        message = f"the unavailable claim for {target} lacks its tool or resolving action"
        raise PackagedProofError(message)
    tool = unavailable[0].removeprefix(f"unavailable[{target}]=")
    action = resolving[0].removeprefix(f"resolving_action[{target}]=")
    if not tool.strip() or not action.strip():
        emit(f"the unavailable claim for {target} names no tool or resolving action")
        message = f"the unavailable claim for {target} names no tool or resolving action"
        raise PackagedProofError(message)
    report_path = Path(reports[0].removeprefix(f"build_report[{target}]="))
    if not report_path.is_file():
        emit(f"build report missing at {report_path}")
        message = "build report missing"
        raise PackagedProofError(message)
    report = read_package_report(report_path)
    check_unavailable_report(target, report)


def check_packaged_report_outcome(target: str, report: dict[str, object]) -> tuple[int, str]:
    outcome = report.get("outcome")
    if outcome != "succeeded":
        emit(f"the {target} build report records outcome {outcome!r}")
        message = f"the {target} build report does not record a succeeded build"
        raise PackagedProofError(message)
    findings = report.get("compatibility_findings")
    if not isinstance(findings, list) or not findings:
        emit("build report has no compatibility findings")
        message = "empty compatibility findings"
        raise PackagedProofError(message)
    licensing = report.get("licensing")
    if not isinstance(licensing, dict) or not licensing.get("governing_license"):
        emit("build report has no license record")
        message = "missing license record"
        raise PackagedProofError(message)
    entry = report_target_entry(report, "desktop_packaging", target)
    if entry is not None and entry.get("state") == EXTERNALLY_UNAVAILABLE_STATE:
        emit(f"the {target} build report records the target as externally unavailable")
        message = f"the {target} build report contradicts the packaged artifact"
        raise PackagedProofError(message)
    return len(findings), str(licensing["governing_license"])


def check_launch_artifact_identity(target: str, report: dict[str, object], path: Path) -> None:
    if not path.is_file():
        emit(f"launch artifact missing at {path}")
        message = "launch artifact missing"
        raise PackagedProofError(message)
    check_artifact_magic(target, path)
    recorded = report.get("launch_artifact")
    if not isinstance(recorded, str) or not recorded:
        emit(f"the {target} build report records no launch artifact")
        message = f"the {target} build report records no launch artifact"
        raise PackagedProofError(message)
    if Path(recorded).resolve() != path.resolve():
        emit(
            f"the {target} build report records {recorded} while the packaging output names {path}"
        )
        message = f"the {target} build report and the packaging output disagree on the artifact"
        raise PackagedProofError(message)


def check_packaged_artifact(
    target: str,
    packaged: list[str],
    reports: list[str],
    launchers: list[str],
) -> tuple[Path, Path]:
    if len(packaged) != 1 or len(reports) != 1 or len(launchers) != 1:
        message = (
            f"packaging output lacks one packaged_app/build_report/launch_artifact set for {target}"
        )
        raise PackagedProofError(message)
    app_path = Path(packaged[0].removeprefix(f"packaged_app[{target}]="))
    if not app_path.is_dir():
        emit(f"packaged artifact missing at {app_path}")
        message = "packaged artifact missing"
        raise PackagedProofError(message)
    report_path = Path(reports[0].removeprefix(f"build_report[{target}]="))
    if not report_path.is_file():
        emit(f"build report missing at {report_path}")
        message = "build report missing"
        raise PackagedProofError(message)
    report = read_package_report(report_path)
    check_package_report_fields(target, report)
    finding_count, license_name = check_packaged_report_outcome(target, report)
    launch_artifact = Path(launchers[0].removeprefix(f"launch_artifact[{target}]="))
    check_launch_artifact_identity(target, report, launch_artifact)
    if target == LAUNCHED_PACKAGE_TARGET:
        emit(
            f"packaged artifact: {app_path}; build report: {report_path} "
            f"({finding_count} compatibility findings, license {license_name})"
        )
    else:
        check_package_not_launched(target, report)
        emit(
            f"packaged artifact: {app_path}; build report: {report_path} "
            f"(built on this host, not launched here: {target} players do not run "
            f"on this machine)"
        )
    check_packaged_runtime_library(target, app_path)
    return launch_artifact, app_path


def check_packaged_target(target: str, lines: list[str]) -> tuple[Path | None, Path | None]:
    packaged = package_output_lines(lines, "packaged_app", target)
    reports = package_output_lines(lines, "build_report", target)
    launchers = package_output_lines(lines, "launch_artifact", target)
    unavailable = package_output_lines(lines, "unavailable", target)
    resolving = package_output_lines(lines, "resolving_action", target)
    if not packaged and not launchers:
        check_unavailable_target(target, reports, unavailable, resolving)
        return None, None
    if unavailable or resolving:
        emit(f"the packaging output mixes a packaged and an unavailable claim for {target}")
        message = f"the packaging output mixes a packaged and an unavailable claim for {target}"
        raise PackagedProofError(message)
    return check_packaged_artifact(target, packaged, reports, launchers)


def check_packaged_report(log_path: Path) -> tuple[Path, Path]:
    if not log_path.is_file():
        emit(f"packaging log missing at {log_path}")
        message = "packaging log missing"
        raise PackagedProofError(message)
    lines = log_path.read_text(encoding="utf-8").splitlines()
    launch_artifacts: dict[str, Path] = {}
    app_paths: dict[str, Path] = {}
    for target in PACKAGE_TARGETS:
        launch_artifact, app_path = check_packaged_target(target, lines)
        if launch_artifact is None or app_path is None:
            continue
        launch_artifacts[target] = launch_artifact
        app_paths[target] = app_path
    if LAUNCHED_PACKAGE_TARGET not in app_paths:
        emit(f"the host target {LAUNCHED_PACKAGE_TARGET} was not packaged")
        message = f"the host target {LAUNCHED_PACKAGE_TARGET} was not packaged"
        raise PackagedProofError(message)
    bundle_dir = packaged_bundle_dir(app_paths[LAUNCHED_PACKAGE_TARGET])
    if bundle_dir is None:
        emit(f"packaged artifact carries no {BUNDLE_MANIFEST_NAME}")
        message = "packaged artifact carries no bundle manifest"
        raise PackagedProofError(message)
    return launch_artifacts[LAUNCHED_PACKAGE_TARGET], bundle_dir


def package_command(project_dir: Path, output_dir: Path) -> list[str]:
    return [
        str(PLAYER_BINARY),
        "--package-desktop",
        str(output_dir),
        "--project",
        str(project_dir),
    ]


def packaged_step_outcome(
    contracts: Sequence[tuple[str, sample_manifest.ScenarioEntry]],
    selection: LaneSelection,
) -> str:
    if contracts:
        return PACKAGED_RUN
    if selection.requested:
        return PACKAGED_SKIP
    return PACKAGED_FAIL


def report_packaged_outcome(name: str, outcome: str) -> int:
    if outcome == PACKAGED_SKIP:
        emit(f"{name}: not in selection")
        return 0
    emit(
        f"step {name}: the manifests declare no packaged replay contract; "
        "the full lane requires one"
    )
    return 1


def package_project(
    project: str,
    project_dir: Path,
    env: dict[str, str],
) -> tuple[Path, Path] | None:
    log_path = REPORT_DIR / f"package-{project}.log"
    rc = run_step(
        (
            f"package-{project}",
            package_command(project_dir, PACKAGED_DIR / project),
            BUILD_BUDGET_SECONDS,
            log_path,
            REPO_ROOT,
        ),
        env,
    )
    if rc != 0:
        emit(f"step package-{project}: packaging failed (exit {rc})")
        return None
    try:
        return check_packaged_report(log_path)
    except PackagedProofError:
        return None


def run_packaged_contract(
    project: str,
    contract: sample_manifest.ScenarioEntry,
    env: dict[str, str],
    project_dir: Path,
    packaged: tuple[Path, Path] | None = None,
) -> int:
    name = f"packaged-{project}:{contract.id}"
    if contract.packaged is None or not contract.packaged.assertions:
        emit(f"step {name}: the manifest declares no packaged assertion for this contract")
        return 1
    if packaged is None:
        packaged = package_project(project, project_dir, env)
    if packaged is None:
        emit(f"step {name}: the project carries no packaged build")
        return 1
    executable, bundle_dir = packaged
    try:
        document = packaged_scenario_document(
            project_dir / contract.scenario,
            project_dir,
            bundle_dir,
        )
    except (PackagedProofError, OSError, ValueError) as error:
        emit(f"step {name}: {error}")
        return 1
    emit(f"step {name}: the packaged player launches the bundle at {bundle_dir}")
    _, frame_rates = parse_scenario_cli_arguments(contract.arguments)
    request = packaged_scenario_request(document, project_dir, frame_rates=frame_rates)
    return packaged_player_scenario(
        executable,
        env,
        name,
        request,
        contract.packaged.assertions,
    )


def packaged_player_proof(
    env: dict[str, str],
    manifests: list[sample_manifest.SampleManifest],
    selection: LaneSelection,
) -> list[tuple[str, int]]:
    name = "packaged-player-proof"
    contracts = packaged_contracts(manifests)
    outcome = packaged_step_outcome(contracts, selection)
    if outcome != PACKAGED_RUN:
        rc = report_packaged_outcome(name, outcome)
        return [] if rc == 0 else [(name, rc)]
    grouped: dict[str, list[sample_manifest.ScenarioEntry]] = {}
    for project, entry in contracts:
        grouped.setdefault(project, []).append(entry)
    results: list[tuple[str, int]] = []
    for project, entries in grouped.items():
        manifest = next(item for item in manifests if item.project == project)
        project_dir = project_dir_of(manifest, REPO_ROOT)
        packaged = package_project(project, project_dir, env)
        for entry in entries:
            step = f"packaged-{project}:{entry.id}"
            if packaged is None:
                results.append((step, 1))
                continue
            results.append(
                (step, run_packaged_contract(project, entry, env, project_dir, packaged))
            )
    return results


def lane_build_steps() -> list[tuple[str, list[str], float, Path | None, Path]]:
    return [
        (
            "runtime-build",
            ["cargo", "build", "-p", "unitas-runtime"],
            BUILD_BUDGET_SECONDS,
            None,
            REPO_ROOT,
        ),
        (
            "bridge-build",
            ["dotnet", "build", "bridge/Unitas.sln", "--configuration", "Release"],
            BUILD_BUDGET_SECONDS,
            None,
            REPO_ROOT,
        ),
        (
            "player-build",
            ["cargo", "build", "--release", "-p", "unitas-build", "--bin", "unitas-player"],
            BUILD_BUDGET_SECONDS,
            None,
            REPO_ROOT,
        ),
    ]


def stage_scenario_bundles(
    records: Sequence[ScenarioRecord],
    env: dict[str, str],
) -> dict[str, Path] | None:
    project_bundles: dict[str, Path] = {}
    for record in records:
        if record.project in project_bundles:
            continue
        staged = stage_project_bundle(record.sample_root, native_stage_dir(record.project), env)
        if staged is None:
            emit(f"verify-samples failed while staging {record.project}")
            return None
        project_bundles[record.project] = staged
    return project_bundles


def stage_runtime_library(env: dict[str, str]) -> bool:
    try:
        native_staging.stage_native_library(RUNTIME_LIBRARY_SOURCE, RUNTIME_LIBRARY)
    except native_staging.StagingError as error:
        emit(str(error))
        return False
    env["UNITAS_RUNTIME_LIBRARY"] = str(RUNTIME_LIBRARY)
    return True


def prepare_native_runtime(env: dict[str, str]) -> bool:
    for step in lane_build_steps():
        rc = run_step(step, env)
        if rc != 0:
            emit(f"verify-samples failed at step {step[0]} (exit {rc})")
            return False
    return stage_runtime_library(env)


def run_lane(selection: LaneSelection) -> int:
    emit(metadata_text())
    env = dict(os.environ)
    env.pop("UNITAS_RUNTIME_LIBRARY", None)
    env.pop("UNITAS_PERSISTENT_DATA_PATH", None)

    manifests = load_lane_manifests()
    if manifests is None:
        return 1
    try:
        manifests = select_manifests(manifests, selection)
    except SelectionError as error:
        emit(f"verify-samples refused the selection: {error}")
        return 2
    for line in coverage_lines(manifests):
        emit(line)

    if not prepare_native_runtime(env):
        return 1

    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    persist_dir = Path(tempfile.mkdtemp(prefix="prefs-", dir=REPORT_DIR))
    records = scripted_records(manifests, REPO_ROOT)
    environments = scenario_environments(records, env, persist_dir)
    project_bundles = stage_scenario_bundles(records, env)
    if project_bundles is None:
        return 1

    results: list[tuple[str, int]] = []
    for record in records:
        rc = run_scenario(
            record,
            environments[record_key(record)],
            bundle_dir=project_bundles[record.project],
        )
        results.append((record_key(record), rc))
    results.extend(run_editor_steps(editor_lane_steps(manifests, REPO_ROOT), env))
    results.extend(native_scripted_launches(manifests, REPO_ROOT, env))
    results.extend(packaged_player_proof(env, manifests, selection))

    emit("scenario summary:")
    for line in summary_lines(results):
        emit(f"  {line}")
    failed = [name for name, rc in results if rc != 0]
    if failed:
        emit(f"verify-samples failed: {len(failed)} step(s) failed: {', '.join(failed)}")
        return 1
    emit("verify-samples passed")
    return 0


def main(argv: Sequence[str]) -> int:
    args = list(argv)
    if "--help" in args:
        emit(help_text())
        return 0
    if "--metadata" in args:
        emit(metadata_text())
        return 0
    try:
        selection = parse_selection(args)
    except SelectionError as error:
        emit(help_text())
        emit(f"verify-samples refused the selection: {error}")
        return 2
    return run_lane(selection)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
