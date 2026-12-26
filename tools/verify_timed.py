from __future__ import annotations

import contextlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, NamedTuple

if TYPE_CHECKING:
    from collections.abc import Callable, Sequence

REPO_ROOT = Path(__file__).resolve().parent.parent
TIMED_COMMAND_MIN_ARGS = 4
TIMED_TERMINATION_GRACE_SECONDS = 5.0
TIMED_RE_RUN_ATTEMPT = 2
TIMED_POLL_SECONDS = 0.05
TIMED_GROUP_KILL_POLL_SECONDS = 0.01
TIMED_KILL_SWEEP_LIMIT = 5
GATE_ROOT_PID_ENV = "UNITAS_GATE_ROOT_PID"
CONTENTION_SAMPLE_SECONDS = 1.0
CONTENTION_MAX_EXTENSION_FACTOR = 3.0
CPU_TIME_FIELD_PARTS = 3
CPU_TIME_MINUTE_PARTS = 2
PROCESS_TABLE_FIELD_PARTS = 5
SESSION_FIELD_PARTS = 2
ZOMBIE_STATE_PREFIX = "Z"
PS_COMMAND_TIMEOUT_SECONDS = 5.0
PS_COMMAND_RETRY_TIMEOUT_SECONDS = 15.0
PROCESS_TABLE_READ_BUDGET_SECONDS = PS_COMMAND_TIMEOUT_SECONDS + PS_COMMAND_RETRY_TIMEOUT_SECONDS
TIMED_DESCENDANT_SAMPLE_SECONDS = 0.5
CONTENTION_SAMPLE_ARGS = 3
CONTENTION_CHECK_ARGS = 5
RUN_ONCE_COMMAND_MIN_ARGS = 4
DOTNET_SUITE_TIMEOUT_EXIT_CODE = 124
BOUNDED_STEP_TIMEOUT_EXIT_CODE = 124
BOUNDED_STEP_START_ERROR_EXIT_CODE = 125
BOUNDED_STEP_SURVIVOR_EXIT_CODE = 126
TIMED_CAPTURE_PREFIX = "unitas-timed-"
TIMED_CAPTURE_FILE_NAME = "step-output.txt"
SURVIVOR_RECHECK_SECONDS = 0.15
ORPHAN_PARENT_PID = 1
SESSION_ID_FIELDS = ("pid=,sess=", "pid=,sid=")
TIMED_BUDGET_GUIDANCE = (
    "a gate that overruns its budget is a defect to diagnose, never a budget to raise: the "
    "verification time budget and its enforcement mechanism are recorded in "
    "docs/ralph-workflow-policy/verification-policy.md § Default requirements, and a slow or "
    "hanging suite is a missing production seam to add "
    "(docs/ralph-workflow-policy/testing-policy.md Default requirements "
    "rule 11; docs/ralph-workflow-policy/gate-script-policy.md Failure output)\n"
)


def parse_process_cpu_time(value: str) -> float:
    text = value.strip()
    days = 0
    if "-" in text:
        day_text, _, text = text.partition("-")
        try:
            days = int(day_text)
        except ValueError:
            return 0.0
    parts = text.split(":")
    try:
        if len(parts) == CPU_TIME_FIELD_PARTS:
            hours, minutes, seconds = parts
        elif len(parts) == CPU_TIME_MINUTE_PARTS:
            hours, minutes, seconds = "0", parts[0], parts[1]
        else:
            hours, minutes, seconds = "0", "0", parts[0]
        total = int(hours) * 3600 + int(minutes) * 60 + float(seconds)
    except ValueError:
        return 0.0
    return days * 86400 + total


def read_process_table(fields: str, timeout_budget: float) -> str | None:
    remaining = timeout_budget
    for attempt_timeout in (PS_COMMAND_TIMEOUT_SECONDS, PS_COMMAND_RETRY_TIMEOUT_SECONDS):
        if remaining <= 0:
            break
        attempt = min(attempt_timeout, remaining)
        remaining -= attempt
        try:
            result = subprocess.run(
                ["/bin/ps", "-A", "-o", fields],
                capture_output=True,
                text=True,
                check=False,
                timeout=attempt,
            )
        except subprocess.TimeoutExpired:
            continue
        return result.stdout
    return None


