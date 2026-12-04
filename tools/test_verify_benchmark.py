from __future__ import annotations

import contextlib
import io
import json
import threading
from pathlib import Path
from typing import TYPE_CHECKING
from unittest import mock

from tools import native_staging, verify_benchmark, verify_samples

if TYPE_CHECKING:
    from collections.abc import Callable

_BAD_CLI_EXIT_CODE = 2
_MACHO_64 = b"\xcf\xfa\xed\xfe" + b"\x00" * 32
_NOT_MACHO = b"\x00\x01\x02\x03" + b"\x00" * 32
_DATA_FILES = (
    verify_benchmark.REQUEST_NAME,
    verify_benchmark.PLAN_NAME,
    verify_benchmark.ACCEPTANCE_NAME,
    verify_benchmark.EXPECTED_FILES_NAME,
)


def _sample(name: str = "marble-rush") -> verify_benchmark.BenchmarkSample:
    return verify_benchmark.BenchmarkSample(
        name=name,
        data_relative=Path(f"samples/{name}/Benchmarks/agent-authoring/bonus-pickup"),
    )


def _case_sample(case: str = "code-loop") -> verify_benchmark.BenchmarkSample:
    return verify_benchmark.BenchmarkSample(
        name="marble-rush",
        data_relative=Path(f"samples/marble-rush/Benchmarks/agent-authoring/{case}"),
        case=case,
    )


def _payload_root(tmp_path: Path) -> Path:
    root = tmp_path / "samples/marble-rush/Benchmarks/agent-authoring/code-loop"
    root.mkdir(parents=True, exist_ok=True)
    return root


def _write_payloads(tmp_path: Path, payloads: list[dict[str, object]]) -> Path:
    path = _payload_root(tmp_path) / verify_benchmark.PAYLOADS_NAME
    path.write_text(json.dumps({"payloads": payloads}), encoding="utf-8")
    return path


def _payload_criteria(
    criteria: list[verify_benchmark.Criterion],
) -> list[verify_benchmark.Criterion]:
    return [criterion for criterion in criteria if criterion.name == "payloads-asserted"]


def _staging_error(action: Callable[[], object]) -> str:
    try:
        action()
    except native_staging.StagingError as error:
        return str(error)
    message = "the staging did not raise a staging error"
    raise AssertionError(message)


def _manifest(project: str, entry_id: str, scenario: str) -> str:
    return json.dumps(
        {
            "project": project,
            "front_ends": ["scripted"],
            "entries": [{"id": entry_id, "scenario": scenario, "enabled": True}],
        }
    )


def test_benchmark_sample_table_resolves_both_evidenced_samples() -> None:
    samples = [sample for sample in verify_benchmark.BENCHMARK_SAMPLES if not sample.case]
    assert [sample.name for sample in samples] == ["marble-rush", "roll-a-ball-urp"]
    workspaces: set[Path] = set()
    for sample in samples:
        for name in _DATA_FILES:
            assert (sample.data_dir / name).is_file(), f"{sample.name} misses {name}"
        assert sample.workspace_root not in workspaces
        workspaces.add(sample.workspace_root)
        assert sample.workspace_data_dir == sample.workspace_root / sample.data_relative
        assert sample.lane_report.name == f"report-{sample.name}.json"
        assert sample.benchmark_report.name == f"benchmark-report-{sample.name}.json"
        assert sample.asset_prefix == f"samples/{sample.name}/"
        assert sample.data_prefix == f"samples/{sample.name}/Benchmarks/"


def test_benchmark_sample_table_registers_the_code_loop_case() -> None:
    samples = verify_benchmark.BENCHMARK_SAMPLES
    assert [sample.identity for sample in samples] == [
        "marble-rush",
        "roll-a-ball-urp",
        "marble-rush-code-loop",
    ]
    case_sample = samples[2]
    assert case_sample.name == "marble-rush"
    assert case_sample.case == "code-loop"
    assert case_sample.data_relative == Path(
        "samples/marble-rush/Benchmarks/agent-authoring/code-loop"
    )
    assert case_sample.asset_prefix == "samples/marble-rush/"
    assert case_sample.data_prefix == "samples/marble-rush/Benchmarks/"
    assert case_sample.workspace_root.name == "marble-rush-code-loop"
    assert case_sample.lane_report.name == "report-marble-rush-code-loop.json"
    assert case_sample.benchmark_report.name == "benchmark-report-marble-rush-code-loop.json"
    assert case_sample.scenario_report_dir.name == "marble-rush-code-loop"
    assert case_sample.persist_dir.name == "marble-rush-code-loop"
    assert case_sample.workspace_root != samples[0].workspace_root


def test_missing_sample_data_dir_is_a_recorded_failure() -> None:
    ghost = _sample("ghost-sample")
    criteria: list[verify_benchmark.Criterion] = []
    with mock.patch.object(verify_benchmark, "BENCHMARK_SAMPLES", (ghost,)):
        ok = verify_benchmark.check_inputs(criteria)
    assert ok is False
    assert [criterion.name for criterion in criteria] == ["inputs-present"]
    assert criteria[0].ok is False
    assert "ghost-sample" in criteria[0].detail


