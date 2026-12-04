from __future__ import annotations

import contextlib
import io
import os
import shutil
import signal
import sys
import tempfile
import time
from typing import TYPE_CHECKING
from unittest import mock

from tools import verify_timed

if TYPE_CHECKING:
    from collections.abc import Callable
    from pathlib import Path

REAL_MKDTEMP = tempfile.mkdtemp
STEP_WAIT_SECONDS = 10.0
LEAK_SLEEP_SECONDS = 300.0
STEP_FAILURE_EXIT_CODE = 3


def _capture_in(directory: Path) -> Callable[[str], str]:
    def make_capture_dir(prefix: str) -> str:
        return REAL_MKDTEMP(prefix=prefix, dir=str(directory))

    return make_capture_dir


def _audit(
    step_pid: int = 10,
    identities: dict[int, str] | None = None,
    baseline: set[int] | None = None,
    step_cwd: str = "/repo",
) -> verify_timed.StepAudit:
    return verify_timed.StepAudit(
        step_pid=step_pid,
        identities=identities or {},
        baseline=frozenset(baseline or set()),
        step_cwd=step_cwd,
    )


def _detached_leak_script(tmp_path: Path) -> Path:
    pid_file = tmp_path / "leaked.pid"
    detached = tmp_path / "detached.py"
    detached.write_text(
        "import os\n"
        "import pathlib\n"
        "import sys\n"
        "import time\n"
        "os.setpgid(0, 0)\n"
        "child = os.fork()\n"
        "if child:\n"
        "    os._exit(0)\n"
        "while os.getppid() != 1:\n"
        "    time.sleep(0.01)\n"
        "pathlib.Path(sys.argv[1]).write_text(str(os.getpid()), encoding='utf-8')\n"
        f"time.sleep({LEAK_SLEEP_SECONDS})\n",
        encoding="utf-8",
    )
    step = tmp_path / "step.py"
    step.write_text(
        "import pathlib\n"
        "import subprocess\n"
        "import sys\n"
        "import time\n"
        f"subprocess.Popen([sys.executable, {str(detached)!r}, {str(pid_file)!r}])\n"
        "deadline = time.monotonic() + 10\n"
        f"while not pathlib.Path({str(pid_file)!r}).exists():\n"
        "    if time.monotonic() > deadline:\n"
        "        raise SystemExit(1)\n"
        "    time.sleep(0.01)\n",
        encoding="utf-8",
    )
    return step


def _kill(pid: int) -> None:
    try:
        os.kill(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        return
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.01)


def test_a_healthy_bounded_step_reports_no_survivors_and_keeps_its_exit_code() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        returncode, output = verify_timed.run_bounded_step(
            "probe",
            ["/bin/sleep", "0.1"],
            10.0,
        )
    assert returncode == 0
    assert output == ""
    assert "FAIL" not in stderr.getvalue()


def test_a_bounded_step_that_ends_at_once_reports_no_survivors() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        returncode, _output = verify_timed.run_bounded_step(
            "probe",
            ["/usr/bin/true"],
            10.0,
        )
    assert returncode == 0
    assert "FAIL" not in stderr.getvalue()


def test_a_bounded_step_leaves_no_capture_directory_behind(tmp_path: Path) -> None:
    with mock.patch.object(tempfile, "mkdtemp", side_effect=_capture_in(tmp_path)):
        returncode, _output = verify_timed.run_bounded_step(
            "probe",
            ["/usr/bin/true"],
            10.0,
        )
    assert returncode == 0
    assert list(tmp_path.iterdir()) == []


def test_a_failing_step_keeps_its_own_exit_code() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        returncode, _output = verify_timed.run_bounded_step(
            "failing-step",
            ["/bin/sh", "-c", "exit 3"],
            10.0,
        )
    assert returncode == STEP_FAILURE_EXIT_CODE


def test_a_step_that_overruns_its_budget_keeps_the_timeout_exit_code() -> None:
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        returncode, _output = verify_timed.run_bounded_step(
            "slow-step",
            ["/bin/sleep", "30"],
            0.3,
        )
    assert returncode == verify_timed.BOUNDED_STEP_TIMEOUT_EXIT_CODE
    assert "timed out" in stderr.getvalue()