def read_process_cpu(
    timeout_budget: float = PROCESS_TABLE_READ_BUDGET_SECONDS,
) -> dict[int, tuple[int, float]] | None:
    text = read_process_table("pid=,ppid=,time=", timeout_budget)
    if text is None:
        sys.stderr.write(
            f"the process table read timed out after {timeout_budget:g}s; the gate keeps "
            "the host contention it last measured\n"
        )
        return None
    processes: dict[int, tuple[int, float]] = {}
    for line in text.splitlines():
        fields = line.split(None, 2)
        if len(fields) != CPU_TIME_FIELD_PARTS:
            continue
        try:
            pid = int(fields[0])
            ppid = int(fields[1])
        except ValueError:
            continue
        processes[pid] = (ppid, parse_process_cpu_time(fields[2]))
    return processes


class ProcessState(NamedTuple):
    ppid: int
    pgid: int
    state: str
    start: str


def read_process_states(
    timeout_budget: float = PS_COMMAND_TIMEOUT_SECONDS,
) -> dict[int, ProcessState] | None:
    text = read_process_table("pid=,ppid=,pgid=,stat=,lstart=", timeout_budget)
    if text is None:
        sys.stderr.write(
            f"the process table read timed out after {timeout_budget:g}s; the gate cannot "
            "prove which processes are its own\n"
        )
        return None
    states: dict[int, ProcessState] = {}
    for line in text.splitlines():
        fields = line.split(None, 4)
        if len(fields) != PROCESS_TABLE_FIELD_PARTS:
            continue
        try:
            pid = int(fields[0])
            ppid = int(fields[1])
            pgid = int(fields[2])
        except ValueError:
            continue
        states[pid] = ProcessState(ppid, pgid, fields[3].strip(), fields[4].strip())
    return states


def is_running(state: str) -> bool:
    return not state.startswith(ZOMBIE_STATE_PREFIX)


def descendant_pids(root: int, parent_of: dict[int, int]) -> set[int]:
    children: dict[int, list[int]] = {}
    for pid, ppid in parent_of.items():
        children.setdefault(ppid, []).append(pid)
    found: set[int] = set()
    stack = [root]
    while stack:
        pid = stack.pop()
        if pid in found:
            continue
        found.add(pid)
        stack.extend(children.get(pid, ()))
    return found


def live_descendant_pids(root: int, states: dict[int, ProcessState]) -> set[int]:
    parents = {pid: entry.ppid for pid, entry in states.items()}
    descendants = descendant_pids(root, parents)
    return {
        pid
        for pid, entry in states.items()
        if pid != root and (pid in descendants or entry.pgid == root) and is_running(entry.state)
    }


def record_identities(
    identities: dict[int, str], pids: set[int], states: dict[int, ProcessState]
) -> None:
    for pid in pids:
        entry = states.get(pid)
        if entry is not None:
            identities[pid] = entry.start


def matching_identities(identities: dict[int, str], states: dict[int, ProcessState]) -> set[int]:
    return {
        pid
        for pid, start in identities.items()
        if pid in states and states[pid].start == start and is_running(states[pid].state)
    }


def group_is_ours(root_pid: int, states: dict[int, ProcessState]) -> bool:
    entry = states.get(root_pid)
    return entry is not None and entry.pgid == root_pid and is_running(entry.state)


def read_process_sessions(
    timeout_budget: float = PS_COMMAND_TIMEOUT_SECONDS,
) -> dict[int, int]:
    sessions: dict[int, int] = {}
    for fields in SESSION_ID_FIELDS:
        text = read_process_table(fields, timeout_budget)
        if text is None:
            continue
        for line in text.splitlines():
            parts = line.split()
            if len(parts) != SESSION_FIELD_PARTS:
                continue
            try:
                sessions[int(parts[0])] = int(parts[1])
            except ValueError:
                continue
        if sessions:
            return sessions
    return sessions