def test_workspace_scenario_records_resolve_under_the_workspace_root(tmp_path: Path) -> None:
    workspace = tmp_path / "workspace"
    sample_root = workspace / "samples" / "marble-rush"
    (sample_root / "Scenarios").mkdir(parents=True)
    (sample_root / "Scenarios" / "collect_all.json").write_text("{}\n", encoding="utf-8")
    (sample_root / "Scenarios" / "sample-proof.json").write_text(
        _manifest("marble-rush", "collect_all", "Scenarios/collect_all.json"),
        encoding="utf-8",
    )
    records = verify_benchmark.workspace_scripted_records(workspace)
    assert [record.entry_id for record in records] == ["collect_all"]
    assert all(
        record.sample_root.resolve().is_relative_to(workspace.resolve()) for record in records
    )
    assert all(
        record.scenario_path.resolve().is_relative_to(workspace.resolve()) for record in records
    )
    contained, detail = verify_benchmark.records_within_workspace(records, workspace)
    assert contained is True
    assert "resolve under" in detail


def test_records_outside_the_workspace_root_fail_the_containment_check(tmp_path: Path) -> None:
    workspace = tmp_path / "workspace"
    workspace.mkdir()
    outside = tmp_path / "elsewhere"
    outside.mkdir()
    record = verify_samples.ScenarioRecord(
        project="marble-rush",
        entry_id="collect_all",
        sample_root=outside,
        scenario_path=outside / "Scenarios" / "collect_all.json",
        arguments=(),
        persistence=None,
    )
    contained, detail = verify_benchmark.records_within_workspace([record], workspace)
    assert contained is False
    assert "outside the workspace" in detail


def test_merged_criteria_keep_one_entry_per_criterion_name() -> None:
    first = [
        verify_benchmark.Criterion("build", "passed", "first"),
        verify_benchmark.Criterion("steps-succeeded", "failed", "first"),
    ]
    second = [
        verify_benchmark.Criterion("build", "passed", "second"),
        verify_benchmark.Criterion("steps-succeeded", "passed", "second"),
    ]
    merged = verify_benchmark.merge_criteria([first, second])
    assert [criterion.name for criterion in merged] == ["build", "steps-succeeded"]
    assert merged[0].ok is True
    assert merged[1].ok is False
    assert "first" in merged[0].detail
    assert "second" in merged[1].detail


def test_benchmark_sample_reruns_only_its_own_scenarios(tmp_path: Path) -> None:
    workspace = tmp_path / "workspaces" / "marble-rush"
    for name, entry in (
        ("marble-rush", "collect_all"),
        ("roll-a-ball-urp", "urp_s1_open_and_inspect"),
    ):
        sample_root = workspace / "samples" / name
        (sample_root / "Scenarios").mkdir(parents=True)
        (sample_root / "Scenarios" / f"{entry}.json").write_text("{}\n", encoding="utf-8")
        (sample_root / "Scenarios" / "sample-proof.json").write_text(
            _manifest(name, entry, f"Scenarios/{entry}.json"),
            encoding="utf-8",
        )
    ran: list[str] = []

    def fake_run_scenario(
        record: verify_samples.ScenarioRecord,
        scenario_env: dict[str, str],
        report_dir: Path,
    ) -> int:
        del scenario_env, report_dir
        ran.append(record.entry_id)
        return 0

    with (
        mock.patch.object(verify_benchmark, "PERSIST_DIR", tmp_path / "persist"),
        mock.patch.object(verify_benchmark, "SCENARIO_REPORT_DIR", tmp_path / "reports"),
        mock.patch.object(verify_benchmark, "WORKSPACE_ROOT", tmp_path / "workspaces"),
        mock.patch.object(verify_samples, "run_scenario", fake_run_scenario),
    ):
        ok, detail = verify_benchmark.rerun_sample_scenarios(_sample(), {"BASE": "1"})
    assert ok is True
    assert ran == ["collect_all"]
    assert "all 1 sample scenarios passed" in detail


