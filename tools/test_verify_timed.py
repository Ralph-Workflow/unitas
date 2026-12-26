from __future__ import annotations

import contextlib
import io
import os
import signal
import subprocess
import sys
import time
from typing import TYPE_CHECKING
from unittest import mock

from tools import verify, verify_timed

if TYPE_CHECKING:
    from collections.abc import Callable
    from pathlib import Path

SIGNALLED_EXIT_CODE = 143
CPU_TIME_EPSILON = 0.01
ADJUSTED_ELAPSED_SECONDS = 100.0
CONTENDED_SHARE_FLOOR = 0.5
OWNED_STEP_PID = 4242
ADJUSTED_SHARE = 0.65
ADJUSTED_RESULT_SECONDS = 35.0


def test_run_once_reports_the_host_contention_behind_its_shard_limit() -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        code = verify_timed.run_once_attempt(
            "dotnet-test-bridge-shard1",
            30,
            [sys.executable, "-c", "pass"],
        )
    assert code == 0
    reported = stdout.getvalue()
    assert "contention share" in reported
    assert "recorded" in reported


def test_hung_dotnet_suite_is_terminated_named_and_fails_the_gate() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        exit_code = verify_timed.run_once_attempt(
            "dotnet-test-bridge-shard7",
            1,
            [sys.executable, "-c", "import time; time.sleep(600)"],
        )
    assert exit_code == verify_timed.DOTNET_SUITE_TIMEOUT_EXIT_CODE
    output = stderr.getvalue()
    assert "dotnet-test-bridge-shard7" in output
    assert "runner limit" in output
    assert "testing-policy.md rule 8" in output
    assert "gate-script-policy.md" in output


def test_passing_dotnet_suite_reports_duration_and_exits_zero() -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        exit_code = verify_timed.run_once_attempt(
            "dotnet-test-editor-RegistryTests",
            30,
            [sys.executable, "-c", "print('suite-ok')"],
        )
    assert exit_code == 0
    output = stdout.getvalue()
    assert "dotnet-test-editor-RegistryTests" in output
    assert "exit 0" in output


def test_failing_dotnet_suite_cites_the_gate_script_policy() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        exit_code = verify_timed.run_once_attempt(
            "dotnet-test-editor-ShellPlayTests",
            30,
            [sys.executable, "-c", "raise SystemExit(3)"],
        )
    failure_exit = 3
    assert exit_code == failure_exit
    assert "gate-script-policy.md" in stderr.getvalue()


def test_timed_gate_passes_a_command_that_finishes_inside_its_budget() -> None:
    exit_code = verify_timed.run_timed(["timed", "probe", "30", sys.executable, "-c", "pass"])
    assert exit_code == 0


def test_timed_gate_terminates_a_command_past_its_budget(tmp_path: Path) -> None:
    marker = tmp_path / "grandchild.txt"
    go = tmp_path / "go.txt"
    grandchild = (
        "import pathlib, time\n"
        f"while not pathlib.Path({str(go)!r}).exists():\n"
        "    time.sleep(0.01)\n"
        f"pathlib.Path({str(marker)!r}).write_text('alive')\n"
    )
    script = (
        "import subprocess, sys, time\n"
        f"subprocess.Popen([sys.executable, '-c', {grandchild!r}])\n"
        "time.sleep(30)\n"
    )
    exit_code = verify_timed.run_timed(["timed", "probe", "0.3", sys.executable, "-c", script])
    assert exit_code == 1
    go.write_text("go")
    time.sleep(1.0)
    assert not marker.exists()


def test_a_bounded_step_returns_its_exit_code_and_captured_output() -> None:
    returncode, output = verify_timed.run_bounded_step(
        "probe",
        [sys.executable, "-c", "print('bounded')"],
        30.0,
    )
    assert returncode == 0
    assert "bounded" in output