def process_cwd(pid: int) -> str | None:
    try:
        return str(Path(f"/proc/{pid}/cwd").readlink())
    except OSError:
        pass
    lsof = shutil.which("lsof")
    if lsof is None:
        return None
    try:
        result = subprocess.run(
            [lsof, "-a", "-p", str(pid), "-d", "cwd", "-F", "n"],
            capture_output=True,
            text=True,
            check=False,
            timeout=PS_COMMAND_TIMEOUT_SECONDS,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    for line in result.stdout.splitlines():
        if line.startswith("n"):
            return line[1:]
    return None


@dataclass(frozen=True)
class StepAudit:
    step_pid: int
    identities: dict[int, str]
    baseline: frozenset[int]
    step_cwd: str


def surviving_processes(
    audit: StepAudit,
    states: dict[int, ProcessState],
    sessions: dict[int, int],
) -> dict[int, str]:
    survivors: dict[int, str] = {}
    for pid in matching_identities(audit.identities, states):
        survivors[pid] = "a descendant the step started"
    parents = {pid: entry.ppid for pid, entry in states.items()}
    step_tree = descendant_pids(audit.step_pid, parents)
    excluded = descendant_pids(os.getpid(), parents) - step_tree - {audit.step_pid}
    for pid, entry in states.items():
        if pid in survivors or pid in excluded or not is_running(entry.state):
            continue
        session = sessions.get(pid)
        if entry.pgid == audit.step_pid:
            survivors[pid] = "a live member of the step's process group"
        elif session == audit.step_pid:
            survivors[pid] = "a live member of the step's session"
        elif session is not None and session in audit.identities:
            survivors[pid] = "a process the step left behind in a session it started"
        elif (
            entry.ppid == ORPHAN_PARENT_PID
            and pid not in audit.baseline
            and process_cwd(pid) == audit.step_cwd
        ):
            survivors[pid] = "a process the step started outside its process group"
    return survivors


class DescendantTracker:
    def __init__(self, root_pid: int) -> None:
        self.root_pid = root_pid
        self.identities: dict[int, str] = {}

    def record(self, states: dict[int, ProcessState]) -> None:
        record_identities(self.identities, live_descendant_pids(self.root_pid, states), states)


class DescendantSampler:
    def __init__(
        self,
        tracker: DescendantTracker,
        interval: float = TIMED_DESCENDANT_SAMPLE_SECONDS,
        remaining: Callable[[], float] | None = None,
    ) -> None:
        self.tracker = tracker
        self.interval = interval
        self.sampled_at = 0.0
        self.remaining = remaining

    def __call__(self) -> None:
        now = time.monotonic()
        if now - self.sampled_at < self.interval:
            return
        self.sampled_at = now
        budget = PROCESS_TABLE_READ_BUDGET_SECONDS
        if self.remaining is not None:
            budget = min(
                max(self.remaining(), PS_COMMAND_TIMEOUT_SECONDS),
                PROCESS_TABLE_READ_BUDGET_SECONDS,
            )
        self.tracker.record(read_process_states(budget) or {})


def gate_root_pid() -> int | None:
    raw = os.environ.get(GATE_ROOT_PID_ENV, "").strip()
    try:
        return int(raw)
    except ValueError:
        return None


class HostContention:
    def __init__(self, root_pid: int | None = None, own_pid: int | None = None) -> None:
        self.root_pid = root_pid
        self.own_pid = own_pid
        self.first_cpu: dict[int, float] = {}
        self.last_cpu: dict[int, float] = {}
        self.parent_of: dict[int, int] = {}

    def sample(self, timeout_budget: float = PROCESS_TABLE_READ_BUDGET_SECONDS) -> None:
        processes = read_process_cpu(timeout_budget)
        if processes is None:
            return
        self.parent_of = {pid: ppid for pid, (ppid, _) in processes.items()}
        for pid, (_, cpu) in processes.items():
            self.first_cpu.setdefault(pid, cpu)
            self.last_cpu[pid] = cpu

    def window_cpu(self, pids: set[int]) -> float:
        return sum(
            max(0.0, self.last_cpu.get(pid, 0.0) - self.first_cpu.get(pid, 0.0)) for pid in pids
        )

    def gate_pids(self, extra_roots: tuple[int, ...] = ()) -> set[int]:
        roots = [root for root in (self.root_pid, *extra_roots) if root is not None]
        pids: set[int] = set()
        for root in roots:
            pids |= descendant_pids(root, self.parent_of)
        return pids

    def own_pids(self) -> set[int]:
        root = self.own_pid if self.own_pid is not None else self.root_pid
        if root is None:
            return set()
        return descendant_pids(root, self.parent_of)

    def owned_pids(self, extra_roots: tuple[int, ...] = ()) -> set[int]:
        if self.own_pid is None:
            return self.gate_pids(extra_roots)
        pids = self.own_pids()
        for root in extra_roots:
            pids |= descendant_pids(root, self.parent_of)
        return pids

    def share(self, elapsed: float, extra_roots: tuple[int, ...] = ()) -> float:
        if elapsed <= 0:
            return 0.0
        total = self.window_cpu(set(self.last_cpu))
        ours = self.window_cpu(self.owned_pids(extra_roots))
        capacity = max(1, os.cpu_count() or 1) * elapsed
        return min(1.0, max(0.0, total - ours) / capacity)


def adjusted_seconds(elapsed: float, share: float) -> float:
    return elapsed * (1.0 - min(1.0, max(0.0, share)))


class ContentionWindow:
    def __init__(self, budget: float, clock: Callable[[], float]) -> None:
        root = gate_root_pid()
        self.contention = HostContention(root if root is not None else os.getpid())
        self.budget = budget
        self.clock = clock
        self.started = clock()
        self.sampled_at = self.started
        self.peak_share = 0.0
        self.deadline = self.started + budget
        self.contention.sample(PS_COMMAND_TIMEOUT_SECONDS)

    def refresh(self) -> None:
        now = self.clock()
        if now - self.sampled_at < CONTENTION_SAMPLE_SECONDS:
            return
        self.sampled_at = now
        remaining = self.deadline - now
        self.contention.sample(
            min(max(remaining, PS_COMMAND_TIMEOUT_SECONDS), PROCESS_TABLE_READ_BUDGET_SECONDS)
        )
        share = self.contention.share(now - self.started)
        self.peak_share = max(self.peak_share, share)
        extended = self.budget / max(1e-6, 1.0 - self.peak_share)
        self.deadline = self.started + min(extended, self.budget * CONTENTION_MAX_EXTENSION_FACTOR)

    def current_deadline(self) -> float:
        self.refresh()
        return self.deadline

    def own(self, pid: int) -> None:
        self.contention.own_pid = pid

    def current_share(self) -> float:
        self.refresh()
        return self.contention.share(self.clock() - self.started)

    def peak_contention_share(self) -> float:
        self.refresh()
        return self.peak_share

    def report(self) -> tuple[float, float]:
        elapsed = self.clock() - self.started
        self.contention.sample(PS_COMMAND_TIMEOUT_SECONDS)
        share = self.contention.share(elapsed)
        return share, adjusted_seconds(elapsed, share)


def process_start_time(pid: int) -> str | None:
    entry = (read_process_states() or {}).get(pid)
    return entry.start if entry is not None else None


def live_gate_pid(pid: int, child_start: str | None, states: dict[int, ProcessState]) -> int | None:
    entry = states.get(pid)
    if entry is None:
        return pid
    if child_start is not None and entry.start != child_start:
        return None
    return pid


def kill_timed_gate_group(
    process: subprocess.Popen[bytes],
    tracker: DescendantTracker | None = None,
    child_start: str | None = None,
) -> None:
    deadline = time.monotonic() + TIMED_TERMINATION_GRACE_SECONDS
    identities = tracker.identities if tracker is not None else {}
    table = read_process_states()
    states = table or {}
    root = live_gate_pid(process.pid, child_start, states)
    if root is not None:
        record_identities(identities, live_descendant_pids(root, states), states)
    for _sweep in range(TIMED_KILL_SWEEP_LIMIT):
        group_killed = False
        root = live_gate_pid(process.pid, child_start, states)
        if (
            root is not None
            and hasattr(os, "killpg")
            and (group_is_ours(root, states) or (table is None and process.poll() is None))
        ):
            try:
                os.killpg(root, signal.SIGKILL)
                group_killed = True
            except (ProcessLookupError, PermissionError):
                pass
        table = read_process_states()
        states = table or {}
        root = live_gate_pid(process.pid, child_start, states)
        alive = live_descendant_pids(root, states) if root is not None else set()
        alive |= matching_identities(identities, states)
        for pid in alive:
            with contextlib.suppress(ProcessLookupError, PermissionError):
                os.kill(pid, signal.SIGKILL)
        record_identities(identities, alive, states)
        with contextlib.suppress(ProcessLookupError):
            process.kill()
        process.poll()
        if not alive and not group_killed:
            break
        if time.monotonic() >= deadline:
            break
        time.sleep(TIMED_GROUP_KILL_POLL_SECONDS)


def terminate_timed_gate(
    process: subprocess.Popen[bytes],
    tracker: DescendantTracker | None = None,
    child_start: str | None = None,
) -> None:
    kill_timed_gate_group(process, tracker, child_start)
    with contextlib.suppress(subprocess.TimeoutExpired):
        process.wait(timeout=TIMED_TERMINATION_GRACE_SECONDS)


def audit_step_survivors(audit: StepAudit, capture_root: Path) -> list[str]:
    states = read_process_states() or {}
    sessions = read_process_sessions()
    survivors = surviving_processes(audit, states, sessions)
    if survivors:
        time.sleep(SURVIVOR_RECHECK_SECONDS)
        states = read_process_states() or {}
        sessions = read_process_sessions()
        survivors = surviving_processes(audit, states, sessions)
    messages = [
        f"process {pid} survived the step: {reason}" for pid, reason in sorted(survivors.items())
    ]
    if capture_root.exists():
        messages.append(f"temporary directory {capture_root} survived the step")
    return messages


@dataclass(frozen=True)
class StepOptions:
    cwd: Path = REPO_ROOT
    env: dict[str, str] | None = None
    capture: bool = True


def run_bounded_step(
    label: str,
    command: Sequence[str],
    budget: float,
    options: StepOptions | None = None,
) -> tuple[int, str]:
    settings = options or StepOptions()
    started = time.monotonic()
    baseline = set(read_process_states() or {})
    capture_root = Path(tempfile.mkdtemp(prefix=TIMED_CAPTURE_PREFIX))
    sink_path = capture_root / TIMED_CAPTURE_FILE_NAME
    try:
        with sink_path.open("w+", encoding="utf-8", errors="replace") as sink:
            try:
                process = subprocess.Popen(
                    list(command),
                    cwd=settings.cwd,
                    env=settings.env,
                    start_new_session=True,
                    stdout=sink if settings.capture else None,
                    stderr=subprocess.STDOUT if settings.capture else None,
                )
            except OSError as error:
                sys.stderr.write(f"FAIL {label}: the command could not run: {error}\n")
                return (BOUNDED_STEP_START_ERROR_EXIT_CODE, str(error))
            child_start = process_start_time(process.pid)
            tracker = DescendantTracker(process.pid)
            try:
                try:
                    process.wait(timeout=budget)
                except subprocess.TimeoutExpired:
                    kill_timed_gate_group(process, tracker, child_start)
                    with contextlib.suppress(subprocess.TimeoutExpired):
                        process.wait(timeout=TIMED_TERMINATION_GRACE_SECONDS)
                    elapsed = time.monotonic() - started
                    sys.stderr.write(
                        f"FAIL {label}: timed out after {elapsed:.2f}s (budget {budget:g}s); "
                        f"{TIMED_BUDGET_GUIDANCE}"
                    )
                    returncode = BOUNDED_STEP_TIMEOUT_EXIT_CODE
                    output = ""
                else:
                    if settings.capture:
                        sink.seek(0)
                        output = sink.read()
                    else:
                        output = ""
                    returncode = process.returncode
            finally:
                kill_timed_gate_group(process, tracker, child_start)
        shutil.rmtree(capture_root, ignore_errors=True)
        survivors = audit_step_survivors(
            StepAudit(
                step_pid=process.pid,
                identities=tracker.identities,
                baseline=frozenset(baseline),
                step_cwd=str(settings.cwd),
            ),
            capture_root,
        )
        for message in survivors:
            sys.stderr.write(f"FAIL {label}: {message}\n")
        if survivors and returncode == 0:
            returncode = BOUNDED_STEP_SURVIVOR_EXIT_CODE
        return (returncode, output)
    finally:
        shutil.rmtree(capture_root, ignore_errors=True)


def unblock_sigterm() -> set[int | signal.Signals] | None:
    if not hasattr(signal, "pthread_sigmask"):
        return None
    return signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGTERM})