def test_scenario_phase_is_bounded_by_the_scenario_budget(tmp_path: Path) -> None:
    sample = _sample()
    sample_root = tmp_path / "workspaces" / sample.name / "samples" / sample.name
    (sample_root / "Scenarios").mkdir(parents=True)
    record = verify_samples.ScenarioRecord(
        project="marble-rush",
        entry_id="collect_all",
        sample_root=sample_root,
        scenario_path=sample_root / "Scenarios/collect_all.json",
        arguments=(),
        persistence=None,
    )
    release = threading.Event()

    def fake_run_scenario(
        scenario_record: verify_samples.ScenarioRecord,
        scenario_env: dict[str, str],
        report_dir: Path,
    ) -> int:
        del scenario_record, scenario_env, report_dir
        release.wait(timeout=10.0)
        return 0

    with (
        mock.patch.object(verify_benchmark, "PERSIST_DIR", tmp_path / "persist"),
        mock.patch.object(verify_benchmark, "SCENARIO_REPORT_DIR", tmp_path / "reports"),
        mock.patch.object(verify_benchmark, "WORKSPACE_ROOT", tmp_path / "workspaces"),
        mock.patch.object(verify_benchmark, "SCENARIO_BUDGET_SECONDS", 0.05),
        mock.patch.object(verify_benchmark, "workspace_scripted_records", return_value=(record,)),
        mock.patch.object(verify_samples, "run_scenario", fake_run_scenario),
    ):
        try:
            ok, detail = verify_benchmark.rerun_sample_scenarios(sample, {"BASE": "1"})
        finally:
            release.set()
    assert ok is False
    assert "budget" in detail
    assert "collect_all" in detail


def test_lane_report_ok_is_the_and_of_the_sample_reports(tmp_path: Path) -> None:
    passed = verify_benchmark.Criterion(
        "sample-scenarios",
        "passed",
        "marble-rush: all 1 sample scenarios passed in the workspace",
    )
    failed = verify_benchmark.Criterion(
        "sample-scenarios",
        "failed",
        "roll-a-ball-urp: the workspace scenarios failed: roll-a-ball-urp:collect_all (exit 1)",
    )
    verify_benchmark.write_report(tmp_path / "report-marble-rush.json", [passed], 0.1)
    verify_benchmark.write_report(tmp_path / "report-roll-a-ball-urp.json", [failed], 0.1)
    merged = verify_benchmark.merge_criteria([[passed], [failed]])
    verify_benchmark.write_report(tmp_path / "report.json", merged, 0.2)
    lane = json.loads((tmp_path / "report.json").read_text(encoding="utf-8"))
    assert lane["ok"] is False
    assert lane["criteria"][0]["name"] == "sample-scenarios"
    assert "marble-rush" in lane["criteria"][0]["detail"]
    assert "roll-a-ball-urp" in lane["criteria"][0]["detail"]
    for name in ("marble-rush", "roll-a-ball-urp"):
        sample_report = json.loads((tmp_path / f"report-{name}.json").read_text(encoding="utf-8"))
        assert sample_report["ok"] is (name == "marble-rush")


def _lane_report_fixture() -> dict[str, object]:
    return {
        "steps": [
            {
                "tool": "scenario.run",
                "ok": True,
                "result": {"content": {"status": "passed"}},
            },
            {
                "tool": "changes.show",
                "ok": True,
                "result": {
                    "content": {
                        "operations": [
                            {"path": "samples/marble-rush/Assets/Scripts/BonusPickup.cs"}
                        ]
                    }
                },
            },
            {"tool": "changes.reject", "ok": True},
            {
                "tool": "scripts.compile",
                "ok": True,
                "result": {
                    "content": {
                        "diagnostics": [{"code": "CS0103"}],
                        "files": ["CodeLoopProbe.cs"],
                    }
                },
            },
            {
                "tool": "scripts.query_symbols",
                "ok": True,
                "result": {"content": {"symbols": ["CodeLoopProbe"]}},
            },
        ],
        "tools": [
            "scenario.run",
            "changes.show",
            "changes.reject",
            "scripts.compile",
            "scripts.query_symbols",
        ],
    }


