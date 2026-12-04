from __future__ import annotations

import errno
import fcntl
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Sequence

SLOT_PATH_ENV = "UNITAS_GATE_SLOT_PATH"
DEFAULT_WAIT_SECONDS = 90.0
POLL_SECONDS = 0.2
LOCK_BUSY_ERRNOS = frozenset({errno.EACCES, errno.EAGAIN})
SLOT_FILE_MODE = 0o600


def slot_path() -> Path:
    override = os.environ.get(SLOT_PATH_ENV, "").strip()
    if override:
        return Path(override)
    home = os.environ.get("HOME", "").strip()
    if home:
        return Path(home) / ".cache" / "unitas" / "gate-slot.lock"
    return Path(tempfile.gettempdir()) / f"unitas-gate-slot-{os.getuid()}.lock"


def open_slot(path: Path) -> int:
    path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    return os.open(path, os.O_RDWR | os.O_CREAT, SLOT_FILE_MODE)


def try_lock(handle: int) -> bool:
    try:
        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError as error:
        if error.errno in LOCK_BUSY_ERRNOS:
            return False
        raise
    return True


def acquire(handle: int, wait_seconds: float) -> bool:
    deadline = time.monotonic() + wait_seconds
    announced = False
    while True:
        if try_lock(handle):
            return True
        if not announced:
            sys.stderr.write(
                "another full gate holds the host-wide gate slot; waiting for its turn "
                "(the wait is not gate time)\n"
            )
            announced = True
        if time.monotonic() >= deadline:
            sys.stderr.write(
                "host-wide gate slot wait timed out; continuing without the slot "
                "(docs/ralph-workflow-policy/verification-policy.md "
                "Default requirements rule 9)\n"
            )
            return False
        time.sleep(POLL_SECONDS)


def run_with_slot(command: Sequence[str], wait_seconds: float) -> int:
    path = slot_path()
    handle = open_slot(path)
    try:
        if acquire(handle, wait_seconds):
            sys.stderr.write(f"host-wide gate slot acquired: {path}\n")
        process = subprocess.Popen(list(command))
        return process.wait()
    finally:
        os.close(handle)