def restore_signal_mask(previous: set[int | signal.Signals] | None) -> None:
    if previous is None:
        return
    signal.pthread_sigmask(signal.SIG_SETMASK, previous)


def wait_for_timed_gate(
    process: subprocess.Popen[bytes],
    deadline: Callable[[], float],
    pending: list[int],
    clock: Callable[[], float] = time.monotonic,
    on_poll: Callable[[], None] | None = None,
) -> int | None:
    while True:
        if pending:
            terminate_timed_gate(process)
            raise SystemExit(128 + pending[0])
        remaining = deadline() - clock()
        if remaining <= 0:
            return None
        try:
            return process.wait(timeout=min(remaining, TIMED_POLL_SECONDS))
        except subprocess.TimeoutExpired:
            if on_poll is not None:
                on_poll()
            continue


def timed_overrun_verdict(elapsed: float, budget: float, adjusted: float, label: str) -> bool:
    if elapsed <= budget:
        return False
    if adjusted <= budget:
        sys.stdout.write(
            f"gate {label} crossed the {budget:g}s budget on a contended host "
            f"(contention-adjusted {adjusted:.2f}s within budget)\n"
        )
        return False
    sys.stdout.write(f"gate {label} exceeded the {budget:g}s budget\n")
    return True


def run_timed_attempt(
    label: str,
    budget: float,
    command: list[str],
    clock: Callable[[], float] = time.monotonic,
) -> tuple[bool, bool, int] | None:
    started = clock()
    pending: list[int] = []
    active = True

    def handler(signum: int, _frame: object) -> None:
        nonlocal active
        pending.append(signum)
        if not active:
            raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, handler)
    process: subprocess.Popen[bytes] | None = None
    tracker: DescendantTracker | None = None
    previous_mask: set[int | signal.Signals] | None = None
    window = ContentionWindow(budget, clock)
    try:
        previous_mask = unblock_sigterm()
        try:
            process = subprocess.Popen(command, cwd=REPO_ROOT, start_new_session=True)
        except OSError as error:
            sys.stderr.write(f"gate {label} could not start {command[0]!r}: {error}\n")
            return None
        child_start = process_start_time(process.pid)
        tracker = DescendantTracker(process.pid)
        window.own(process.pid)
        sampler = DescendantSampler(tracker, remaining=lambda: window.deadline - time.monotonic())

        try:
            returncode = wait_for_timed_gate(
                process, window.current_deadline, pending, clock, sampler
            )
        except KeyboardInterrupt:
            terminate_timed_gate(process, tracker, child_start)
            raise
        if returncode is None:
            finished = process.poll()
            if finished is None:
                terminate_timed_gate(process, tracker, child_start)
                sys.stdout.write(
                    f"gate {label} exceeded the {budget:g}s budget and was terminated\n"
                )
                return True, True, 1
            returncode = finished
        elapsed = clock() - started
        share, adjusted = window.report()
        sys.stdout.write(
            f"gate {label} took {elapsed:.2f}s (exit {returncode}); contention share "
            f"{share:.2f}, recorded {adjusted:.2f}s\n"
        )
        if returncode != 0:
            sys.stderr.write(
                f"gate {label} failed with exit {returncode}: fix the code or the check it runs, "
                "never the gate (docs/ralph-workflow-policy/gate-script-policy.md Failure output)\n"
            )
            return False, False, returncode
        if timed_overrun_verdict(elapsed, budget, adjusted, label):
            return True, False, returncode
        return False, False, returncode
    finally:
        active = False
        if process is not None:
            terminate_timed_gate(process, tracker)
        restore_signal_mask(previous_mask)