def test_lane_writes_per_sample_reports_and_one_merged_lane_report(tmp_path: Path) -> None:
    report: dict[str, object] = _lane_report_fixture()
    expected = {"samples/marble-rush/Assets/Scripts/BonusPickup.cs"}
    for name in (
        "Unitas.Benchmark.dll",
        "Unitas.Editor.dll",
        "unitas-player",
    ):
        (tmp_path / name).write_text("stub", encoding="utf-8")
    (tmp_path / "libunitas_runtime.dylib").write_bytes(_MACHO_64)
    (tmp_path / "libunitas_editor_abi.dylib").write_bytes(_MACHO_64)
    for sample in verify_benchmark.BENCHMARK_SAMPLES:
        directory = tmp_path / sample.data_relative
        directory.mkdir(parents=True, exist_ok=True)
        for name in _DATA_FILES:
            (directory / name).write_text("stub", encoding="utf-8")
    _write_payloads(
        tmp_path,
        [
            {"tool": "scripts.compile", "contains": ["CS0103", "CodeLoopProbe.cs"]},
            {"tool": "scripts.query_symbols", "contains": ["CodeLoopProbe"]},
        ],
    )
    rerun = mock.Mock(return_value=(True, "all 4 passed"))

    def fake_run_command(
        command: list[str],
        cwd: Path,
        env: dict[str, str],
        budget: float,
    ) -> tuple[int, str]:
        del command, cwd, env, budget
        return 0, "stubbed build"

    def fake_prepare_workspace(
        criteria: list[verify_benchmark.Criterion],
        sample: verify_benchmark.BenchmarkSample,
    ) -> bool:
        verify_benchmark.sample_record(
            criteria, sample, "workspace-copied", ok=True, detail="stubbed copy"
        )
        return True

    def fake_run_benchmark(
        criteria: list[verify_benchmark.Criterion],
        sample: verify_benchmark.BenchmarkSample,
        env: dict[str, str],
    ) -> dict[str, object]:
        del env
        verify_benchmark.sample_record(
            criteria, sample, "benchmark-exit", ok=True, detail="stubbed exit 0"
        )
        verify_benchmark.sample_record(
            criteria, sample, "credential-not-leaked", ok=True, detail="stubbed"
        )
        verify_benchmark.sample_record(
            criteria, sample, "benchmark-report", ok=True, detail="stubbed report"
        )
        return report

    with (
        mock.patch.object(verify_benchmark, "REPO_ROOT", tmp_path),
        mock.patch.object(verify_benchmark, "REPORT_DIR", tmp_path),
        mock.patch.object(verify_benchmark, "LANE_REPORT", tmp_path / "report.json"),
        mock.patch.object(verify_benchmark, "WORKSPACE_ROOT", tmp_path / "workspaces"),
        mock.patch.object(verify_benchmark, "BENCHMARK_PROJECT_DIR", tmp_path),
        mock.patch.object(verify_benchmark, "BENCHMARK_DLL", tmp_path / "Unitas.Benchmark.dll"),
        mock.patch.object(verify_benchmark, "EDITOR_DLL", tmp_path / "Unitas.Editor.dll"),
        mock.patch.object(
            verify_benchmark, "RUNTIME_LIBRARY", tmp_path / "libunitas_runtime.dylib"
        ),
        mock.patch.object(
            verify_benchmark, "EDITOR_ABI_LIBRARY", tmp_path / "libunitas_editor_abi.dylib"
        ),
        mock.patch.object(verify_benchmark, "NATIVE_DIR", tmp_path / "native"),
        mock.patch.object(
            verify_benchmark,
            "RUNTIME_LIBRARY_SNAPSHOT",
            tmp_path / "native" / "libunitas_runtime.dylib",
        ),
        mock.patch.object(
            verify_benchmark,
            "EDITOR_ABI_LIBRARY_SNAPSHOT",
            tmp_path / "native" / "libunitas_editor_abi.dylib",
        ),
        mock.patch.object(verify_benchmark, "PLAYER_BINARY", tmp_path / "unitas-player"),
        mock.patch.object(verify_benchmark, "run_command", fake_run_command),
        mock.patch.object(verify_benchmark, "prepare_workspace", fake_prepare_workspace),
        mock.patch.object(verify_benchmark, "content_snapshot", return_value={}),
        mock.patch.object(verify_benchmark, "run_benchmark", fake_run_benchmark),
        mock.patch.object(verify_benchmark, "rerun_sample_scenarios", rerun),
        mock.patch.object(verify_benchmark, "read_expected_paths", return_value=expected),
    ):
        exit_code = verify_benchmark.run_lane()
    assert exit_code == 0
    lane_report = json.loads((tmp_path / "report.json").read_text(encoding="utf-8"))
    names = [criterion["name"] for criterion in lane_report["criteria"]]
    assert len(names) == len(set(names))
    assert set(names) == {
        "inputs-present",
        "build",
        "benchmark-assembly",
        "workspace-copied",
        "benchmark-exit",
        "credential-not-leaked",
        "benchmark-report",
        "steps-succeeded",
        "tools-advertised",
        "acceptance-scenario",
        "expected-files",
        "change-set-rejected",
        "sample-scenarios",
        "workspace-unchanged",
        "repository-samples-untouched",
        "payloads-asserted",
    }
    assert [call.args[0].identity for call in rerun.call_args_list] == [
        "marble-rush",
        "roll-a-ball-urp",
    ]
    project_names = [
        "workspace-copied",
        "benchmark-exit",
        "credential-not-leaked",
        "benchmark-report",
        "steps-succeeded",
        "tools-advertised",
        "acceptance-scenario",
        "expected-files",
        "change-set-rejected",
        "sample-scenarios",
        "workspace-unchanged",
        "repository-samples-untouched",
    ]
    case_names = [
        "workspace-copied",
        "benchmark-exit",
        "credential-not-leaked",
        "benchmark-report",
        "steps-succeeded",
        "tools-advertised",
        "acceptance-scenario",
        "expected-files",
        "change-set-rejected",
        "payloads-asserted",
        "workspace-unchanged",
        "repository-samples-untouched",
    ]
    expected_sample_names = {
        "marble-rush": project_names,
        "roll-a-ball-urp": project_names,
        "marble-rush-code-loop": case_names,
    }
    for sample in verify_benchmark.BENCHMARK_SAMPLES:
        sample_report = json.loads(
            (tmp_path / f"report-{sample.identity}.json").read_text(encoding="utf-8")
        )
        sample_names = [criterion["name"] for criterion in sample_report["criteria"]]
        assert sample_names == expected_sample_names[sample.identity]
        assert sample_report["ok"] is True


