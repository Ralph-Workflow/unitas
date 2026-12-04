from __future__ import annotations

import os
import shlex
import subprocess
import sys
import time
from typing import TYPE_CHECKING
from unittest import mock

from tools import verify, verify_slot

if TYPE_CHECKING:
    from pathlib import Path

GATE_SLOT_FILE_MODE = 0o600
GATE_SLOT_FAILURE_EXIT_CODE = 7
GATE_SLOT_WAIT_SECONDS = 0.4
GATE_SLOT_HOLD_SECONDS = 1
GATE_SLOT_ORDER = ["start", "end", "start", "end"]


def gate_slot_command(script: str) -> list[str]:
    return [
        sys.executable,
        str(verify.REPO_ROOT / "tools" / "verify.py"),
        "gate-slot",
        "--",
        "/bin/sh",
        "-c",
        script,
    ]


def test_the_full_gate_takes_the_host_wide_gate_slot() -> None:
    makefile = (verify.REPO_ROOT / "Makefile").read_text(encoding="utf-8")
    assert "tools/verify.py gate-slot -- $(MAKE) --no-print-directory verify-gate-run" in makefile


def test_the_gate_slot_path_honours_the_override(tmp_path: Path) -> None:
    override = tmp_path / "slot.lock"
    with mock.patch.dict(os.environ, {verify_slot.SLOT_PATH_ENV: str(override)}, clear=True):
        assert verify_slot.slot_path() == override


def test_the_gate_slot_file_is_private(tmp_path: Path) -> None:
    slot = tmp_path / "gate-slot.lock"
    handle = verify_slot.open_slot(slot)
    os.close(handle)
    assert slot.stat().st_mode & 0o777 == GATE_SLOT_FILE_MODE


def test_the_gate_slot_preserves_the_command_exit_code(tmp_path: Path) -> None:
    environment = {**os.environ, verify_slot.SLOT_PATH_ENV: str(tmp_path / "gate-slot.lock")}
    result = subprocess.run(
        gate_slot_command("exit 7"),
        env=environment,
        cwd=verify.REPO_ROOT,
        check=False,
    )
    assert result.returncode == GATE_SLOT_FAILURE_EXIT_CODE


def test_the_gate_slot_serializes_two_full_gates(tmp_path: Path) -> None:
    environment = {**os.environ, verify_slot.SLOT_PATH_ENV: str(tmp_path / "gate-slot.lock")}
    order = tmp_path / "order.txt"
    quoted = shlex.quote(str(order))
    script = f"echo start >> {quoted}; sleep {GATE_SLOT_HOLD_SECONDS}; echo end >> {quoted}"
    command = gate_slot_command(script)
    first = subprocess.Popen(
        command,
        env=environment,
        cwd=verify.REPO_ROOT,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(GATE_SLOT_WAIT_SECONDS)
    second = subprocess.Popen(
        command,
        env=environment,
        cwd=verify.REPO_ROOT,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    assert first.wait(timeout=120) == 0
    assert second.wait(timeout=120) == 0
    assert order.read_text(encoding="utf-8").split() == GATE_SLOT_ORDER