def sample_contention(path: Path) -> int:
    contention = HostContention(gate_root_pid())
    contention.sample()
    started = time.monotonic()
    stopping = False

    def handler(_signum: int, _frame: object) -> None:
        nonlocal stopping
        stopping = True

    signal.signal(signal.SIGTERM, handler)
    signal.signal(signal.SIGINT, handler)
    while not stopping:
        time.sleep(CONTENTION_SAMPLE_SECONDS)
        contention.sample()
    elapsed = time.monotonic() - started
    total = contention.window_cpu(set(contention.last_cpu))
    ours = contention.window_cpu(contention.gate_pids())
    capacity = max(1, os.cpu_count() or 1) * max(elapsed, 1e-6)
    share = min(1.0, max(0.0, total - ours) / capacity)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps({"share": share, "elapsed": elapsed, "root_pid": contention.root_pid}),
        encoding="utf-8",
    )
    return 0


def check_contention(path: Path, elapsed: float, budget: float) -> int:
    if not path.exists():
        sys.stderr.write(
            f"verify could not read the contention record at {path}: the lane's time check "
            "has no measurement to judge\n"
        )
        return 1
    try:
        record = json.loads(path.read_text(encoding="utf-8"))
        share = float(record["share"])
    except (OSError, ValueError, KeyError, TypeError) as error:
        sys.stderr.write(f"verify could not read the contention record at {path}: {error}\n")
        return 1
    adjusted = adjusted_seconds(elapsed, share)
    sys.stdout.write(
        f"verify contention share {share:.2f}, wall {elapsed:.0f}s "
        f"(adjusted {adjusted:.0f}s) of {budget:g}s fixed budget\n"
    )
    if adjusted <= budget:
        return 0
    sys.stdout.write(f"verify exceeded the {budget:g}s enforced limit\n")
    return 1