def test_verify_benchmark_entry_point_passes_and_fails(tmp_path: Path) -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_benchmark.main(["--metadata"]) == 0
    metadata = stdout.getvalue()
    assert "lane: make verify-benchmark" in metadata
    assert "marble-rush" in metadata
    assert "roll-a-ball-urp" in metadata
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_benchmark.main(["--bad"]) == _BAD_CLI_EXIT_CODE
    assert "usage: python3 -m tools.verify_benchmark" in stdout.getvalue()
    stdout = io.StringIO()
    with (
        mock.patch.object(verify_benchmark, "REPORT_DIR", tmp_path),
        mock.patch.object(verify_benchmark, "LANE_REPORT", tmp_path / "report.json"),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY", tmp_path / "missing.dylib"),
        contextlib.redirect_stdout(stdout),
    ):
        assert verify_benchmark.main([]) == 1
    assert "verify-benchmark failed: inputs-present" in stdout.getvalue()


def test_verify_benchmark_run_benchmark_deletes_a_stale_report(tmp_path: Path) -> None:
    sample = _sample()
    criteria: list[verify_benchmark.Criterion] = []

    def fake_run_command(
        command: list[str],
        cwd: Path,
        env: dict[str, str],
        budget: float,
    ) -> tuple[int, str]:
        del command, cwd, env, budget
        assert not stale.exists()
        return 1, "benchmark failed before writing a report"

    with (
        mock.patch.object(verify_benchmark, "REPORT_DIR", tmp_path),
        mock.patch.object(verify_benchmark, "BENCHMARK_DLL", tmp_path / "Unitas.Benchmark.dll"),
        mock.patch.object(verify_benchmark, "EDITOR_DLL", tmp_path / "Unitas.Editor.dll"),
        mock.patch.object(verify_benchmark, "WORKSPACE_ROOT", tmp_path / "workspaces"),
        mock.patch.object(verify_benchmark, "run_command", fake_run_command),
        mock.patch.object(verify_benchmark, "emit", return_value=None),
    ):
        stale = sample.benchmark_report
        stale.write_text('{"stale": true}', encoding="utf-8")
        report = verify_benchmark.run_benchmark(criteria, sample, {})
    assert report is None
    assert not stale.exists()
    assert any(item.name == "benchmark-report" and item.ok is False for item in criteria)


def test_verify_benchmark_rerun_sample_scenarios_cleans_and_isolates_persist(
    tmp_path: Path,
) -> None:
    sample = _sample()
    persist_dir = tmp_path / "persist" / sample.name
    persist_dir.mkdir(parents=True)
    stale_marker = persist_dir / "stale.bin"
    stale_marker.write_text("stale", encoding="utf-8")
    workspace_root = tmp_path / "workspaces" / sample.name
    sample_root = workspace_root / "samples" / sample.name
    (sample_root / "Scenarios").mkdir(parents=True)
    records = (
        verify_samples.ScenarioRecord(
            project="marble-rush",
            entry_id="collect_all",
            sample_root=sample_root,
            scenario_path=sample_root / "Scenarios/collect_all.json",
            arguments=(),
            persistence=None,
        ),
        verify_samples.ScenarioRecord(
            project="marble-rush",
            entry_id="persist_write",
            sample_root=sample_root,
            scenario_path=sample_root / "Scenarios/persist_write.json",
            arguments=(),
            persistence="shared",
        ),
        verify_samples.ScenarioRecord(
            project="marble-rush",
            entry_id="persist_read",
            sample_root=sample_root,
            scenario_path=sample_root / "Scenarios/persist_read.json",
            arguments=(),
            persistence="shared",
        ),
        verify_samples.ScenarioRecord(
            project="marble-rush",
            entry_id="ghost_replay",
            sample_root=sample_root,
            scenario_path=sample_root / "Scenarios/ghost_replay.scenario.json",
            arguments=("--repeat", "2"),
            persistence="isolated",
        ),
    )
    recorded_paths: dict[str, str | None] = {}
    stale_on_first_run = False

    def fake_run_scenario(
        record: verify_samples.ScenarioRecord,
        scenario_env: dict[str, str],
        report_dir: Path,
    ) -> int:
        nonlocal stale_on_first_run
        if not recorded_paths:
            stale_on_first_run = stale_marker.exists()
        recorded_paths[record.entry_id] = scenario_env.get("UNITAS_PERSISTENT_DATA_PATH")
        assert report_dir == tmp_path / "reports" / sample.name
        return 0

    with (
        mock.patch.object(verify_benchmark, "PERSIST_DIR", tmp_path / "persist"),
        mock.patch.object(verify_benchmark, "SCENARIO_REPORT_DIR", tmp_path / "reports"),
        mock.patch.object(verify_benchmark, "WORKSPACE_ROOT", tmp_path / "workspaces"),
        mock.patch.object(verify_benchmark, "workspace_scripted_records", return_value=records),
        mock.patch.object(verify_samples, "run_scenario", fake_run_scenario),
    ):
        ok, detail = verify_benchmark.rerun_sample_scenarios(sample, {"BASE": "1"})
    assert ok is True
    assert "all 4 sample scenarios passed" in detail
    assert stale_on_first_run is False
    assert recorded_paths["collect_all"] is None
    assert recorded_paths["persist_write"] == str(persist_dir)
    assert recorded_paths["persist_read"] == str(persist_dir)
    ghost_path = recorded_paths["ghost_replay"]
    assert ghost_path is not None
    assert ghost_path != str(persist_dir)
    assert ghost_path.startswith(str(tmp_path))