def test_a_bounded_step_that_leaks_a_survivor_fails_the_step(tmp_path: Path) -> None:
    step = _detached_leak_script(tmp_path)
    pid_file = tmp_path / "leaked.pid"
    stderr = io.StringIO()
    try:
        with contextlib.redirect_stderr(stderr):
            returncode, _output = verify_timed.run_bounded_step(
                "leaky-step",
                [sys.executable, str(step)],
                STEP_WAIT_SECONDS,
            )
        assert returncode == verify_timed.BOUNDED_STEP_SURVIVOR_EXIT_CODE
        assert returncode != verify_timed.BOUNDED_STEP_TIMEOUT_EXIT_CODE
        reported = stderr.getvalue()
        assert "FAIL leaky-step" in reported
        assert "survived the step" in reported
        assert pid_file.exists()
        leaked_pid = int(pid_file.read_text(encoding="utf-8"))
        assert str(leaked_pid) in reported
    finally:
        if pid_file.exists():
            _kill(int(pid_file.read_text(encoding="utf-8")))


def test_a_temporary_directory_that_survives_the_step_fails_the_step(tmp_path: Path) -> None:
    stderr = io.StringIO()
    with (
        mock.patch.object(tempfile, "mkdtemp", side_effect=_capture_in(tmp_path)),
        mock.patch.object(shutil, "rmtree", return_value=None),
        contextlib.redirect_stderr(stderr),
    ):
        returncode, _output = verify_timed.run_bounded_step(
            "leaky-capture",
            ["/usr/bin/true"],
            10.0,
        )
    reported = stderr.getvalue()
    assert returncode == verify_timed.BOUNDED_STEP_SURVIVOR_EXIT_CODE
    assert "FAIL leaky-capture" in reported
    assert "temporary directory" in reported
    for leftover in tmp_path.iterdir():
        shutil.rmtree(leftover, ignore_errors=True)


def test_the_audit_names_a_group_member_that_outlived_the_step() -> None:
    states = {
        11: verify_timed.ProcessState(10, 10, "S", "child-start"),
        12: verify_timed.ProcessState(11, 10, "Z", "zombie-start"),
    }
    survivors = verify_timed.surviving_processes(_audit(), states, {})
    assert survivors == {11: "a live member of the step's process group"}


def test_the_audit_names_a_recorded_descendant_that_outlived_the_step() -> None:
    states = {11: verify_timed.ProcessState(1, 11, "S", "child-start")}
    survivors = verify_timed.surviving_processes(_audit(identities={11: "child-start"}), states, {})
    assert survivors == {11: "a descendant the step started"}


def test_the_audit_names_a_process_the_step_left_outside_its_group() -> None:
    states = {21: verify_timed.ProcessState(1, 21, "S", "orphan-start")}
    survivors = verify_timed.surviving_processes(_audit(), states, {21: 10})
    assert survivors == {21: "a live member of the step's session"}


def test_the_audit_names_a_process_left_in_a_session_the_step_started() -> None:
    states = {21: verify_timed.ProcessState(1, 21, "S", "orphan-start")}
    survivors = verify_timed.surviving_processes(
        _audit(identities={19: "leader-start"}), states, {21: 19}
    )
    assert survivors == {21: "a process the step left behind in a session it started"}


def test_the_audit_ignores_a_process_that_belongs_to_another_step() -> None:
    states = {21: verify_timed.ProcessState(1, 21, "S", "orphan-start")}
    survivors = verify_timed.surviving_processes(_audit(), states, {21: 99})
    assert survivors == {}


def test_the_audit_names_a_group_leader_that_the_step_left_outside_its_group() -> None:
    states = {21: verify_timed.ProcessState(1, 21, "S", "leader-start")}
    with mock.patch.object(verify_timed, "process_cwd", return_value="/repo"):
        survivors = verify_timed.surviving_processes(_audit(), states, {})
    assert survivors == {21: "a process the step started outside its process group"}


def test_the_audit_ignores_a_group_leader_with_a_live_parent_in_the_step_directory() -> None:
    states = {21: verify_timed.ProcessState(20, 21, "S", "leader-start")}
    with mock.patch.object(verify_timed, "process_cwd", return_value="/repo"):
        survivors = verify_timed.surviving_processes(_audit(), states, {})
    assert survivors == {}


def test_the_audit_ignores_a_group_leader_that_works_in_another_directory() -> None:
    states = {21: verify_timed.ProcessState(1, 21, "S", "leader-start")}
    with mock.patch.object(verify_timed, "process_cwd", return_value="/other"):
        survivors = verify_timed.surviving_processes(_audit(), states, {})
    assert survivors == {}
