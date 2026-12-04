from __future__ import annotations

import ctypes
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    from collections.abc import Sequence

REPO_ROOT = Path(__file__).resolve().parent.parent
SCRIPT_PATH = Path(__file__).resolve()
LANE_DIR = REPO_ROOT / "target" / "net-lane"
REPORT_PATH = LANE_DIR / "report.json"
RUNTIME_LIBRARY = Path(
    os.environ.get(
        "UNITAS_RUNTIME_LIBRARY",
        str(REPO_ROOT / "target" / "debug" / "libunitas_runtime.dylib"),
    )
)
FIXTURE_ROOT = REPO_ROOT / "fixtures" / "net-fixture"
SCENARIO_PATH = FIXTURE_ROOT / "Scenarios" / "net-session.json"
FIXTURE_SCRIPT = FIXTURE_ROOT / "Assets" / "Scripts" / "NetSessionFixture.cs"
FIXTURE_PROJECT = FIXTURE_ROOT / "NetFixture.csproj"
FIXTURE_BUILD_CONFIGURATION = "Release"
FIXTURE_BUILD_ATTEMPTS = 3
BUILD_LOCK_MARKERS = (
    "being used by another process",
    "MSB3021",
    "MSB3243",
    "text file busy",
)
DEVELOPMENT_BUILD_ENVIRONMENT_VARIABLE = "UNITAS_DEVELOPMENT_BUILD"
FIXTURE_REQUIRED_FILES = (
    "ProjectSettings/ProjectSettings.asset",
    "ProjectSettings/ProjectVersion.txt",
    "Packages/manifest.json",
    "Assets/Scenes/NetHost.unity",
    "Assets/Scenes/NetClient.unity",
    "Assets/Scripts/NetSessionFixture.cs",
    "Scenarios/net-session.json",
)
BRIDGE_TESTS_PROJECT = REPO_ROOT / "bridge" / "Unitas.Bridge.Tests" / "Unitas.Bridge.Tests.csproj"
BRIDGE_TESTS_ASSEMBLY = (
    REPO_ROOT
    / "bridge"
    / "Unitas.Bridge.Tests"
    / "bin"
    / "Release"
    / "net8.0"
    / "Unitas.Bridge.Tests.dll"
)
BRIDGE_TESTS_SUITE = "NetworkTests.Run"
BRIDGE_SOURCE_DIRS = ("Unitas.Bridge", "Unitas.Bridge.Tests", "UnityEngine")
CSHARP_BUILD_ATTEMPTS = 3
CSHARP_BUILD_CONFIGURATION = "Release"
CSHARP_BUILD_RETRY_SECONDS = 3.0
CSHARP_SUITE_TIMEOUT_SECONDS = 120.0
CSHARP_TAIL_LINES = 40
CSHARP_SURFACE_DIR = REPO_ROOT / "bridge" / "UnityEngine"
CSHARP_SURFACE_FILES = (
    "NetworkManager.cs",
    "NetworkObject.cs",
    "NetworkVariable.cs",
    "NetworkBehaviour.cs",
)
CSHARP_API_NAMES = (
    "StartHost",
    "StartServer",
    "StartClient",
    "Shutdown",
    "NetworkObject",
    "NetworkVariable",
    "NetworkBehaviour",
)
POLICY_CITATION = "docs/ralph-workflow-policy/verification-policy.md § Gate lanes"
LANE_BUDGET_SECONDS = 180.0
PARTICIPANT_TIMEOUT_SECONDS = 120.0
READY_TIMEOUT_SECONDS = 45.0
POLL_INTERVAL_SECONDS = 0.005
FRAME_DELTA_SECONDS = POLL_INTERVAL_SECONDS
NETWORK_ID_PROBE_LIMIT = 64
VALUE_FORMAT = "<i"
VALUE_SIZE = 4
RECORD_KIND_OFFSET = 0
RECORD_LENGTH_OFFSET = 4
RECORD_FIRST_OFFSET = 8
RECORD_SECOND_OFFSET = 16
RECORD_PAYLOAD_OFFSET = 24
RECORD_PAYLOAD_BYTES = 65536
RECORD_BYTES = RECORD_PAYLOAD_OFFSET + RECORD_PAYLOAD_BYTES
DELAY_FRACTION = 0.7
MINIMUM_DUPLICATE_DELIVERIES = 2
SIMULATOR_ALTERATION_EVENT_KIND = 8
LOOPBACK_HOST = "127.0.0.1"
NET_SIGNATURES: dict[str, tuple[list[Any], Any]] = {
    "unitas_runtime_new": ([], ctypes.c_uint64),
    "unitas_runtime_destroy": ([ctypes.c_uint64], ctypes.c_int32),
    "unitas_runtime_path_buffer": ([ctypes.c_uint64, ctypes.c_uint64], ctypes.c_size_t),
    "unitas_runtime_net_start_host": (
        [ctypes.c_uint64, ctypes.c_uint32, ctypes.c_uint32],
        ctypes.c_int32,
    ),
    "unitas_runtime_net_start_client": ([ctypes.c_uint64, ctypes.c_uint32], ctypes.c_int32),
    "unitas_runtime_net_shutdown": ([ctypes.c_uint64], ctypes.c_int32),
    "unitas_runtime_net_spawn": (
        [ctypes.c_uint64, ctypes.c_uint64, ctypes.c_uint64],
        ctypes.c_int64,
    ),
    "unitas_runtime_net_set_variable": (
        [ctypes.c_uint64, ctypes.c_uint64, ctypes.c_uint32, ctypes.c_uint64, ctypes.c_uint32],
        ctypes.c_int32,
    ),
    "unitas_runtime_net_get_variable": (
        [ctypes.c_uint64, ctypes.c_uint64, ctypes.c_uint32, ctypes.c_uint64, ctypes.c_uint64],
        ctypes.c_int32,
    ),
    "unitas_runtime_net_set_sim_profile": (
        [ctypes.c_uint64, ctypes.c_uint64, ctypes.c_uint64, ctypes.c_float, ctypes.c_float],
        ctypes.c_int32,
    ),
    "unitas_runtime_net_poll_event": (
        [
            ctypes.c_uint64,
            ctypes.c_uint64,
            ctypes.c_uint64,
            ctypes.c_uint64,
            ctypes.c_uint64,
            ctypes.c_uint64,
        ],
        ctypes.c_int32,
    ),
    "unitas_runtime_tick": ([ctypes.c_uint64, ctypes.c_double], ctypes.c_int32),
    "unitas_runtime_net_local_client_id": ([ctypes.c_uint64], ctypes.c_uint64),
}