def test_lane_runs_against_private_copies_of_the_native_libraries(tmp_path: Path) -> None:
    runtime = tmp_path / "libunitas_runtime.dylib"
    runtime.write_bytes(_MACHO_64)
    abi = tmp_path / "libunitas_editor_abi.dylib"
    abi.write_bytes(_MACHO_64)
    native = tmp_path / "native"
    env: dict[str, str] = {}
    with (
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY", runtime),
        mock.patch.object(verify_benchmark, "EDITOR_ABI_LIBRARY", abi),
        mock.patch.object(verify_benchmark, "NATIVE_DIR", native),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY_SNAPSHOT", native / runtime.name),
        mock.patch.object(verify_benchmark, "EDITOR_ABI_LIBRARY_SNAPSHOT", native / abi.name),
    ):
        verify_benchmark.point_lane_at_private_native_copies(env)
    assert env["UNITAS_RUNTIME_LIBRARY"] == str(native / "libunitas_runtime.dylib")
    assert env["UNITAS_EDITOR_ABI_LIBRARY"] == str(native / "libunitas_editor_abi.dylib")
    assert (native / "libunitas_runtime.dylib").read_bytes() == _MACHO_64
    assert (native / "libunitas_editor_abi.dylib").read_bytes() == _MACHO_64


def test_a_corrupt_native_source_is_retried_until_the_snapshot_is_clean(tmp_path: Path) -> None:
    runtime = tmp_path / "libunitas_runtime.dylib"
    runtime.write_bytes(_NOT_MACHO)
    abi = tmp_path / "libunitas_editor_abi.dylib"
    abi.write_bytes(_MACHO_64)
    native = tmp_path / "native"
    env: dict[str, str] = {}

    def repair(_seconds: float) -> None:
        runtime.write_bytes(_MACHO_64)

    with (
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY", runtime),
        mock.patch.object(verify_benchmark, "EDITOR_ABI_LIBRARY", abi),
        mock.patch.object(verify_benchmark, "NATIVE_DIR", native),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY_SNAPSHOT", native / runtime.name),
        mock.patch.object(
            verify_benchmark,
            "EDITOR_ABI_LIBRARY_SNAPSHOT",
            native / "libunitas_editor_abi.dylib",
        ),
        mock.patch("time.sleep", side_effect=repair) as slept,
    ):
        verify_benchmark.point_lane_at_private_native_copies(env)
    assert env["UNITAS_RUNTIME_LIBRARY"] == str(native / "libunitas_runtime.dylib")
    assert (native / "libunitas_runtime.dylib").read_bytes() == _MACHO_64
    assert slept.call_count == 1


def test_a_native_source_that_cannot_be_staged_is_a_staging_error(tmp_path: Path) -> None:
    runtime = tmp_path / "libunitas_runtime.dylib"
    runtime.write_bytes(_NOT_MACHO)
    native = tmp_path / "native"
    env: dict[str, str] = {}
    with (
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY", runtime),
        mock.patch.object(verify_benchmark, "EDITOR_ABI_LIBRARY", tmp_path / "absent.dylib"),
        mock.patch.object(verify_benchmark, "NATIVE_DIR", native),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY_SNAPSHOT", native / runtime.name),
        mock.patch.object(
            verify_benchmark,
            "EDITOR_ABI_LIBRARY_SNAPSHOT",
            native / "libunitas_editor_abi.dylib",
        ),
        mock.patch("time.sleep"),
    ):
        message = _staging_error(lambda: verify_benchmark.point_lane_at_private_native_copies(env))
    assert "staging-error" in message
    assert "UNITAS_RUNTIME_LIBRARY" not in env
    assert not (native / "libunitas_runtime.dylib").exists()