def test_a_bounded_step_kills_its_whole_process_group_at_the_budget(tmp_path: Path) -> None:
    marker = tmp_path / "grandchild.txt"
    go = tmp_path / "go.txt"
    grandchild = (
        "import pathlib, time\n"
        f"while not pathlib.Path({str(go)!r}).exists():\n"
        "    time.sleep(0.01)\n"
        f"pathlib.Path({str(marker)!r}).write_text('alive')\n"
    )
    script = (
        "import subprocess, sys, time\n"
        f"subprocess.Popen([sys.executable, '-c', {grandchild!r}])\n"
        "time.sleep(30)\n"
    )
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        returncode, _ = verify_timed.run_bounded_step(
            "verify-device (probe)",
            [sys.executable, "-c", script],
            0.3,
        )
    assert returncode == verify_timed.BOUNDED_STEP_TIMEOUT_EXIT_CODE
    reported = stderr.getvalue()
    assert "verify-device (probe)" in reported
    assert "verification-policy.md" in reported
    assert "gate-script-policy.md" in reported
    go.write_text("go")
    time.sleep(1.0)
    assert not marker.exists()


def test_a_bounded_step_that_cannot_start_reports_the_failure() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        returncode, output = verify_timed.run_bounded_step(
            "probe",
            ["/nonexistent/unitas-gate-command"],
            5.0,
        )
    assert returncode == verify_timed.BOUNDED_STEP_START_ERROR_EXIT_CODE
    assert "could not run" in stderr.getvalue()
    assert output


def test_timed_gate_reaps_a_descendant_that_forks_during_the_kill_sweep(
    tmp_path: Path,
) -> None:
    marker = tmp_path / "descendant.txt"
    forked = tmp_path / "forked.txt"
    release = tmp_path / "release.txt"
    go = tmp_path / "go.txt"
    descendant = tmp_path / "descendant.py"
    descendant.write_text(
        "import pathlib\n"
        "import sys\n"
        "import time\n"
        f"while not pathlib.Path({str(go)!r}).exists():\n"
        "    time.sleep(0.01)\n"
        "pathlib.Path(sys.argv[1]).write_text('alive', encoding='utf-8')\n",
        encoding="utf-8",
    )
    leader = tmp_path / "leader.py"
    leader.write_text(
        "import pathlib\n"
        "import subprocess\n"
        "import sys\n"
        "import time\n"
        "release = pathlib.Path(sys.argv[1])\n"
        "while not release.exists():\n"
        "    time.sleep(0.005)\n"
        "subprocess.Popen([sys.executable, sys.argv[2], sys.argv[3]])\n"
        "pathlib.Path(sys.argv[4]).write_text('forked', encoding='utf-8')\n"
        "time.sleep(30)\n",
        encoding="utf-8",
    )
    real_killpg = os.killpg
    sweeps: list[int] = []

    def killpg(pgid: int, sig: int) -> None:
        sweeps.append(pgid)
        if len(sweeps) == 1:
            release.write_text("release", encoding="utf-8")
            deadline = time.monotonic() + 10
            while not forked.exists() and time.monotonic() < deadline:
                time.sleep(0.005)
            return
        real_killpg(pgid, sig)

    with mock.patch.object(os, "killpg", killpg):
        outcome = verify_timed.run_timed_attempt(
            "forking-gate",
            0.3,
            [
                sys.executable,
                str(leader),
                str(release),
                str(descendant),
                str(marker),
                str(forked),
            ],
        )
    assert outcome == (True, True, 1)
    go.write_text("go")
    time.sleep(1.0)
    assert not marker.exists()


def test_timed_gate_timeout_cites_the_time_budget_policy() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        exit_code = verify_timed.run_timed(
            ["timed", "probe", "0.3", sys.executable, "-c", "import time; time.sleep(30)"]
        )
    assert exit_code == 1
    output = stderr.getvalue()
    assert "gate-script-policy.md" in output
    assert "testing-policy.md" in output