def host_contention_share(window_seconds: float = CONTENTION_SAMPLE_SECONDS) -> float:
    root = gate_root_pid()
    contention = HostContention(root if root is not None else os.getpid())
    contention.sample()
    time.sleep(window_seconds)
    contention.sample()
    return contention.share(window_seconds)


def run_contention(argv: Sequence[str]) -> int:
    if len(argv) >= CONTENTION_SAMPLE_ARGS and argv[1] == "sample":
        return sample_contention(Path(argv[2]))
    if len(argv) >= CONTENTION_CHECK_ARGS and argv[1] == "check":
        return check_contention(Path(argv[2]), float(argv[3]), float(argv[4]))
    sys.stderr.write(
        "usage: verify.py contention sample <path> | verify.py contention check <path> "
        "<elapsed-seconds> <budget-seconds>\n"
    )
    return 2


def run_once_attempt(label: str, budget: float, command: Sequence[str]) -> int:
    started = time.monotonic()
    window = ContentionWindow(budget, time.monotonic)
    process = subprocess.Popen(command, cwd=REPO_ROOT, start_new_session=True)
    window.own(process.pid)
    child_start = process_start_time(process.pid)
    tracker = DescendantTracker(process.pid)
    sampler = DescendantSampler(tracker, remaining=lambda: window.deadline - time.monotonic())

    try:
        returncode = wait_for_timed_gate(
            process, window.current_deadline, [], time.monotonic, sampler
        )
        if returncode is None:
            finished = process.poll()
            if finished is None:
                kill_timed_gate_group(process, None, child_start)
                with contextlib.suppress(subprocess.TimeoutExpired):
                    process.wait(timeout=TIMED_TERMINATION_GRACE_SECONDS)
                sys.stderr.write(
                    f"gate {label} exceeded its {budget:g}s runner limit "
                    f"(host share {window.peak_share:.2f}) and was "
                    "terminated; a hung or crash-looping step is a defect to repair, never a "
                    "budget to raise (docs/ralph-workflow-policy/testing-policy.md rule 8; "
                    "docs/ralph-workflow-policy/gate-script-policy.md Failure output)\n"
                )
                return DOTNET_SUITE_TIMEOUT_EXIT_CODE
            returncode = finished
        elapsed = time.monotonic() - started
        share, adjusted = window.report()
        sys.stdout.write(
            f"gate {label} took {elapsed:.2f}s (exit {returncode}); contention share "
            f"{share:.2f}, recorded {adjusted:.2f}s\n"
        )
        if returncode != 0:
            sys.stderr.write(
                f"gate {label} failed with exit {returncode}: fix the code or the check it runs, "
                "never the gate (docs/ralph-workflow-policy/gate-script-policy.md Failure output)\n"
            )
        return returncode
    finally:
        kill_timed_gate_group(process, tracker, child_start)


