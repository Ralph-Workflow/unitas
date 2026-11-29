from __future__ import annotations

import contextlib
import os
import signal
import subprocess
import sys
import time
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Sequence

REPO_ROOT = Path(__file__).resolve().parent.parent
TIMED_TERMINATION_GRACE_SECONDS = 5.0
TIMED_GROUP_KILL_POLL_SECONDS = 0.01
DOTNET_SUITE_TIMEOUT_EXIT_CODE = 124
RUN_ONCE_COMMAND_MIN_ARGS = 4


def kill_timed_gate_group(process: subprocess.Popen[bytes]) -> None:
    deadline = time.monotonic() + TIMED_TERMINATION_GRACE_SECONDS
    while True:
        group_killed = False
        if hasattr(os, "killpg"):
            try:
                os.killpg(process.pid, signal.SIGKILL)
                group_killed = True
            except (ProcessLookupError, PermissionError):
                pass
        with contextlib.suppress(ProcessLookupError):
            process.kill()
        process.poll()
        if not group_killed or time.monotonic() >= deadline:
            break
        time.sleep(TIMED_GROUP_KILL_POLL_SECONDS)


def run_once_attempt(label: str, budget: float, command: Sequence[str]) -> int:
    started = time.monotonic()
    process = subprocess.Popen(command, cwd=REPO_ROOT, start_new_session=True)
    try:
        try:
            process.wait(timeout=budget)
        except subprocess.TimeoutExpired:
            kill_timed_gate_group(process)
            with contextlib.suppress(subprocess.TimeoutExpired):
                process.wait(timeout=TIMED_TERMINATION_GRACE_SECONDS)
            sys.stderr.write(
                f"gate {label} exceeded the {budget:g}s runner limit and was terminated; a hung "
                "or crash-looping step is a defect to repair, never a budget to raise "
                "(docs/ralph-workflow-policy/testing-policy.md rule 8; "
                "docs/ralph-workflow-policy/gate-script-policy.md Failure output)\n"
            )
            return DOTNET_SUITE_TIMEOUT_EXIT_CODE
        returncode = process.returncode or 0
        elapsed = time.monotonic() - started
        sys.stdout.write(f"gate {label} took {elapsed:.2f}s (exit {returncode})\n")
        if returncode != 0:
            sys.stderr.write(
                f"gate {label} failed with exit {returncode}: fix the code or the check it runs, "
                "never the gate (docs/ralph-workflow-policy/gate-script-policy.md Failure output)\n"
            )
        return returncode
    finally:
        if process.poll() is None:
            kill_timed_gate_group(process)


def run_once(argv: Sequence[str]) -> int:
    if len(argv) < RUN_ONCE_COMMAND_MIN_ARGS:
        sys.stderr.write("usage: verify.py run-once <label> <budget-seconds> <command...>\n")
        return 2
    return run_once_attempt(argv[1], float(argv[2]), argv[3:])