def test_timed_gate_terminates_its_child_when_the_runner_is_signalled(tmp_path: Path) -> None:
    marker = tmp_path / "child.txt"
    release = tmp_path / "release.txt"
    script = (
        "import pathlib, time\n"
        f"pathlib.Path({str(marker)!r}).write_text('started')\n"
        f"release = pathlib.Path({str(release)!r})\n"
        "while not release.exists():\n"
        "    time.sleep(0.05)\n"
        f"pathlib.Path({str(marker)!r}).write_text('finished')\n"
    )
    runner = subprocess.Popen(
        [sys.executable, "tools/verify.py", "timed", "probe", "30", sys.executable, "-c", script],
        cwd=verify.REPO_ROOT,
    )
    deadline = time.monotonic() + 20
    while not marker.exists() and time.monotonic() < deadline:
        time.sleep(0.05)
    assert marker.exists(), "the timed gate never started its child"
    runner.terminate()
    assert runner.wait(timeout=10) == SIGNALLED_EXIT_CODE
    release.write_text("release", encoding="utf-8")
    time.sleep(1.0)
    assert marker.read_text(encoding="utf-8") == "started"


def test_timed_gate_runner_is_killable_when_its_parent_blocks_sigterm(tmp_path: Path) -> None:
    marker = tmp_path / "child.txt"
    release = tmp_path / "release.txt"
    script = (
        "import pathlib, time\n"
        f"pathlib.Path({str(marker)!r}).write_text('started')\n"
        f"release = pathlib.Path({str(release)!r})\n"
        "while not release.exists():\n"
        "    time.sleep(0.05)\n"
        f"pathlib.Path({str(marker)!r}).write_text('finished')\n"
    )
    blocked_in_parent = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM})
    try:
        runner = subprocess.Popen(
            [
                sys.executable,
                "tools/verify.py",
                "timed",
                "probe",
                "30",
                sys.executable,
                "-c",
                script,
            ],
            cwd=verify.REPO_ROOT,
        )
    finally:
        signal.pthread_sigmask(signal.SIG_SETMASK, blocked_in_parent)
    deadline = time.monotonic() + 20
    while not marker.exists() and time.monotonic() < deadline:
        time.sleep(0.05)
    assert marker.exists(), "the timed gate never started its child"
    runner.terminate()
    assert runner.wait(timeout=10) == SIGNALLED_EXIT_CODE
    release.write_text("release", encoding="utf-8")


_TIMED_GATE_CHILD_SOURCE = """import os
import pathlib
import sys
import time

with pathlib.Path(sys.argv[1]).open("a", encoding="utf-8") as handle:
    handle.write(f"{os.getpid()}\\n")
time.sleep(30)
"""

_TIMED_GATE_PARENT_SOURCE = """import subprocess
import sys
import time

subprocess.Popen([sys.executable, sys.argv[1], sys.argv[2]])
time.sleep(30)
"""

_TIMED_GATE_ESCAPED_CHILD_SOURCE = """import os
import pathlib
import sys
import time

os.setsid()
with pathlib.Path(sys.argv[1]).open("a", encoding="utf-8") as handle:
    handle.write(f"{os.getpid()}\\n")
time.sleep(30)
"""


_TIMED_GATE_BOUND_SECONDS = 10
_TIMED_GATE_ATTEMPTS = 2
_TIMED_GATE_EXIT_WAIT_SECONDS = 5.0
_RED_GATE_EXIT_CODE = 3


class _ScriptedClock:
    def __init__(self, readings: list[float]) -> None:
        self._readings = list(readings)
        self._current = self._readings[0]

    def __call__(self) -> float:
        if self._readings:
            self._current = self._readings.pop(0)
        return self._current


class _ReadyBudgetClock:
    def __init__(self, ready: Callable[[], bool], limit_seconds: float = 15.0) -> None:
        self._ready = ready
        self._limit = limit_seconds
        self._started = time.monotonic()
        self._reading = 0.0

    def __call__(self) -> float:
        if not self._ready() and time.monotonic() - self._started <= self._limit:
            return self._reading
        self._reading += 1.0
        return self._reading


def _published_pids(path: Path) -> list[int]:
    if not path.exists():
        return []
    pids: list[int] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        try:
            pids.append(int(line))
        except ValueError:
            continue
    return pids


