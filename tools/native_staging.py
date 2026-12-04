from __future__ import annotations

import os
import shutil
import tempfile
import time
from pathlib import Path
from stat import S_ISREG

MH_MAGIC = 0xFEEDFACE
MH_CIGAM = 0xCEFAEDFE
MH_MAGIC_64 = 0xFEEDFACF
MH_CIGAM_64 = 0xCFFAEDFE
FAT_MAGIC = 0xCAFEBABE
FAT_CIGAM = 0xBEBAFECA
FAT_MAGIC_64 = 0xCAFEBABF
FAT_CIGAM_64 = 0xBFBAFECA

ACCEPTED_MAGICS: tuple[bytes, ...] = tuple(
    magic.to_bytes(4, "big")
    for magic in (
        MH_MAGIC,
        MH_CIGAM,
        MH_MAGIC_64,
        MH_CIGAM_64,
        FAT_MAGIC,
        FAT_CIGAM,
        FAT_MAGIC_64,
        FAT_CIGAM_64,
    )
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
    before = _stat(source)
    if before is None:
        return f"the source {source} could not be inspected"
    if not S_ISREG(before.st_mode):
        return f"the source {source} is not a file"
    temporary = _temporary_path(snapshot)
    try:
        reason = _copy_reason(source, temporary, before)
        if reason is None:
            _publish(temporary, snapshot)
        return reason
    finally:
        temporary.unlink(missing_ok=True)


def _copy_reason(source: Path, temporary: Path, before: os.stat_result) -> str | None:
    copy_failure = _copy(source, temporary)
    if copy_failure is not None:
        return copy_failure
    after = _stat(source)
    if after is None:
        return f"the source {source} vanished while it was copied"
    if (before.st_mtime_ns, before.st_size) != (after.st_mtime_ns, after.st_size):
        return "the source changed while it was copied"
    return _content_reason(temporary, after.st_size)


def _content_reason(temporary: Path, expected_length: int) -> str | None:
    copied = _stat(temporary)
    if copied is None:
        return "the copy could not be inspected"
    if copied.st_size != expected_length:
        return (
            "the source changed while it was copied: "
            f"the copy length of {copied.st_size} bytes does not match "
            f"the source length of {expected_length} bytes"
        )
    magic = _read_magic(temporary)
    if magic not in ACCEPTED_MAGICS:
        return f"the copy carries the magic {magic.hex()} instead of a Mach-O image"
    return None


def _stat(path: Path) -> os.stat_result | None:
    try:
        return path.stat()
    except OSError:
        return None


def _read_magic(path: Path) -> bytes:
    try:
        with path.open("rb") as handle:
            return handle.read(4)
    except OSError as error:
        message = f"staging-error: {path} could not be read: {error}"
        raise StagingError(message) from error


def _copy(source: Path, destination: Path) -> str | None:
    try:
        shutil.copy2(source, destination)
    except OSError as error:
        return f"the source {source} could not be copied: {error}"
    return None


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
