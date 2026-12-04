from __future__ import annotations

import os
import shutil
import tempfile
import time
from pathlib import Path

ACCEPTED_MAGICS: tuple[bytes, ...] = (
    b"\xcf\xfa\xed\xfe",
    b"\xce\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xfe\xed\xfa\xce",
    b"\xca\xfe\xba\xbe",
)
DEFAULT_ATTEMPTS = 3
DEFAULT_RETRY_DELAY_SECONDS = 0.2


class StagingError(RuntimeError):
    pass


def stage_native_library(
    source: Path,
    snapshot: Path,
    *,
    attempts: int = DEFAULT_ATTEMPTS,
    retry_delay_seconds: float = DEFAULT_RETRY_DELAY_SECONDS,
) -> Path:
    if attempts < 1:
        message = f"staging-error: {source} was given {attempts} staging attempts"
        raise StagingError(message)
    if not source.is_file():
        message = f"staging-error: {source} is not a file"
        raise StagingError(message)
    snapshot.parent.mkdir(parents=True, exist_ok=True)
    reason = "the source could not be staged"
    for attempt in range(1, attempts + 1):
        if attempt > 1:
            time.sleep(retry_delay_seconds)
        outcome = _stage_once(source, snapshot)
        if outcome is None:
            return snapshot
        reason = outcome
    message = f"staging-error: {source} could not be staged into {snapshot}: {reason}"
    raise StagingError(message)


def _stage_once(source: Path, snapshot: Path) -> str | None:
    before = _signature(source)
    temporary = _temporary_path(snapshot)
    try:
        _copy(source, temporary)
        after = _signature(source)
        magic = _read_magic(temporary)
        if before != after:
            return "the source changed while it was copied"
        if magic not in ACCEPTED_MAGICS:
            return f"the copy carries the magic {magic.hex()} instead of a Mach-O image"
        _publish(temporary, snapshot)
        return None
    finally:
        temporary.unlink(missing_ok=True)


def _signature(path: Path) -> tuple[int, int]:
    try:
        stat = path.stat()
    except OSError as error:
        message = f"staging-error: {path} could not be inspected: {error}"
        raise StagingError(message) from error
    return (stat.st_mtime_ns, stat.st_size)


def _read_magic(path: Path) -> bytes:
    try:
        with path.open("rb") as handle:
            return handle.read(4)
    except OSError as error:
        message = f"staging-error: {path} could not be read: {error}"
        raise StagingError(message) from error


def _copy(source: Path, destination: Path) -> None:
    try:
        shutil.copy2(source, destination)
    except OSError as error:
        message = f"staging-error: {source} could not be copied into {destination}: {error}"
        raise StagingError(message) from error


def _publish(temporary: Path, snapshot: Path) -> None:
    try:
        temporary.replace(snapshot)
    except OSError as error:
        message = f"staging-error: the snapshot {snapshot} could not be published: {error}"
        raise StagingError(message) from error


def _temporary_path(snapshot: Path) -> Path:
    prefix = f"{snapshot.name}."
    handle, name = tempfile.mkstemp(dir=snapshot.parent, prefix=prefix, suffix=".partial")
    os.close(handle)
    return Path(name)