def test_the_lane_records_a_red_criterion_when_the_native_snapshot_fails(tmp_path: Path) -> None:
    runtime = tmp_path / "libunitas_runtime.dylib"
    runtime.write_bytes(_NOT_MACHO)
    player = tmp_path / "unitas-player"
    player.write_bytes(_MACHO_64)
    native = tmp_path / "native"
    criteria: list[verify_benchmark.Criterion] = []
    with (
        mock.patch.object(verify_benchmark, "run_command", return_value=(0, "")),
        mock.patch.object(verify_benchmark, "PLAYER_BINARY", player),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY", runtime),
        mock.patch.object(verify_benchmark, "EDITOR_ABI_LIBRARY", tmp_path / "absent.dylib"),
        mock.patch.object(verify_benchmark, "NATIVE_DIR", native),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY_SNAPSHOT", native / runtime.name),
        mock.patch.object(
            verify_benchmark,
            "EDITOR_ABI_LIBRARY_SNAPSHOT",
            native / "libunitas_editor_abi.dylib",
        ),
        mock.patch("time.sleep"),
    ):
        ok = verify_benchmark.build_lane(criteria, {})
    assert ok is False
    assert [criterion.name for criterion in criteria] == ["native-staging"]
    assert criteria[0].ok is False
    assert "staging-error" in criteria[0].detail


def test_a_missing_editor_abi_library_is_reported_as_a_missing_input(tmp_path: Path) -> None:
    runtime = tmp_path / "libunitas_runtime.dylib"
    runtime.write_bytes(_MACHO_64)
    editor_dll = tmp_path / "Unitas.Editor.dll"
    editor_dll.write_text("stub", encoding="utf-8")
    criteria: list[verify_benchmark.Criterion] = []
    with (
        mock.patch.object(verify_benchmark, "BENCHMARK_PROJECT_DIR", tmp_path),
        mock.patch.object(verify_benchmark, "EDITOR_DLL", editor_dll),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY", runtime),
        mock.patch.object(verify_benchmark, "EDITOR_ABI_LIBRARY", tmp_path / "absent.dylib"),
        mock.patch.object(verify_benchmark, "BENCHMARK_SAMPLES", ()),
    ):
        missing = verify_benchmark.missing_inputs()
        ok = verify_benchmark.check_inputs(criteria)
    assert missing == ["target/debug/libunitas_editor_abi.dylib"]
    assert ok is False
    assert [criterion.name for criterion in criteria] == ["inputs-present"]
    assert criteria[0].ok is False
    assert "target/debug/libunitas_editor_abi.dylib" in criteria[0].detail


def test_a_missing_editor_abi_library_records_a_red_criterion_and_stages_no_copy(
    tmp_path: Path,
) -> None:
    runtime = tmp_path / "libunitas_runtime.dylib"
    runtime.write_bytes(_MACHO_64)
    player = tmp_path / "unitas-player"
    player.write_bytes(_MACHO_64)
    missing = tmp_path / "missing" / "libunitas_editor_abi.dylib"
    native = tmp_path / "native"
    criteria: list[verify_benchmark.Criterion] = []
    env: dict[str, str] = {}
    with (
        mock.patch.object(verify_benchmark, "run_command", return_value=(0, "")),
        mock.patch.object(verify_benchmark, "PLAYER_BINARY", player),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY", runtime),
        mock.patch.object(verify_benchmark, "EDITOR_ABI_LIBRARY", missing),
        mock.patch.object(verify_benchmark, "NATIVE_DIR", native),
        mock.patch.object(verify_benchmark, "RUNTIME_LIBRARY_SNAPSHOT", native / runtime.name),
        mock.patch.object(
            verify_benchmark,
            "EDITOR_ABI_LIBRARY_SNAPSHOT",
            native / "libunitas_editor_abi.dylib",
        ),
        mock.patch("time.sleep"),
    ):
        ok = verify_benchmark.build_lane(criteria, env)
    assert ok is False
    assert [criterion.name for criterion in criteria] == ["native-staging"]
    assert criteria[0].ok is False
    assert str(missing) in criteria[0].detail
    assert "UNITAS_EDITOR_ABI_LIBRARY" not in env
    assert not (native / "libunitas_editor_abi.dylib").exists()


def test_payload_criterion_passes_when_every_fragment_is_in_the_report(tmp_path: Path) -> None:
    _write_payloads(
        tmp_path,
        [
            {"tool": "scripts.compile", "contains": ["CS0103", "CodeLoopProbe.cs"]},
            {"tool": "scripts.query_symbols", "contains": ["CodeLoopProbe"]},
        ],
    )
    report: dict[str, object] = {
        "steps": [
            {
                "tool": "scripts.compile",
                "ok": True,
                "result": {
                    "content": {
                        "diagnostics": [{"code": "CS0103"}],
                        "files": ["CodeLoopProbe.cs"],
                    }
                },
            },
            {
                "tool": "scripts.query_symbols",
                "ok": True,
                "result": {"content": {"symbols": ["CodeLoopProbe"]}},
            },
        ]
    }
    criteria: list[verify_benchmark.Criterion] = []
    with mock.patch.object(verify_benchmark, "REPO_ROOT", tmp_path):
        verify_benchmark.check_report_criteria(criteria, _case_sample(), report)
    payloads = _payload_criteria(criteria)
    assert len(payloads) == 1
    assert payloads[0].ok is True
    assert payloads[0].detail.startswith("marble-rush: ")


