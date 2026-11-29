from __future__ import annotations

import json
from pathlib import Path

from tools import sample_manifest

REPO_ROOT = Path(__file__).resolve().parent.parent


def _write_manifest(root: Path, text: str) -> Path:
    scenarios = root / "samples" / "demo" / "Scenarios"
    scenarios.mkdir(parents=True, exist_ok=True)
    (scenarios / "one.scenario.json").write_text("{}", encoding="utf-8")
    (scenarios / "two.scenario.json").write_text("{}", encoding="utf-8")
    manifest = scenarios / "sample-proof.json"
    manifest.write_text(text, encoding="utf-8")
    return manifest


def _manifest(front_ends: list[str], entries: list[dict[str, object]]) -> str:
    return json.dumps({"project": "demo", "front_ends": front_ends, "entries": entries})


def _load(root: Path, text: str) -> sample_manifest.SampleManifest:
    _write_manifest(root, text)
    return sample_manifest.load_manifests(root)[0]


def _load_error(root: Path, text: str) -> str:
    _write_manifest(root, text)
    caught: str | None = None
    try:
        sample_manifest.load_manifests(root)
    except sample_manifest.ManifestError as error:
        caught = str(error)
    assert caught is not None
    return caught


def test_entry_without_front_ends_inherits_the_manifest_front_ends(tmp_path: Path) -> None:
    manifest = _load(
        tmp_path,
        _manifest(
            ["scripted", "headless_editor"],
            [{"id": "a", "scenario": "Scenarios/one.scenario.json", "enabled": True}],
        ),
    )
    entry = sample_manifest.entries_for_front_end(manifest, "scripted")[0]
    assert entry.front_ends == ("scripted", "headless_editor")
    assert sample_manifest.entries_for_front_end(manifest, "headless_editor") == (entry,)


def test_entry_front_ends_select_the_proof_each_entry_claims(tmp_path: Path) -> None:
    manifest = _load(
        tmp_path,
        _manifest(
            ["scripted", "headless_editor"],
            [
                {
                    "id": "scripted_only",
                    "scenario": "Scenarios/one.scenario.json",
                    "enabled": True,
                    "front_ends": ["scripted"],
                },
                {
                    "id": "editor_only",
                    "scenario": "Scenarios/two.scenario.json",
                    "enabled": True,
                    "front_ends": ["headless_editor"],
                },
            ],
        ),
    )
    scripted = sample_manifest.entries_for_front_end(manifest, "scripted")
    editor = sample_manifest.entries_for_front_end(manifest, "headless_editor")
    assert [entry.id for entry in scripted] == ["scripted_only"]
    assert [entry.id for entry in editor] == ["editor_only"]


def test_disabled_entries_never_reach_a_front_end(tmp_path: Path) -> None:
    manifest = _load(
        tmp_path,
        _manifest(
            ["scripted"],
            [
                {
                    "id": "off",
                    "scenario": "Scenarios/one.scenario.json",
                    "enabled": False,
                    "reason": "no proof yet",
                    "front_ends": ["scripted"],
                }
            ],
        ),
    )
    assert sample_manifest.entries_for_front_end(manifest, "scripted") == ()


def test_unknown_entry_front_end_is_rejected(tmp_path: Path) -> None:
    error = _load_error(
        tmp_path,
        _manifest(
            ["scripted"],
            [
                {
                    "id": "a",
                    "scenario": "Scenarios/one.scenario.json",
                    "enabled": True,
                    "front_ends": ["telepathy"],
                }
            ],
        ),
    )
    assert "unknown front ends" in error


def test_entry_front_end_outside_the_manifest_is_rejected(tmp_path: Path) -> None:
    error = _load_error(
        tmp_path,
        _manifest(
            ["scripted"],
            [
                {
                    "id": "a",
                    "scenario": "Scenarios/one.scenario.json",
                    "enabled": True,
                    "front_ends": ["headless_editor"],
                }
            ],
        ),
    )
    assert "not declared by the manifest" in error


def test_empty_entry_front_ends_are_rejected(tmp_path: Path) -> None:
    error = _load_error(
        tmp_path,
        _manifest(
            ["scripted"],
            [
                {
                    "id": "a",
                    "scenario": "Scenarios/one.scenario.json",
                    "enabled": True,
                    "front_ends": [],
                }
            ],
        ),
    )
    assert "must not be empty" in error


def test_packaged_contract_requires_the_packaged_front_end(tmp_path: Path) -> None:
    error = _load_error(
        tmp_path,
        _manifest(
            ["scripted", "packaged_replay"],
            [
                {
                    "id": "a",
                    "scenario": "Scenarios/one.scenario.json",
                    "enabled": True,
                    "front_ends": ["scripted"],
                    "packaged": {"assertions": ["score"]},
                }
            ],
        ),
    )
    assert "packaged_replay" in error


def test_packaged_front_end_selects_only_entries_with_a_contract(tmp_path: Path) -> None:
    manifest = _load(
        tmp_path,
        _manifest(
            ["scripted", "packaged_replay"],
            [
                {
                    "id": "plain",
                    "scenario": "Scenarios/one.scenario.json",
                    "enabled": True,
                    "front_ends": ["scripted"],
                },
                {
                    "id": "replayed",
                    "scenario": "Scenarios/two.scenario.json",
                    "enabled": True,
                    "front_ends": ["scripted", "packaged_replay"],
                    "packaged": {"assertions": ["score"]},
                },
            ],
        ),
    )
    replayed = sample_manifest.entries_for_front_end(manifest, "packaged_replay")
    assert [entry.id for entry in replayed] == ["replayed"]


def test_checked_in_manifests_declare_the_front_end_of_every_entry() -> None:
    manifests = sample_manifest.load_manifests(REPO_ROOT)
    assert manifests
    for manifest in manifests:
        for entry in manifest.entries:
            assert entry.front_ends, f"{manifest.path}: {entry.id} declares no front end"
            assert set(entry.front_ends) <= set(manifest.front_ends)
            if entry.packaged is not None:
                assert "packaged_replay" in entry.front_ends


def test_checked_in_manifests_split_scripted_and_headless_editor_proof() -> None:
    manifests = sample_manifest.load_manifests(REPO_ROOT)
    by_project = {manifest.project: manifest for manifest in manifests}
    assert set(by_project) == {"marble-rush", "2d-platformer", "roll-a-ball-urp"}
    for manifest in manifests:
        scripted = {
            entry.id for entry in sample_manifest.entries_for_front_end(manifest, "scripted")
        }
        editor = {
            entry.id for entry in sample_manifest.entries_for_front_end(manifest, "headless_editor")
        }
        assert scripted, f"{manifest.project} declares no scripted proof"
        assert editor, f"{manifest.project} declares no headless editor proof"
        assert scripted.isdisjoint(editor)
        for entry_id in scripted | editor:
            entry = next(entry for entry in manifest.entries if entry.id == entry_id)
            assert entry.enabled