def _wait_for_process_exit(pid: int, timeout: float) -> bool:
    deadline = time.monotonic() + timeout
    while True:
        with contextlib.suppress(ChildProcessError):
            os.waitpid(pid, os.WNOHANG)
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return True
        except PermissionError:
            return False
        if time.monotonic() >= deadline:
            return False
        time.sleep(0.02)


def _run_timed(argv: list[str], clock: Callable[[], float] = time.monotonic) -> tuple[int, str]:
    buffer = io.StringIO()
    with contextlib.redirect_stdout(buffer):
        status = verify_timed.run_timed(argv, clock)
    return status, buffer.getvalue()


def _run_timed_on_an_idle_host(
    argv: list[str], clock: Callable[[], float] = time.monotonic
) -> tuple[int, str]:
    with mock.patch.dict(os.environ, {verify_timed.GATE_ROOT_PID_ENV: "1"}):
        return _run_timed(argv, clock)


def test_timed_gate_fails_red_when_the_command_outlives_its_budget() -> None:
    started = time.monotonic()
    status, output = _run_timed_on_an_idle_host(
        ["timed", "slow-gate", "1", sys.executable, "-c", "import time; time.sleep(30)"]
    )
    elapsed = time.monotonic() - started
    assert status == 1
    assert elapsed < _TIMED_GATE_BOUND_SECONDS
    assert "gate slow-gate exceeded the 1s budget and was terminated" in output


def test_timed_gate_reports_elapsed_time_for_a_passing_gate() -> None:
    status, output = _run_timed_on_an_idle_host(
        ["timed", "fast-gate", "30", sys.executable, "-c", "print('gate ran')"]
    )
    assert status == 0
    assert "gate fast-gate took " in output
    assert "exceeded the 30s budget" not in output


def test_timed_gate_fails_a_command_that_would_succeed_past_its_budget() -> None:
    status, output = _run_timed_on_an_idle_host(
        ["timed", "overrun-gate", "1", sys.executable, "-c", "import time; time.sleep(3)"]
    )
    assert status == 1
    assert "gate overrun-gate exceeded the 1s budget and was terminated" in output


def test_timed_gate_records_the_contention_share_beside_its_timing() -> None:
    with mock.patch.object(verify_timed, "HostContention") as contention:
        contention.return_value.share.return_value = 0.5
        status, output = _run_timed(
            ["timed", "contended-gate", "30", sys.executable, "-c", "print('gate ran')"]
        )
    assert status == 0
    assert "contention share 0.50" in output
    assert "recorded" in output


def test_timed_gate_accepts_an_overrun_a_contended_host_caused() -> None:
    clock = _ScriptedClock([0.0, 0.0, 2.0])
    with mock.patch.object(verify_timed, "HostContention") as contention:
        contention.return_value.share.return_value = 0.9
        status, output = _run_timed(
            ["timed", "starved-gate", "1", sys.executable, "-c", "print('starved')"],
            clock,
        )
    assert status == 0
    assert "crossed the 1s budget on a contended host" in output


def test_process_cpu_time_reads_the_ps_time_field() -> None:
    assert abs(verify_timed.parse_process_cpu_time("219:11.96") - 13151.96) < CPU_TIME_EPSILON
    assert abs(verify_timed.parse_process_cpu_time("1-02:03:04.05") - 93784.05) < CPU_TIME_EPSILON
    assert verify_timed.parse_process_cpu_time("not-a-time") == 0.0


def test_descendant_pids_covers_a_process_tree() -> None:
    parents = {1: 0, 2: 1, 3: 2, 4: 1, 5: 9}
    assert verify_timed.descendant_pids(1, parents) == {1, 2, 3, 4}
    assert verify_timed.descendant_pids(9, parents) == {9, 5}