class LaneError(Exception):
    pass


@dataclass
class Participant:
    role: str
    port: int
    scenario_path: Path
    library_path: Path
    result_path: Path
    ready_path: Path
    peer_ready_path: Path


class NetLibrary:
    def __init__(self, path: Path) -> None:
        if not path.is_file():
            message = (
                f"the engine runtime library {path} is missing; build it with "
                "`make runtime-build` before the net lane"
            )
            raise LaneError(message)
        self._library = ctypes.CDLL(str(path))
        self._handle = self._call("unitas_runtime_new")
        if self._handle == 0:
            message = "the engine runtime could not be created for the net lane"
            raise LaneError(message)
        self._buffer = self._call("unitas_runtime_path_buffer", self._handle, RECORD_BYTES)
        if self._buffer == 0:
            message = "the engine runtime did not hand the net lane a runtime buffer"
            raise LaneError(message)

    def _call(self, name: str, *args: object) -> int:
        try:
            symbol = getattr(self._library, name)
        except AttributeError as error:
            message = (
                f"the engine runtime library does not export {name}; the frozen net "
                "ABI is not built yet"
            )
            raise LaneError(message) from error
        argtypes, restype = NET_SIGNATURES[name]
        symbol.argtypes = argtypes
        symbol.restype = restype
        return int(symbol(*args))

    def _slot(self, offset: int) -> int:
        return self._buffer + offset

    def _read(self, offset: int, size: int) -> bytes:
        return ctypes.string_at(self._slot(offset), size)

    def close(self) -> None:
        self._call("unitas_runtime_destroy", self._handle)

    def start_host(self, port: int, max_clients: int) -> None:
        status = self._call("unitas_runtime_net_start_host", self._handle, port, max_clients)
        if status != 0:
            message = f"the host could not bind the loopback port {port} (status {status})"
            raise LaneError(message)

    def start_client(self, port: int) -> None:
        status = self._call("unitas_runtime_net_start_client", self._handle, port)
        if status != 0:
            message = f"the client could not connect to the loopback port {port} (status {status})"
            raise LaneError(message)

    def shutdown(self) -> None:
        self._call("unitas_runtime_net_shutdown", self._handle)

    def local_client_id(self) -> int:
        return self._call("unitas_runtime_net_local_client_id", self._handle)

    def spawn(self, prefab_id: int, owner_client_id: int) -> int:
        return self._call("unitas_runtime_net_spawn", self._handle, prefab_id, owner_client_id)

    def set_variable(self, network_id: int, var_id: int, payload: bytes) -> None:
        address = self._slot(RECORD_PAYLOAD_OFFSET)
        ctypes.memmove(address, payload, len(payload))
        status = self._call(
            "unitas_runtime_net_set_variable",
            self._handle,
            network_id,
            var_id,
            address,
            len(payload),
        )
        if status != 0:
            message = f"the host could not set the variable {var_id} (status {status})"
            raise LaneError(message)

    def read_variable(self, network_id: int, var_id: int) -> bytes | None:
        address = self._slot(RECORD_PAYLOAD_OFFSET)
        length_slot = self._slot(RECORD_LENGTH_OFFSET)
        status = self._call(
            "unitas_runtime_net_get_variable",
            self._handle,
            network_id,
            var_id,
            address,
            length_slot,
        )
        if status != 0:
            return None
        length = int.from_bytes(self._read(RECORD_LENGTH_OFFSET, 4), "little")
        if length == 0:
            return None
        return self._read(RECORD_PAYLOAD_OFFSET, length)

    def set_sim_profile(
        self,
        delay_ms: int,
        jitter_ms: int,
        loss_rate: float,
        duplication_rate: float,
    ) -> None:
        status = self._call(
            "unitas_runtime_net_set_sim_profile",
            self._handle,
            delay_ms,
            jitter_ms,
            loss_rate,
            duplication_rate,
        )
        if status != 0:
            message = f"the host could not apply the simulator profile (status {status})"
            raise LaneError(message)

    def tick(self, delta_seconds: float) -> None:
        status = self._call("unitas_runtime_tick", self._handle, delta_seconds)
        if status != 0:
            message = f"the runtime frame did not advance (status {status})"
            raise LaneError(message)

    def drain_events(self) -> list[dict[str, Any]]:
        events: list[dict[str, Any]] = []
        for _ in range(RECORD_PAYLOAD_BYTES):
            status = self._call(
                "unitas_runtime_net_poll_event",
                self._handle,
                self._slot(RECORD_KIND_OFFSET),
                self._slot(RECORD_FIRST_OFFSET),
                self._slot(RECORD_SECOND_OFFSET),
                self._slot(RECORD_PAYLOAD_OFFSET),
                self._slot(RECORD_LENGTH_OFFSET),
            )
            if status <= 0:
                break
            length = int.from_bytes(self._read(RECORD_LENGTH_OFFSET, 4), "little")
            events.append(
                {
                    "kind": int.from_bytes(self._read(RECORD_KIND_OFFSET, 4), "little"),
                    "a": int.from_bytes(self._read(RECORD_FIRST_OFFSET, 8), "little"),
                    "b": int.from_bytes(self._read(RECORD_SECOND_OFFSET, 8), "little"),
                    "payload": self._read(RECORD_PAYLOAD_OFFSET, length).hex(),
                }
            )
        return events