def run_once(argv: Sequence[str]) -> int:
    if len(argv) < RUN_ONCE_COMMAND_MIN_ARGS:
        sys.stderr.write("usage: verify.py run-once <label> <budget-seconds> <command...>\n")
        return 2
    return run_once_attempt(argv[1], float(argv[2]), argv[3:])


def run_timed(argv: Sequence[str], clock: Callable[[], float] = time.monotonic) -> int:
    if len(argv) < TIMED_COMMAND_MIN_ARGS:
        sys.stderr.write("usage: verify.py timed <label> <budget-seconds> <command...>\n")
        return 2
    label = argv[1]
    budget = float(argv[2])
    command = list(argv[3:])
    for attempt in (1, TIMED_RE_RUN_ATTEMPT):
        outcome = run_timed_attempt(label, budget, command, clock)
        if outcome is None:
            return 1
        overran, killed, returncode = outcome
        if not overran:
            if returncode != 0:
                return returncode
            if attempt == TIMED_RE_RUN_ATTEMPT:
                sys.stdout.write(f"gate {label} passed on the re-run\n")
            return 0
        if attempt == 1:
            sys.stdout.write(f"gate {label} is re-run once with the same {budget:g}s budget\n")
            continue
        if killed:
            sys.stderr.write(TIMED_BUDGET_GUIDANCE)
        return 1
    return 1