def test_a_timed_step_is_charged_for_the_gate_work_it_does_not_own() -> None:
    parents = {100: 1, 101: 100, 200: 100, 201: 200}
    step = verify_timed.HostContention(root_pid=100, own_pid=200)
    step.first_cpu = dict.fromkeys(parents, 0.0)
    step.last_cpu = {100: 0.0, 101: 8.0, 200: 0.0, 201: 1.0}
    step.parent_of = parents
    assert step.own_pids() == {200, 201}
    assert step.share(1.0) > CONTENDED_SHARE_FLOOR

    whole_gate = verify_timed.HostContention(root_pid=100)
    whole_gate.first_cpu = step.first_cpu
    whole_gate.last_cpu = step.last_cpu
    whole_gate.parent_of = parents
    assert whole_gate.share(1.0) == 0.0


def test_a_timed_window_owns_the_tree_of_the_step_it_measures() -> None:
    window = verify_timed.ContentionWindow(10.0, time.monotonic)
    window.own(OWNED_STEP_PID)
    assert window.contention.own_pid == OWNED_STEP_PID


def test_contention_adjusted_seconds_removes_the_share_the_host_was_busy() -> None:
    assert verify_timed.adjusted_seconds(ADJUSTED_ELAPSED_SECONDS, 0.0) == ADJUSTED_ELAPSED_SECONDS
    assert (
        abs(
            verify_timed.adjusted_seconds(ADJUSTED_ELAPSED_SECONDS, ADJUSTED_SHARE)
            - ADJUSTED_RESULT_SECONDS
        )
        < CPU_TIME_EPSILON
    )
    assert verify_timed.adjusted_seconds(ADJUSTED_ELAPSED_SECONDS, 1.0) == 0.0


def test_outer_verify_contention_check_judges_adjusted_time(
    tmp_path: Path,
) -> None:
    record = tmp_path / "verify-contention.json"
    record.write_text('{"share": 0.25, "elapsed": 160.0, "root_pid": 1}', encoding="utf-8")
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        contended = verify_timed.check_contention(record, 160.0, 124.0)
        quiet = verify_timed.check_contention(record, 160.0, 100.0)
        under = verify_timed.check_contention(record, 100.0, 124.0)
    reported = stdout.getvalue()
    assert contended == 0
    assert quiet == 1
    assert under == 0
    assert "adjusted" in reported
    assert "verify exceeded the 100s enforced limit" in reported


def test_timed_gate_reruns_once_and_passes_when_the_re_run_fits_the_budget() -> None:
    clock = _ScriptedClock([0.0, 0.0, 2.0])
    with mock.patch.object(verify_timed, "HostContention") as contention:
        contention.return_value.share.return_value = 0.0
        status, output = _run_timed(
            ["timed", "contended-gate", "1", sys.executable, "-c", "print('second')"],
            clock,
        )
    assert status == 0
    assert "gate contended-gate exceeded the 1s budget" in output
    assert "gate contended-gate is re-run once with the same 1s budget" in output
    assert "gate contended-gate passed on the re-run" in output


def test_timed_gate_fails_when_the_re_run_overruns_the_budget_again() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        status, output = _run_timed(
            ["timed", "slow-gate", "1", sys.executable, "-c", "import time; time.sleep(30)"]
        )
    assert status == 1
    terminations = output.count("gate slow-gate exceeded the 1s budget and was terminated")
    assert terminations == _TIMED_GATE_ATTEMPTS
    assert "gate slow-gate is re-run once with the same 1s budget" in output
    assert "gate-script-policy.md" in stderr.getvalue()


def test_timed_gate_does_not_rerun_a_command_that_exits_non_zero() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        status, output = _run_timed(
            ["timed", "red-gate", "30", sys.executable, "-c", "raise SystemExit(3)"]
        )
    assert status == _RED_GATE_EXIT_CODE
    assert "is re-run once" not in output