def emit(line: str) -> None:
    sys.stdout.write(line + "\n")


def load_scenario(path: Path) -> dict[str, Any]:
    if not path.is_file():
        message = f"the net fixture scenario {path} is missing"
        raise LaneError(message)
    scenario: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    return scenario


def value_bytes(value: int) -> bytes:
    return struct.pack(VALUE_FORMAT, value)


def value_number(payload: bytes) -> int | None:
    if len(payload) != VALUE_SIZE:
        return None
    return int(struct.unpack(VALUE_FORMAT, payload)[0])


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.bind((LOOPBACK_HOST, 0))
        return int(probe.getsockname()[1])


def wait_for_ready(path: Path, process: subprocess.Popen[str], timeout: float) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if path.is_file():
            return True
        if process.poll() is not None:
            return False
        time.sleep(POLL_INTERVAL_SECONDS)
    return False


def pump(library: NetLibrary, seconds: float) -> None:
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        library.tick(FRAME_DELTA_SECONDS)
        time.sleep(POLL_INTERVAL_SECONDS)


class ClientObserver:
    def __init__(self, library: NetLibrary, variables: list[dict[str, Any]]) -> None:
        self._library = library
        self._values = {
            int(entry["var_id"]): value_bytes(int(entry["value"])) for entry in variables
        }
        self._network_id: int | None = None
        self.observations: dict[int, dict[str, Any]] = {}
        self.events: list[dict[str, Any]] = []

    def poll(self) -> None:
        self._library.tick(FRAME_DELTA_SECONDS)
        self.events.extend(self._library.drain_events())
        for var_id in self._values:
            if var_id in self.observations:
                continue
            found = self._read(var_id)
            if found is None:
                continue
            network_id, payload = found
            self._network_id = network_id
            self.observations[var_id] = {
                "var_id": var_id,
                "network_id": network_id,
                "value": value_number(payload),
                "payload": payload.hex(),
                "observed_at": time.time(),
            }

    def _read(self, var_id: int) -> tuple[int, bytes] | None:
        if self._network_id is not None:
            payload = self._library.read_variable(self._network_id, var_id)
            if payload:
                return self._network_id, payload
            return None
        for network_id in range(1, NETWORK_ID_PROBE_LIMIT + 1):
            payload = self._library.read_variable(network_id, var_id)
            if payload:
                return network_id, payload
        return None

    def deliveries(self, var_id: int) -> int:
        expected = self._values[var_id].hex()
        count = 0
        for event in self.events:
            payload_match = event["payload"] == expected
            id_match = (
                self._network_id is not None
                and event["a"] == self._network_id
                and event["b"] == var_id
            )
            if payload_match or id_match:
                count += 1
        return count


def simulator_phase(scenario: dict[str, Any], var_id: int) -> dict[str, Any] | None:
    for phase in scenario["simulator"]["phases"]:
        if int(phase["var_id"]) == var_id:
            found: dict[str, Any] = phase
            return found
    return None


def variable_value(scenario: dict[str, Any], var_id: int) -> int:
    for variable in scenario["variables"]:
        if int(variable["var_id"]) == var_id:
            return int(variable["value"])
    return 0


def wait_for_peer(participant: Participant, library: NetLibrary, timings: dict[str, Any]) -> None:
    deadline = time.monotonic() + READY_TIMEOUT_SECONDS
    while time.monotonic() < deadline:
        if participant.peer_ready_path.is_file():
            break
        library.tick(FRAME_DELTA_SECONDS)
        time.sleep(POLL_INTERVAL_SECONDS)
    pump(library, float(timings["settle_seconds"]))


def run_host(participant: Participant) -> dict[str, Any]:
    scenario = load_scenario(participant.scenario_path)
    timings = scenario["timings"]
    library = NetLibrary(participant.library_path)
    library.start_host(participant.port, int(scenario["max_clients"]))
    participant.ready_path.write_text("ready\n", encoding="utf-8")
    wait_for_peer(participant, library, timings)
    network_id = library.spawn(int(scenario["prefab_id"]), int(scenario["owner_client_id"]))
    observations: list[dict[str, Any]] = []
    for variable in scenario["variables"]:
        var_id = int(variable["var_id"])
        value = int(variable["value"])
        phase = simulator_phase(scenario, var_id)
        if phase is not None:
            library.set_sim_profile(
                int(phase["delay_ms"]),
                int(phase["jitter_ms"]),
                float(phase["loss_rate"]),
                float(phase["duplication_rate"]),
            )
        set_at = time.time()
        library.set_variable(network_id, var_id, value_bytes(value))
        observations.append(
            {
                "var_id": var_id,
                "value": value,
                "phase": str(variable["phase"]),
                "set_at": set_at,
            }
        )
        emit(f"host set variable {var_id}={value} in phase {variable['phase']}")
        pump(library, float(timings["phase_gap_seconds"]))
    events = library.drain_events()
    client_id = library.local_client_id()
    library.shutdown()
    library.close()
    return {
        "role": "host",
        "port": participant.port,
        "network_id": network_id,
        "prefab_id": int(scenario["prefab_id"]),
        "local_client_id": client_id,
        "observations": observations,
        "events": events,
    }


