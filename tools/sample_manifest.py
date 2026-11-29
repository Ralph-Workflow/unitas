from __future__ import annotations

import json
import os
from dataclasses import dataclass
from pathlib import Path
from typing import Literal

FRONT_ENDS = frozenset({"scripted", "headless_editor", "packaged_replay"})
PERSISTENCE_VALUES = frozenset({"shared", "isolated"})
MANIFEST_GLOB = "samples/*/Scenarios/sample-proof.json"
JsonObject = dict[str, object]
CoverageState = Literal["configured", "not_configured", "disabled"]


class ManifestError(Exception):
    pass


@dataclass(frozen=True)
class PackagedProofContract:
    assertions: tuple[str, ...]


@dataclass(frozen=True)
class ScenarioEntry:
    id: str
    scenario: str
    arguments: tuple[str, ...]
    persistence: str | None
    references: tuple[str, ...]
    enabled: bool
    reason: str | None
    packaged: PackagedProofContract | None
    front_ends: tuple[str, ...] = ()


@dataclass(frozen=True)
class SampleManifest:
    project: str
    front_ends: tuple[str, ...]
    entries: tuple[ScenarioEntry, ...]
    path: str


def load_manifests(repo_root: Path) -> list[SampleManifest]:
    return [_load_manifest(repo_root, path) for path in sorted(repo_root.glob(MANIFEST_GLOB))]


def entries_for_front_end(manifest: SampleManifest, front_end: str) -> tuple[ScenarioEntry, ...]:
    if front_end == "packaged_replay":
        return tuple(
            entry
            for entry in manifest.entries
            if entry.enabled and entry.packaged is not None and front_end in entry.front_ends
        )
    if front_end not in manifest.front_ends:
        return ()
    return tuple(
        entry for entry in manifest.entries if entry.enabled and front_end in entry.front_ends
    )


def coverage_state(manifest: SampleManifest, front_end: str) -> CoverageState:
    if front_end not in manifest.front_ends:
        return "disabled"
    if not entries_for_front_end(manifest, front_end):
        return "not_configured"
    return "configured"


def _load_manifest(repo_root: Path, manifest_path: Path) -> SampleManifest:
    raw = _read_manifest(manifest_path)
    front_ends = _front_ends(raw, manifest_path)
    entries = _entries(raw, front_ends, manifest_path, manifest_path.parent.parent)
    for entry in entries:
        if entry.packaged is not None and "packaged_replay" not in entry.front_ends:
            message = (
                f"{manifest_path}: entry {entry.id!r} carries a packaged contract "
                "but 'packaged_replay' is not listed in its 'front_ends'"
            )
            raise ManifestError(message)
    return SampleManifest(
        project=str(_required_field(raw, "project", manifest_path)),
        front_ends=front_ends,
        entries=entries,
        path=manifest_path.relative_to(repo_root).as_posix(),
    )


def _read_manifest(manifest_path: Path) -> JsonObject:
    try:
        raw = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        message = f"{manifest_path}: unreadable sample proof manifest ({error})"
        raise ManifestError(message) from error
    if not isinstance(raw, dict):
        message = f"{manifest_path}: manifest must be a JSON object"
        raise ManifestError(message)
    return {str(key): value for key, value in raw.items()}


def _required_field(raw: JsonObject, key: str, manifest_path: Path) -> object:
    if key not in raw:
        message = f"{manifest_path}: manifest is missing required field {key!r}"
        raise ManifestError(message)
    return raw[key]


def _front_ends(raw: JsonObject, manifest_path: Path) -> tuple[str, ...]:
    value = _required_field(raw, "front_ends", manifest_path)
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        message = f"{manifest_path}: 'front_ends' must be a list of front-end names"
        raise ManifestError(message)
    if not value:
        message = f"{manifest_path}: 'front_ends' must not be empty"
        raise ManifestError(message)
    unknown = sorted({item for item in value if item not in FRONT_ENDS})
    if unknown:
        message = f"{manifest_path}: unknown front ends {unknown}; expected {sorted(FRONT_ENDS)}"
        raise ManifestError(message)
    return tuple(value)


def _entries(
    raw: JsonObject,
    manifest_front_ends: tuple[str, ...],
    manifest_path: Path,
    project_dir: Path,
) -> tuple[ScenarioEntry, ...]:
    value = _required_field(raw, "entries", manifest_path)
    if not isinstance(value, list):
        message = f"{manifest_path}: 'entries' must be a list"
        raise ManifestError(message)
    for index, item in enumerate(value):
        _check_entry_object(item, index, manifest_path)
    seen: set[str] = set()
    entries = []
    for index, item in enumerate(value):
        entry = _entry(item, index, manifest_path, project_dir, manifest_front_ends)
        if entry.id in seen:
            message = f"{manifest_path}: duplicate entry id {entry.id!r}"
            raise ManifestError(message)
        seen.add(entry.id)
        entries.append(entry)
    return tuple(entries)


def _check_entry_object(item: object, index: int, manifest_path: Path) -> None:
    if not isinstance(item, dict):
        message = f"{manifest_path}: entries[{index}] must be a JSON object"
        raise ManifestError(message)