def test_timed_gate_kills_the_process_tree_it_started(tmp_path: Path) -> None:
    child = tmp_path / "child.py"
    parent = tmp_path / "parent.py"
    published = tmp_path / "grandchild.pids"
    child.write_text(_TIMED_GATE_CHILD_SOURCE, encoding="utf-8")
    parent.write_text(_TIMED_GATE_PARENT_SOURCE, encoding="utf-8")
    clock = _ReadyBudgetClock(lambda: bool(_published_pids(published)))
    status, _output = _run_timed(
        ["timed", "tree-gate", "1", sys.executable, str(parent), str(child), str(published)],
        clock,
    )
    assert status == 1
    pids = _published_pids(published)
    assert pids, "the timed gate never started the grandchild it had to kill"
    for pid in pids:
        gone = _wait_for_process_exit(pid, _TIMED_GATE_EXIT_WAIT_SECONDS)
        assert gone, f"the timed gate left the grandchild {pid} alive"


def test_timed_gate_kills_a_descendant_that_leaves_the_process_group(tmp_path: Path) -> None:
    child = tmp_path / "escaped.py"
    parent = tmp_path / "parent.py"
    published = tmp_path / "escaped.pids"
    child.write_text(_TIMED_GATE_ESCAPED_CHILD_SOURCE, encoding="utf-8")
    parent.write_text(_TIMED_GATE_PARENT_SOURCE, encoding="utf-8")
    clock = _ReadyBudgetClock(lambda: bool(_published_pids(published)))
    status, _output = _run_timed(
        ["timed", "escaped-gate", "1", sys.executable, str(parent), str(child), str(published)],
        clock,
    )
    assert status == 1
    pids = _published_pids(published)
    assert pids, "the timed gate never started the descendant it had to kill"
    for pid in pids:
        gone = _wait_for_process_exit(pid, _TIMED_GATE_EXIT_WAIT_SECONDS)
        assert gone, f"the timed gate left the escaped descendant {pid} alive"


def _gate_process(pid: int) -> mock.MagicMock:
    process = mock.MagicMock()
    process.pid = pid
    return process


def _process_readings(
    readings: list[dict[int, verify_timed.ProcessState]],
) -> Callable[[], dict[int, verify_timed.ProcessState]]:
    calls = [0]

    def fake_states() -> dict[int, verify_timed.ProcessState]:
        index = min(calls[0], len(readings) - 1)
        calls[0] += 1
        return readings[index]

    return fake_states


def test_timed_gate_does_not_signal_a_process_that_recycled_the_gate_pid() -> None:
    root_pid = 4242
    readings = [
        {
            root_pid: verify_timed.ProcessState(1, root_pid, "S", "bystander-start"),
        },
    ]
    with (
        mock.patch.object(
            verify_timed, "read_process_states", side_effect=_process_readings(readings)
        ),
        mock.patch.object(os, "killpg") as killpg,
        mock.patch.object(os, "kill") as kill,
    ):
        verify_timed.kill_timed_gate_group(_gate_process(root_pid), None, "gate-start")
    assert killpg.call_args_list == []
    assert kill.call_args_list == []


def test_timed_gate_does_not_kill_a_pid_a_recycled_process_owns() -> None:
    root_pid = 4242
    recycled_pid = 5151
    readings = [
        {
            root_pid: verify_timed.ProcessState(root_pid, root_pid, "S", "root-start"),
            recycled_pid: verify_timed.ProcessState(root_pid, root_pid, "S", "child-start"),
        },
        {
            root_pid: verify_timed.ProcessState(root_pid, root_pid, "S", "root-start"),
            recycled_pid: verify_timed.ProcessState(1, recycled_pid, "S", "other-start"),
        },
    ]
    with (
        mock.patch.object(
            verify_timed, "read_process_states", side_effect=_process_readings(readings)
        ),
        mock.patch.object(os, "killpg"),
        mock.patch.object(os, "kill") as kill,
    ):
        verify_timed.kill_timed_gate_group(_gate_process(root_pid))
    assert recycled_pid not in [call.args[0] for call in kill.call_args_list]


