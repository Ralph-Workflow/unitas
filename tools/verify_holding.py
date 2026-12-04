from __future__ import annotations

import subprocess
import threading
import time
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Callable
    from pathlib import Path


class HoldingProcess:
    def __init__(self, hold_seconds: float, order: Path) -> None:
        self.pid = 4194303
        self.returncode: int | None = None
        self._hold_seconds = hold_seconds
        self._order = order
        self._finished = threading.Event()
        with order.open("a", encoding="utf-8") as handle:
            handle.write("S")
        self._thread = threading.Thread(target=self._hold, daemon=True)
        self._thread.start()

    def _hold(self) -> None:
        time.sleep(self._hold_seconds)
        self.returncode = 0
        with self._order.open("a", encoding="utf-8") as handle:
            handle.write("E")
        self._finished.set()

    def communicate(self, timeout: float | None = None) -> tuple[bytes, None]:
        if not self._finished.wait(timeout):
            raise subprocess.TimeoutExpired(cmd="holding", timeout=timeout or 0.0)
        return b"", None

    def poll(self) -> int | None:
        return self.returncode


def holding_popen(hold_seconds: float, order: Path) -> Callable[..., HoldingProcess]:
    def popen(*_args: object, **_kwargs: object) -> HoldingProcess:
        return HoldingProcess(hold_seconds, order)

    return popen


class SubprocessShim:
    DEVNULL = subprocess.DEVNULL
    PIPE = subprocess.PIPE
    STDOUT = subprocess.STDOUT
    TimeoutExpired = subprocess.TimeoutExpired

    def __init__(self, popen: Callable[..., HoldingProcess]) -> None:
        self.Popen = popen