def test_payload_criterion_fails_when_the_report_has_no_step_for_the_tool(tmp_path: Path) -> None:
    _write_payloads(
        tmp_path,
        [{"tool": "scripts.query_symbols", "contains": ["CodeLoopProbe"]}],
    )
    report: dict[str, object] = {
        "steps": [{"tool": "scripts.compile", "ok": True, "result": {"content": {}}}]
    }
    criteria: list[verify_benchmark.Criterion] = []
    with mock.patch.object(verify_benchmark, "REPO_ROOT", tmp_path):
        verify_benchmark.check_report_criteria(criteria, _case_sample(), report)
    payloads = _payload_criteria(criteria)
    assert len(payloads) == 1
    assert payloads[0].ok is False
    assert "scripts.query_symbols" in payloads[0].detail


def test_payload_criterion_fails_when_a_fragment_is_missing_from_the_step_result(
    tmp_path: Path,
) -> None:
    _write_payloads(
        tmp_path,
        [{"tool": "scripts.compile", "contains": ["CS0103", "CodeLoopProbe.cs"]}],
    )
    report: dict[str, object] = {
        "steps": [
            {
                "tool": "scripts.compile",
                "ok": True,
                "result": {"content": {"diagnostics": [], "files": ["CodeLoopProbe.cs"]}},
            }
        ]
    }
    criteria: list[verify_benchmark.Criterion] = []
    with mock.patch.object(verify_benchmark, "REPO_ROOT", tmp_path):
        verify_benchmark.check_report_criteria(criteria, _case_sample(), report)
    payloads = _payload_criteria(criteria)
    assert len(payloads) == 1
    assert payloads[0].ok is False
    assert "CS0103" in payloads[0].detail


def test_payload_criterion_fails_when_the_benchmark_wrote_no_report(tmp_path: Path) -> None:
    _write_payloads(
        tmp_path,
        [{"tool": "scripts.compile", "contains": ["CS0103"]}],
    )
    criteria: list[verify_benchmark.Criterion] = []
    with mock.patch.object(verify_benchmark, "REPO_ROOT", tmp_path):
        verify_benchmark.check_report_criteria(criteria, _case_sample(), None)
    payloads = _payload_criteria(criteria)
    assert len(payloads) == 1
    assert payloads[0].ok is False
    assert "the benchmark wrote no report, so the payloads could not be checked" in (
        payloads[0].detail
    )


def test_a_sample_without_the_payload_file_records_no_payload_criterion(tmp_path: Path) -> None:
    report: dict[str, object] = {
        "steps": [{"tool": "scenario.run", "ok": True, "result": {"content": {"status": "passed"}}}]
    }
    criteria: list[verify_benchmark.Criterion] = []
    with mock.patch.object(verify_benchmark, "REPO_ROOT", tmp_path):
        verify_benchmark.check_report_criteria(criteria, _sample(), report)
    assert _payload_criteria(criteria) == []


def test_a_case_sample_records_no_sample_scenarios_criterion(tmp_path: Path) -> None:
    rerun = mock.Mock(return_value=(True, "all 1 sample scenarios passed"))
    with (
        mock.patch.object(verify_benchmark, "REPORT_DIR", tmp_path),
        mock.patch.object(verify_benchmark, "WORKSPACE_ROOT", tmp_path / "workspaces"),
        mock.patch.object(verify_benchmark, "prepare_workspace", return_value=True),
        mock.patch.object(verify_benchmark, "content_snapshot", return_value={}),
        mock.patch.object(
            verify_benchmark, "run_benchmark", return_value={"steps": [], "tools": []}
        ),
        mock.patch.object(verify_benchmark, "rerun_sample_scenarios", rerun),
    ):
        recorded = verify_benchmark.run_sample(_case_sample(), {}, {})
    assert rerun.call_count == 0
    assert "sample-scenarios" not in [criterion.name for criterion in recorded]
    assert (tmp_path / "report-marble-rush-code-loop.json").is_file()


def test_the_project_sample_still_reruns_the_scripted_scenarios(tmp_path: Path) -> None:
    rerun = mock.Mock(return_value=(True, "all 1 sample scenarios passed"))
    with (
        mock.patch.object(verify_benchmark, "REPORT_DIR", tmp_path),
        mock.patch.object(verify_benchmark, "WORKSPACE_ROOT", tmp_path / "workspaces"),
        mock.patch.object(verify_benchmark, "prepare_workspace", return_value=True),
        mock.patch.object(verify_benchmark, "content_snapshot", return_value={}),
        mock.patch.object(
            verify_benchmark, "run_benchmark", return_value={"steps": [], "tools": []}
        ),
        mock.patch.object(verify_benchmark, "rerun_sample_scenarios", rerun),
    ):
        recorded = verify_benchmark.run_sample(_sample(), {}, {})
    assert rerun.call_count == 1
    assert "sample-scenarios" in [criterion.name for criterion in recorded]
    assert (tmp_path / "report-marble-rush.json").is_file()