def test_timed_gate_kills_a_descendant_whose_identity_still_matches() -> None:
    root_pid = 4242
    child_pid = 5151
    readings = [
        {
            root_pid: verify_timed.ProcessState(root_pid, root_pid, "S", "root-start"),
            child_pid: verify_timed.ProcessState(root_pid, root_pid, "S", "child-start"),
        },
        {
            root_pid: verify_timed.ProcessState(root_pid, root_pid, "S", "root-start"),
            child_pid: verify_timed.ProcessState(1, child_pid, "S", "child-start"),
        },
    ]
    with (
        mock.patch.object(
            verify_timed, "read_process_states", side_effect=_process_readings(readings)
        ),
        mock.patch.object(os, "killpg"),
        mock.patch.object(os, "kill") as kill,
    ):
        verify_timed.kill_timed_gate_group(_gate_process(root_pid))
    assert child_pid in [call.args[0] for call in kill.call_args_list]


def test_timed_gate_does_not_kill_a_process_group_it_no_longer_owns() -> None:
    root_pid = 4242
    with (
        mock.patch.object(verify_timed, "read_process_states", return_value={}),
        mock.patch.object(os, "killpg") as killpg,
        mock.patch.object(os, "kill") as kill,
    ):
        verify_timed.kill_timed_gate_group(_gate_process(root_pid))
    assert killpg.call_args_list == []
    assert kill.call_args_list == []


def test_timed_gate_process_table_reads_are_bounded() -> None:
    with mock.patch("subprocess.run") as run:
        run.return_value = subprocess.CompletedProcess([], 0, stdout="", stderr="")
        assert verify_timed.read_process_states() == {}
        assert verify_timed.read_process_cpu() == {}
    timeouts = [call.kwargs.get("timeout") for call in run.call_args_list]
    assert timeouts == [verify_timed.PS_COMMAND_TIMEOUT_SECONDS] * 2


def test_timed_gate_survives_a_wedged_process_table_read() -> None:
    with mock.patch("subprocess.run") as run:
        run.side_effect = subprocess.TimeoutExpired(cmd=["/bin/ps"], timeout=1.0)
        assert verify_timed.read_process_states() is None
        assert verify_timed.read_process_cpu() is None


def test_timed_gate_retries_the_process_table_read_the_kill_sweep_needs() -> None:
    with mock.patch("subprocess.run") as run:
        run.side_effect = subprocess.TimeoutExpired(cmd=["/bin/ps"], timeout=1.0)
        assert (
            verify_timed.read_process_states(verify_timed.PROCESS_TABLE_READ_BUDGET_SECONDS) is None
        )
    timeouts = [call.kwargs.get("timeout") for call in run.call_args_list]
    assert timeouts == [
        verify_timed.PS_COMMAND_TIMEOUT_SECONDS,
        verify_timed.PS_COMMAND_RETRY_TIMEOUT_SECONDS,
    ]


def test_timed_gate_retries_a_process_table_read_that_timed_out() -> None:
    with mock.patch("subprocess.run") as run:
        run.side_effect = subprocess.TimeoutExpired(cmd=["/bin/ps"], timeout=1.0)
        assert verify_timed.read_process_cpu() is None
    timeouts = [call.kwargs.get("timeout") for call in run.call_args_list]
    assert timeouts == [
        verify_timed.PS_COMMAND_TIMEOUT_SECONDS,
        verify_timed.PS_COMMAND_RETRY_TIMEOUT_SECONDS,
    ]


def test_timed_gate_keeps_the_contention_it_measured_when_the_read_fails() -> None:
    contention = verify_timed.HostContention(root_pid=None)
    table = {10: (1, 5.0), 11: (1, 3.0)}
    with mock.patch.object(verify_timed, "read_process_cpu", return_value=table):
        contention.sample()
    assert contention.last_cpu == {10: 5.0, 11: 3.0}
    with mock.patch.object(verify_timed, "read_process_cpu", return_value=None):
        contention.sample()
    assert contention.last_cpu == {10: 5.0, 11: 3.0}
    assert contention.parent_of == {10: 1, 11: 1}