def run_client(participant: Participant) -> dict[str, Any]:
    scenario = load_scenario(participant.scenario_path)
    timings = scenario["timings"]
    variables = list(scenario["variables"])
    library = NetLibrary(participant.library_path)
    library.start_client(participant.port)
    participant.ready_path.write_text("ready\n", encoding="utf-8")
    observer = ClientObserver(library, variables)
    expected = [int(entry["var_id"]) for entry in variables if entry["phase"] != "dropped"]
    deadline = time.monotonic() + float(timings["observation_timeout_seconds"])
    while time.monotonic() < deadline:
        observer.poll()
        if all(var_id in observer.observations for var_id in expected):
            last = max(observer.observations[var_id]["observed_at"] for var_id in expected)
            if time.time() - float(last) >= float(timings["loss_window_seconds"]):
                break
        time.sleep(POLL_INTERVAL_SECONDS)
    deliveries = {str(var_id): observer.deliveries(var_id) for var_id in observer.observations}
    observations = [observer.observations[var_id] for var_id in sorted(observer.observations)]
    for observation in observations:
        emit(
            f"client observed variable {observation['var_id']}={observation['value']} "
            f"on network object {observation['network_id']}"
        )
    local_client_id = library.local_client_id()
    library.shutdown()
    library.close()
    return {
        "role": "client",
        "port": participant.port,
        "local_client_id": local_client_id,
        "observations": observations,
        "deliveries": deliveries,
        "events": observer.events,
    }


def parse_participant_options(args: list[str]) -> dict[str, str]:
    options: dict[str, str] = {}
    index = 0
    while index < len(args):
        name = args[index]
        if not name.startswith("--") or index + 1 >= len(args):
            message = f"the participant option {name!r} needs a value"
            raise LaneError(message)
        options[name[2:]] = args[index + 1]
        index += 2
    return options


def participant_from_options(role: str, options: dict[str, str]) -> Participant:
    return Participant(
        role=role,
        port=int(options["port"]),
        scenario_path=Path(options["scenario"]),
        library_path=Path(options["library"]),
        result_path=Path(options["result"]),
        ready_path=Path(options["ready"]),
        peer_ready_path=Path(options["peer-ready"]),
    )


def run_participant_command(args: list[str]) -> int:
    try:
        participant = participant_from_options(args[0], parse_participant_options(args[1:]))
        result = run_host(participant) if participant.role == "host" else run_client(participant)
    except LaneError as error:
        sys.stderr.write(f"FAIL verify-net participant: {error}\n")
        return 1
    participant.result_path.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    return 0


def inspect_fixture() -> dict[str, Any]:
    missing = [name for name in FIXTURE_REQUIRED_FILES if not (FIXTURE_ROOT / name).is_file()]
    ok = not missing
    detail = (
        f"the net fixture project {FIXTURE_ROOT.relative_to(REPO_ROOT)} carries "
        f"{len(FIXTURE_REQUIRED_FILES)} required files"
        if ok
        else f"the net fixture project lacks {', '.join(missing)}"
    )
    return {"ok": ok, "detail": detail}


def inspect_csharp_surface() -> dict[str, Any]:
    missing = [name for name in CSHARP_SURFACE_FILES if not (CSHARP_SURFACE_DIR / name).is_file()]
    sources = {
        name: (CSHARP_SURFACE_DIR / name).read_text(encoding="utf-8")
        for name in CSHARP_SURFACE_FILES
        if (CSHARP_SURFACE_DIR / name).is_file()
    }
    absent = [api for api in CSHARP_API_NAMES if not any(api in text for text in sources.values())]
    ok = not missing and not absent
    detail = (
        f"the C# network surface declares {', '.join(CSHARP_API_NAMES)}"
        if ok
        else f"the C# network surface lacks {', '.join(missing + absent)}"
    )
    return {
        "ok": ok,
        "detail": detail,
        "files": [f"bridge/UnityEngine/{name}" for name in CSHARP_SURFACE_FILES],
        "api": list(CSHARP_API_NAMES),
    }


def dotnet_executable() -> str:
    return shutil.which("dotnet") or "dotnet"


def build_locked(output: str) -> bool:
    return any(marker in output for marker in BUILD_LOCK_MARKERS)


def compile_errors(output: str) -> str:
    prefix = f"{REPO_ROOT}/"
    errors: list[str] = []
    for line in output.splitlines():
        if ": error " not in line:
            continue
        entry = line.strip().replace(prefix, "")
        if entry not in errors:
            errors.append(entry)
    if errors:
        return " | ".join(errors[:3])
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    return lines[-1] if lines else "the build produced no output"