def _entry(
    item: JsonObject,
    index: int,
    manifest_path: Path,
    project_dir: Path,
    manifest_front_ends: tuple[str, ...],
) -> ScenarioEntry:
    where = f"entries[{index}]"
    entry_id = _text(item, "id", where, manifest_path)
    scenario = _text(item, "scenario", where, manifest_path)
    enabled = item.get("enabled")
    if not isinstance(enabled, bool):
        message = f"{manifest_path}: {where}: 'enabled' must be a boolean"
        raise ManifestError(message)
    persistence = item.get("persistence")
    if persistence is not None and persistence not in PERSISTENCE_VALUES:
        message = (
            f"{manifest_path}: {where}: 'persistence' must be 'shared', 'isolated' or null, "
            f"got {persistence!r}"
        )
        raise ManifestError(message)
    reason = item.get("reason")
    if reason is not None and not isinstance(reason, str):
        message = f"{manifest_path}: {where}: 'reason' must be a string or null"
        raise ManifestError(message)
    if not enabled and not _has_text(reason):
        message = (
            f"{manifest_path}: {where}: disabled entry {entry_id!r} needs a non-empty 'reason'"
        )
        raise ManifestError(message)
    _check_path(project_dir, scenario, f"{where}: 'scenario'", manifest_path)
    if enabled and not (project_dir / scenario).is_file():
        message = (
            f"{manifest_path}: {where}: enabled entry {entry_id!r} scenario file is missing: "
            f"{scenario!r}"
        )
        raise ManifestError(message)
    references = _strings(item, "references", where, manifest_path)
    for reference in references:
        _check_path(project_dir, reference, f"{where}: 'references'", manifest_path)
        if enabled and not (project_dir / reference).is_file():
            message = (
                f"{manifest_path}: {where}: enabled entry {entry_id!r} reference file is missing: "
                f"{reference!r}"
            )
            raise ManifestError(message)
    return ScenarioEntry(
        id=entry_id,
        scenario=scenario,
        arguments=_strings(item, "arguments", where, manifest_path),
        persistence=persistence,
        references=references,
        enabled=enabled,
        reason=reason,
        packaged=_packaged_contract(item, where, manifest_path),
        front_ends=_entry_front_ends(item, where, manifest_path, manifest_front_ends),
    )


def _entry_front_ends(
    item: JsonObject,
    where: str,
    manifest_path: Path,
    manifest_front_ends: tuple[str, ...],
) -> tuple[str, ...]:
    value = item.get("front_ends")
    if value is None:
        return manifest_front_ends
    if not isinstance(value, list) or not all(isinstance(name, str) for name in value):
        message = f"{manifest_path}: {where}: 'front_ends' must be a list of front-end names"
        raise ManifestError(message)
    if not value:
        message = f"{manifest_path}: {where}: 'front_ends' must not be empty"
        raise ManifestError(message)
    unknown = sorted({name for name in value if name not in FRONT_ENDS})
    if unknown:
        message = (
            f"{manifest_path}: {where}: unknown front ends {unknown}; expected {sorted(FRONT_ENDS)}"
        )
        raise ManifestError(message)
    outside = sorted(set(value) - set(manifest_front_ends))
    if outside:
        message = f"{manifest_path}: {where}: front ends {outside} are not declared by the manifest"
        raise ManifestError(message)
    return tuple(value)


def _text(item: JsonObject, key: str, where: str, manifest_path: Path) -> str:
    value = item.get(key)
    if not isinstance(value, str) or not value:
        message = f"{manifest_path}: {where}: {key!r} must be a non-empty string"
        raise ManifestError(message)
    return value


def _strings(item: JsonObject, key: str, where: str, manifest_path: Path) -> tuple[str, ...]:
    value = item.get(key, [])
    if not isinstance(value, list) or not all(isinstance(text, str) for text in value):
        message = f"{manifest_path}: {where}: {key!r} must be a list of strings"
        raise ManifestError(message)
    return tuple(value)


def _packaged_contract(
    item: JsonObject, where: str, manifest_path: Path
) -> PackagedProofContract | None:
    value = item.get("packaged")
    if value is None:
        return None
    if not isinstance(value, dict):
        message = f"{manifest_path}: {where}: 'packaged' must be a JSON object"
        raise ManifestError(message)
    assertions = value.get("assertions", [])
    if not isinstance(assertions, list) or not all(isinstance(text, str) for text in assertions):
        message = f"{manifest_path}: {where}: 'packaged.assertions' must be a list of strings"
        raise ManifestError(message)
    return PackagedProofContract(assertions=tuple(assertions))


def _has_text(value: object) -> bool:
    return isinstance(value, str) and bool(value.strip())


def _check_path(project_dir: Path, value: str, label: str, manifest_path: Path) -> None:
    if (
        not value
        or value != value.strip()
        or "\\" in value
        or Path(value).is_absolute()
        or ".." in value.split("/")
    ):
        message = (
            f"{manifest_path}: {label} must be a non-empty project-relative POSIX path, "
            f"got {value!r}"
        )
        raise ManifestError(message)
    root = os.path.realpath(project_dir)
    resolved = os.path.realpath(project_dir / value)
    if resolved != root and not resolved.startswith(root + os.sep):
        message = f"{manifest_path}: {label} escapes the project directory: {value!r}"
        raise ManifestError(message)