def test_timed_gate_reaps_a_background_child_when_the_step_succeeds(tmp_path: Path) -> None:
    marker = tmp_path / "background.txt"
    started = tmp_path / "started.txt"
    go = tmp_path / "go.txt"
    child = tmp_path / "child.py"
    child.write_text(
        "import pathlib\n"
        "import time\n"
        f"pathlib.Path({str(started)!r}).write_text('started', encoding='utf-8')\n"
        f"while not pathlib.Path({str(go)!r}).exists():\n"
        "    time.sleep(0.01)\n"
        f"pathlib.Path({str(marker)!r}).write_text('alive', encoding='utf-8')\n",
        encoding="utf-8",
    )
    parent = tmp_path / "parent.py"
    parent.write_text(
        "import pathlib\n"
        "import subprocess\n"
        "import sys\n"
        "import time\n"
        f"subprocess.Popen([sys.executable, {str(child)!r}])\n"
        f"deadline = time.monotonic() + 10\n"
        f"while not pathlib.Path({str(started)!r}).exists():\n"
        "    if time.monotonic() > deadline:\n"
        "        raise SystemExit(1)\n"
        "    time.sleep(0.01)\n",
        encoding="utf-8",
    )
    status = verify_timed.run_timed(["timed", "probe", "30", sys.executable, str(parent)])
    assert status == 0
    go.write_text("go", encoding="utf-8")
    time.sleep(1.0)
    assert not marker.exists()


def test_timed_gate_reaps_an_escaped_descendant_when_the_step_succeeds(tmp_path: Path) -> None:
    marker = tmp_path / "escaped.txt"
    started = tmp_path / "started.txt"
    go = tmp_path / "go.txt"
    child = tmp_path / "escaped.py"
    child.write_text(
        "import os\n"
        "import pathlib\n"
        "import time\n"
        "os.setsid()\n"
        f"pathlib.Path({str(started)!r}).write_text('started', encoding='utf-8')\n"
        f"while not pathlib.Path({str(go)!r}).exists():\n"
        "    time.sleep(0.01)\n"
        f"pathlib.Path({str(marker)!r}).write_text('alive', encoding='utf-8')\n",
        encoding="utf-8",
    )
    parent = tmp_path / "parent.py"
    parent.write_text(
        "import pathlib\n"
        "import subprocess\n"
        "import sys\n"
        "import time\n"
        f"subprocess.Popen([sys.executable, {str(child)!r}])\n"
        f"deadline = time.monotonic() + 10\n"
        f"while not pathlib.Path({str(started)!r}).exists():\n"
        "    if time.monotonic() > deadline:\n"
        "        raise SystemExit(1)\n"
        "    time.sleep(0.01)\n"
        "time.sleep(1)\n",
        encoding="utf-8",
    )
    status = verify_timed.run_timed(["timed", "probe", "30", sys.executable, str(parent)])
    assert status == 0
    go.write_text("go", encoding="utf-8")
    time.sleep(1.0)
    assert not marker.exists()


def test_a_timed_gate_kills_its_process_group_when_the_process_table_cannot_be_read(
    tmp_path: Path,
) -> None:
    marker = tmp_path / "grandchild.txt"
    grandchild = (
        "import os, pathlib, time\n"
        "parent = os.getppid()\n"
        "deadline = time.monotonic() + 20\n"
        "while time.monotonic() < deadline:\n"
        "    try:\n"
        "        os.kill(parent, 0)\n"
        "    except OSError:\n"
        "        time.sleep(0.5)\n"
        f"        pathlib.Path({str(marker)!r}).write_text('alive', encoding='utf-8')\n"
        "        break\n"
        "    time.sleep(0.02)\n"
    )
    script = (
        "import subprocess, sys, time\n"
        f"subprocess.Popen([sys.executable, '-c', {grandchild!r}])\n"
        "time.sleep(30)\n"
    )
    stderr = io.StringIO()
    with (
        mock.patch.object(verify_timed, "read_process_states", return_value=None),
        contextlib.redirect_stderr(stderr),
    ):
        returncode = verify_timed.run_once_attempt("probe", 0.5, [sys.executable, "-c", script])
    assert returncode == verify_timed.DOTNET_SUITE_TIMEOUT_EXIT_CODE
    time.sleep(1.5)
    assert not marker.exists()