def compile_fixture_script() -> dict[str, Any]:
    if not FIXTURE_PROJECT.is_file():
        relative = FIXTURE_PROJECT.relative_to(REPO_ROOT)
        return {
            "ok": False,
            "detail": f"the net fixture project {relative} is missing",
        }
    command = [
        dotnet_executable(),
        "build",
        str(FIXTURE_PROJECT),
        "--configuration",
        FIXTURE_BUILD_CONFIGURATION,
        "--nologo",
    ]
    output = ""
    for _attempt in range(FIXTURE_BUILD_ATTEMPTS):
        completed = subprocess.run(
            command,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        output = completed.stdout + completed.stderr
        if completed.returncode == 0:
            return {
                "ok": True,
                "detail": "the net fixture script compiles against the UnityEngine C# surface",
            }
        if not build_locked(output):
            break
    return {
        "ok": False,
        "detail": f"the net fixture script does not compile: {compile_errors(output)}",
    }


def csharp_sources() -> list[Path]:
    sources: list[Path] = []
    for name in BRIDGE_SOURCE_DIRS:
        for source in (REPO_ROOT / "bridge" / name).rglob("*.cs"):
            if "obj" in source.parts or "bin" in source.parts:
                continue
            sources.append(source)
    return sources


def csharp_assembly_stale() -> bool:
    if not BRIDGE_TESTS_ASSEMBLY.is_file():
        return True
    built = BRIDGE_TESTS_ASSEMBLY.stat().st_mtime
    return any(source.stat().st_mtime > built for source in csharp_sources())


def build_csharp_assembly() -> dict[str, Any]:
    command = [
        dotnet_executable(),
        "build",
        str(BRIDGE_TESTS_PROJECT),
        "--configuration",
        CSHARP_BUILD_CONFIGURATION,
        "--nologo",
    ]
    rendered = " ".join(command)
    if not csharp_assembly_stale():
        return {
            "ok": True,
            "built": False,
            "command": rendered,
            "detail": "the managed bridge test assembly is up to date",
            "output_tail": [],
        }
    output = ""
    for attempt in range(CSHARP_BUILD_ATTEMPTS):
        completed = subprocess.run(
            command,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        output = completed.stdout + completed.stderr
        if completed.returncode == 0:
            return {
                "ok": True,
                "built": True,
                "command": rendered,
                "detail": "the managed bridge test assembly builds",
                "output_tail": output.splitlines()[-CSHARP_TAIL_LINES:],
            }
        if attempt + 1 < CSHARP_BUILD_ATTEMPTS:
            time.sleep(CSHARP_BUILD_RETRY_SECONDS)
    return {
        "ok": False,
        "built": False,
        "command": rendered,
        "detail": f"the managed bridge test assembly does not build: {compile_errors(output)}",
        "output_tail": output.splitlines()[-CSHARP_TAIL_LINES:],
    }


def suite_lines(lines: list[str]) -> list[str]:
    begin = next((index for index, line in enumerate(lines) if line.startswith("SUITE BEGIN:")), -1)
    end = next((index for index, line in enumerate(lines) if line.startswith("SUITE END:")), -1)
    if begin < 0 or end < begin:
        return lines
    return lines[begin + 1 : end]


def run_csharp_suite() -> dict[str, Any]:
    command = [dotnet_executable(), str(BRIDGE_TESTS_ASSEMBLY), BRIDGE_TESTS_SUITE]
    environment = dict(os.environ)
    environment["UNITAS_RUNTIME_LIBRARY"] = str(RUNTIME_LIBRARY)
    environment.setdefault(DEVELOPMENT_BUILD_ENVIRONMENT_VARIABLE, "1")
    try:
        completed = subprocess.run(
            command,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
            timeout=CSHARP_SUITE_TIMEOUT_SECONDS,
            env=environment,
        )
    except subprocess.TimeoutExpired as error:
        partial = error.stdout if isinstance(error.stdout, str) else ""
        lines = partial.splitlines()
        return {
            "command": " ".join(command),
            "exit_code": None,
            "timed_out": True,
            "passed": [],
            "failed": [line for line in lines if line.startswith("FAIL: ")],
            "output_tail": lines[-CSHARP_TAIL_LINES:],
        }
    lines = (completed.stdout + completed.stderr).splitlines()
    checks = suite_lines(lines)
    return {
        "command": " ".join(command),
        "exit_code": completed.returncode,
        "timed_out": False,
        "passed": [line for line in checks if line.startswith("PASS: ")],
        "failed": [line for line in lines if line.startswith("FAIL: ")],
        "output_tail": lines[-CSHARP_TAIL_LINES:],
    }


def csharp_scenario() -> dict[str, Any]:
    build = build_csharp_assembly()
    scenario: dict[str, Any] = {
        "assembly": str(BRIDGE_TESTS_ASSEMBLY.relative_to(REPO_ROOT)),
        "library": str(RUNTIME_LIBRARY),
        "build": build,
        "command": build["command"],
        "exit_code": None,
        "timed_out": False,
        "passed": [],
        "failed": [],
        "output_tail": build["output_tail"],
    }
    if build["ok"]:
        run = run_csharp_suite()
        scenario["command"] = run["command"]
        scenario["exit_code"] = run["exit_code"]
        scenario["timed_out"] = run["timed_out"]
        scenario["passed"] = run["passed"]
        scenario["failed"] = run["failed"]
        scenario["output_tail"] = run["output_tail"]
    return scenario


def csharp_scenario_check(scenario: dict[str, Any]) -> dict[str, Any]:
    build = scenario["build"]
    if not build["ok"]:
        return check("csharp-network-suite", str(build["detail"]), ok=False)
    failed = list(scenario["failed"])
    if scenario["timed_out"]:
        return check(
            "csharp-network-suite",
            "the managed C# network suite timed out inside the lane budget",
            ok=False,
        )
    if failed:
        return check(
            "csharp-network-suite",
            "the managed C# network suite failed: " + "; ".join(failed),
            ok=False,
        )
    if scenario["exit_code"] != 0:
        return check(
            "csharp-network-suite",
            f"the managed C# network suite exited with status {scenario['exit_code']}",
            ok=False,
        )
    if not scenario["passed"]:
        return check(
            "csharp-network-suite",
            "the managed C# network suite reported no checks",
            ok=False,
        )
    return check(
        "csharp-network-suite",
        f"the managed C# network suite passed {len(scenario['passed'])} checks",
        ok=True,
    )


def check(name: str, detail: str, *, ok: bool) -> dict[str, Any]:
    return {"name": name, "ok": ok, "detail": detail}


def spawn_participant(participant: Participant, log_path: Path) -> subprocess.Popen[str]:
    command = [
        sys.executable,
        str(SCRIPT_PATH),
        "--participant",
        participant.role,
        "--port",
        str(participant.port),
        "--scenario",
        str(participant.scenario_path),
        "--library",
        str(participant.library_path),
        "--result",
        str(participant.result_path),
        "--ready",
        str(participant.ready_path),
        "--peer-ready",
        str(participant.peer_ready_path),
    ]
    log = log_path.open("w", encoding="utf-8")
    environment = dict(os.environ)
    environment.setdefault(DEVELOPMENT_BUILD_ENVIRONMENT_VARIABLE, "1")
    return subprocess.Popen(
        command,
        stdout=log,
        stderr=subprocess.STDOUT,
        text=True,
        env=environment,
    )


def stop_participants(processes: list[subprocess.Popen[str]]) -> None:
    for process in processes:
        if process.poll() is None:
            process.kill()
            process.wait(timeout=PARTICIPANT_TIMEOUT_SECONDS)


def read_result(path: Path, log_path: Path) -> dict[str, Any]:
    if not path.is_file():
        message = f"the participant {path.name} wrote no result: {log_tail(log_path)}"
        raise LaneError(message)
    result: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    return result


def read_log(path: Path) -> list[str]:
    if not path.is_file():
        return []
    return [line for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def log_tail(path: Path, lines: int = 5) -> str:
    entries = read_log(path)
    if not entries:
        return "the participant wrote no log output"
    return " | ".join(entries[-lines:])


def participant_status(process: subprocess.Popen[str]) -> str:
    status = process.poll()
    if status is None:
        return "still running"
    if status < 0:
        return f"killed by signal {-status}"
    return f"exited with status {status}"


def engine_simulator_lines(logs: list[str]) -> list[str]:
    return [line for line in logs if "sim" in line.lower()]


def engine_alteration_tags(participant: dict[str, Any]) -> list[str]:
    tags: list[str] = []
    for event in participant.get("events", []):
        if int(event["kind"]) != SIMULATOR_ALTERATION_EVENT_KIND:
            continue
        payload = bytes.fromhex(str(event["payload"]))
        tag = payload.decode("utf-8", errors="replace")
        if tag:
            tags.append(tag)
    return tags


def clear_lane_files() -> None:
    LANE_DIR.mkdir(parents=True, exist_ok=True)
    for name in (
        "host.json",
        "client.json",
        "host.ready",
        "client.ready",
        "host.log",
        "client.log",
    ):
        (LANE_DIR / name).unlink(missing_ok=True)


def run_participants(scenario: dict[str, Any]) -> dict[str, Any]:
    port = free_port()
    clear_lane_files()
    host = Participant(
        role="host",
        port=port,
        scenario_path=SCENARIO_PATH,
        library_path=RUNTIME_LIBRARY,
        result_path=LANE_DIR / "host.json",
        ready_path=LANE_DIR / "host.ready",
        peer_ready_path=LANE_DIR / "client.ready",
    )
    client = Participant(
        role="client",
        port=port,
        scenario_path=SCENARIO_PATH,
        library_path=RUNTIME_LIBRARY,
        result_path=LANE_DIR / "client.json",
        ready_path=LANE_DIR / "client.ready",
        peer_ready_path=LANE_DIR / "host.ready",
    )
    processes: list[subprocess.Popen[str]] = []
    try:
        host_process = spawn_participant(host, LANE_DIR / "host.log")
        processes.append(host_process)
        if not wait_for_ready(host.ready_path, host_process, READY_TIMEOUT_SECONDS):
            message = (
                "the host participant never reported a ready session: "
                f"{participant_status(host_process)}; {log_tail(LANE_DIR / 'host.log')}"
            )
            raise LaneError(message)
        client_process = spawn_participant(client, LANE_DIR / "client.log")
        processes.append(client_process)
        if not wait_for_ready(client.ready_path, client_process, READY_TIMEOUT_SECONDS):
            message = (
                "the client participant never reported a ready session: "
                f"{participant_status(client_process)}; {log_tail(LANE_DIR / 'client.log')}"
            )
            raise LaneError(message)
        for process in processes:
            process.wait(timeout=PARTICIPANT_TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired as error:
        message = "a participant did not finish inside the lane timeout"
        raise LaneError(message) from error
    finally:
        stop_participants(processes)
    logs = read_log(LANE_DIR / "host.log") + read_log(LANE_DIR / "client.log")
    results = {
        "host": read_result(host.result_path, LANE_DIR / "host.log"),
        "client": read_result(client.result_path, LANE_DIR / "client.log"),
    }
    return {"participants": results, "scenario": scenario, "logs": logs}


def host_observation(host: dict[str, Any], var_id: int) -> dict[str, Any] | None:
    for entry in host["observations"]:
        if int(entry["var_id"]) == var_id:
            found: dict[str, Any] = entry
            return found
    return None


def client_observation(client: dict[str, Any], var_id: int) -> dict[str, Any] | None:
    for entry in client["observations"]:
        if int(entry["var_id"]) == var_id:
            found: dict[str, Any] = entry
            return found
    return None


def baseline_latency_ms(host: dict[str, Any], client: dict[str, Any]) -> float:
    host_entry = host_observation(host, 1)
    client_entry = client_observation(client, 1)
    if host_entry is None or client_entry is None:
        return 0.0
    return (float(client_entry["observed_at"]) - float(host_entry["set_at"])) * 1000.0


def engine_tag_for_kind(engine_tags: list[str], kind: str) -> str:
    prefix = f"sim:{kind}"
    for tag in engine_tags:
        if tag == prefix or tag.startswith(prefix + ":"):
            return tag
    return ""


def simulator_alterations(
    host: dict[str, Any],
    client: dict[str, Any],
    scenario: dict[str, Any],
) -> list[dict[str, Any]]:
    alterations: list[dict[str, Any]] = []
    baseline = baseline_latency_ms(host, client)
    engine_tags = engine_alteration_tags(host)
    for phase in scenario["simulator"]["phases"]:
        var_id = int(phase["var_id"])
        name = str(phase["phase"])
        host_entry = host_observation(host, var_id)
        client_entry = client_observation(client, var_id)
        deliveries = int(client["deliveries"].get(str(var_id), 0))
        alteration: dict[str, Any] = {
            "kind": name,
            "tag": engine_tag_for_kind(engine_tags, name),
            "engine_tags": engine_tags,
            "var_id": var_id,
            "value": variable_value(scenario, var_id),
            "deliveries": deliveries,
            "delay_ms": int(phase["delay_ms"]),
            "loss_rate": float(phase["loss_rate"]),
            "duplication_rate": float(phase["duplication_rate"]),
        }
        if host_entry is not None and client_entry is not None:
            observed = (float(client_entry["observed_at"]) - float(host_entry["set_at"])) * 1000.0
            alteration["observed_latency_ms"] = round(observed, 3)
            alteration["baseline_latency_ms"] = round(baseline, 3)
        alterations.append(alteration)
    return alterations


def alteration_checks(alterations: list[dict[str, Any]]) -> list[dict[str, Any]]:
    checks: list[dict[str, Any]] = []
    delayed = next((entry for entry in alterations if entry["kind"] == "delayed"), None)
    if delayed is None:
        checks.append(check("simulator-delay", "the lane ran no delayed delivery", ok=False))
    else:
        observed = float(delayed.get("observed_latency_ms", 0.0))
        expected = float(delayed["delay_ms"])
        ok = observed >= expected * DELAY_FRACTION
        checks.append(
            check(
                "simulator-delay",
                f"the delayed delivery took {observed:.1f} ms against a {expected:.0f} ms profile",
                ok=ok,
            )
        )
    duplicated = next((entry for entry in alterations if entry["kind"] == "duplicated"), None)
    if duplicated is None:
        checks.append(
            check("simulator-duplication", "the lane ran no duplicated delivery", ok=False)
        )
    else:
        deliveries = int(duplicated["deliveries"])
        ok = deliveries >= MINIMUM_DUPLICATE_DELIVERIES
        checks.append(
            check(
                "simulator-duplication",
                f"the duplicated delivery arrived {deliveries} times",
                ok=ok,
            )
        )
    dropped = next((entry for entry in alterations if entry["kind"] == "dropped"), None)
    if dropped is None:
        checks.append(check("simulator-loss", "the lane ran no dropped delivery", ok=False))
    else:
        deliveries = int(dropped["deliveries"])
        ok = deliveries == 0
        checks.append(
            check(
                "simulator-loss",
                f"the dropped delivery arrived {deliveries} times inside the loss window",
                ok=ok,
            )
        )
    tagged = all(bool(entry.get("tag")) for entry in alterations)
    engine_tags = sorted({tag for entry in alterations for tag in entry.get("engine_tags", [])})
    missing = [str(entry["kind"]) for entry in alterations if not entry.get("tag")]
    checks.append(
        check(
            "simulator-tagging",
            "the engine tagged "
            + (", ".join(engine_tags) if engine_tags else "no alteration")
            + " in its own event stream"
            + (f"; untagged: {', '.join(missing)}" if missing else ""),
            ok=tagged and bool(engine_tags),
        )
    )
    return checks


def synchronized_section(host: dict[str, Any], client: dict[str, Any]) -> dict[str, Any]:
    baseline = host_observation(host, 1)
    observed = client_observation(client, 1)
    host_value = baseline["value"] if baseline else None
    client_value = observed["value"] if observed else None
    return {
        "network_id": host.get("network_id"),
        "var_id": 1,
        "host_value": host_value,
        "client_value": client_value,
        "match": bool(baseline and observed and host_value == client_value),
        "network_id_match": bool(observed and observed.get("network_id") == host.get("network_id")),
        "latency_ms": round(baseline_latency_ms(host, client), 3),
    }


def build_report(
    checks: list[dict[str, Any]],
    reason: str,
    *,
    ok: bool,
    sections: dict[str, Any] | None = None,
) -> dict[str, Any]:
    report: dict[str, Any] = {
        "lane": "verify-net",
        "ok": ok,
        "checks": checks,
        "reason": reason,
    }
    if sections:
        report.update(sections)
    return report


def write_report(report: dict[str, Any]) -> None:
    LANE_DIR.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


def metadata_text() -> str:
    lines = [
        "lane: make verify-net (non-default)",
        f"fixture: {FIXTURE_ROOT.relative_to(REPO_ROOT)}",
        f"scenario: {SCENARIO_PATH.relative_to(REPO_ROOT)}",
        f"report: {REPORT_PATH.relative_to(REPO_ROOT)}",
        f"policy: {POLICY_CITATION}",
    ]
    return "\n".join(lines)


def help_text() -> str:
    lines = [
        "usage: verify_net.py [--help] [--metadata]",
        "Runs the net lane: two engine instances join one loopback session, the host",
        "spawns a networked object, both participants observe the same variable value,",
        "and the network simulator alters delivery under the Poor profile with every",
        "alteration tagged in the log output and in the lane report.",
        "The managed C# network suite runs against the same native library, and the",
        "lane fails when that suite fails.",
        "lane metadata:",
        *(f"  {line}" for line in metadata_text().splitlines()),
    ]
    return "\n".join(lines)


def finish(
    checks: list[dict[str, Any]],
    reason: str,
    started: float,
    sections: dict[str, Any] | None = None,
) -> int:
    elapsed = time.monotonic() - started
    within_budget = elapsed <= LANE_BUDGET_SECONDS
    checks.append(check("lane-budget", f"the lane took {elapsed:.2f}s", ok=within_budget))
    if not within_budget and not reason:
        reason = f"the lane took {elapsed:.2f}s against the {LANE_BUDGET_SECONDS:.0f}s budget"
    ok = not reason and all(bool(entry["ok"]) for entry in checks)
    write_report(build_report(checks, reason, ok=ok, sections=sections))
    if reason or not ok:
        sys.stderr.write(f"FAIL verify-net: {reason} ({POLICY_CITATION})\n")
        return 1
    emit(f"OK verify-net: the networked session proved in {elapsed:.2f}s")
    return 0


def run_lane() -> int:
    started = time.monotonic()
    checks: list[dict[str, Any]] = []
    sections: dict[str, Any] = {}
    try:
        scenario = load_scenario(SCENARIO_PATH)
        fixture = inspect_fixture()
        checks.append(check("fixture-project", str(fixture["detail"]), ok=bool(fixture["ok"])))
        surface = inspect_csharp_surface()
        checks.append(
            check("csharp-network-surface", str(surface["detail"]), ok=bool(surface["ok"]))
        )
        script = compile_fixture_script()
        checks.append(check("fixture-script-surface", str(script["detail"]), ok=bool(script["ok"])))
        sections["fixture"] = {
            "project": str(FIXTURE_ROOT.relative_to(REPO_ROOT)),
            "scenario": str(SCENARIO_PATH.relative_to(REPO_ROOT)),
            "script": str(FIXTURE_SCRIPT.relative_to(REPO_ROOT)),
            "library": str(RUNTIME_LIBRARY),
            "csharp_surface": surface,
        }
        if any(not entry["ok"] for entry in checks):
            failed = "; ".join(
                f"{entry['name']}: {entry['detail']}" for entry in checks if not entry["ok"]
            )
            return finish(checks, failed, started, sections)
        run = run_participants(scenario)
        host = run["participants"]["host"]
        client = run["participants"]["client"]
        alterations = simulator_alterations(host, client, scenario)
        synchronized = synchronized_section(host, client)
        checks.append(
            check(
                "synchronized-observation",
                f"the host and the client observed {synchronized['host_value']} on "
                f"network object {synchronized['network_id']}",
                ok=bool(synchronized["match"]),
            )
        )
        checks.extend(alteration_checks(alterations))
        participant_logs = list(run["logs"])
        logs = list(participant_logs)
        logs.extend(
            f"[{alteration['tag']}] var_id={alteration['var_id']} "
            f"value={alteration['value']} deliveries={alteration['deliveries']}"
            for alteration in alterations
        )
        for line in logs:
            emit(line)
        sections["participants"] = run["participants"]
        sections["synchronized"] = synchronized
        sections["simulator"] = {
            "profile": scenario["simulator"]["profile"],
            "parameters": scenario["simulator"]["parameters"],
            "alterations": alterations,
            "engine_tagged_lines": engine_alteration_tags(host),
            "engine_logged_lines": engine_simulator_lines(participant_logs),
        }
        sections["log"] = logs
        csharp = csharp_scenario()
        sections["csharp_scenario"] = csharp
        csharp_check = csharp_scenario_check(csharp)
        checks.append(csharp_check)
        emit(f"csharp suite: {csharp_check['detail']}")
        reason = ""
        if not bool(synchronized["match"]):
            reason = "the host and the client observed different variable values"
        elif not bool(csharp_check["ok"]):
            reason = f"the managed C# network path failed: {csharp_check['detail']}"
        elif any(not entry["ok"] for entry in checks):
            reason = "the simulator did not alter delivery as the profile names"
        return finish(checks, reason, started, sections)
    except LaneError as error:
        return finish(checks, str(error), started, sections)


def main(argv: Sequence[str]) -> int:
    args = list(argv[1:])
    if args and args[0] == "--participant":
        return run_participant_command(args[1:])
    if args in (["--help"], ["-h"]):
        emit(help_text())
        return 0
    if args == ["--metadata"]:
        emit(metadata_text())
        return 0
    if args:
        sys.stderr.write(help_text() + "\n")
        return 2
    return run_lane()


if __name__ == "__main__":
    sys.exit(main(sys.argv))
