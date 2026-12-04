from __future__ import annotations

import json
from pathlib import Path

from tools import sample_manifest, verify_samples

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


def test_each_manifest_project_resolves_its_own_project_directory() -> None:
    manifests = sample_manifest.load_manifests(REPO_ROOT)
    directories: dict[str, Path] = {}
    for manifest in manifests:
        project_dir = (REPO_ROOT / manifest.path).parent.parent
        assert project_dir.name == manifest.project
        assert project_dir not in directories.values()
        directories[manifest.project] = project_dir
    assert set(directories) == {
        "arena-shooter",
        "marble-rush",
        "2d-platformer",
        "kart-racer",
        "presentation-probe",
        "roll-a-ball-urp",
    }


def test_roll_a_ball_husk_is_absent_from_the_samples_directory() -> None:
    samples_dir = REPO_ROOT / "samples"
    assert {path.name for path in samples_dir.iterdir() if path.is_dir()} == {
        "arena-shooter",
        "marble-rush",
        "2d-platformer",
        "kart-racer",
        "presentation-probe",
        "roll-a-ball-urp",
    }


def test_native_launch_commands_never_use_the_removed_sample_flag(tmp_path: Path) -> None:
    manifests = sample_manifest.load_manifests(REPO_ROOT)
    projects = verify_samples.native_launch_projects(manifests, REPO_ROOT)
    assert projects
    stage_dir = tmp_path / "stage"
    for _project, project_dir in projects:
        stage = verify_samples.stage_command(project_dir, stage_dir)
        launch = verify_samples.native_launch_command(stage_dir)
        for command in (stage, launch):
            assert "--sample" not in command
        assert stage[:2] == [str(verify_samples.PLAYER_BINARY), "--project"]
        assert stage[2] == str(project_dir)
        assert stage[3:5] == ["--stage", str(stage_dir)]
        assert launch[0] == str(verify_samples.PLAYER_BINARY)
        assert launch[1] == str(stage_dir)
        assert launch[2:] == ["--frames", "120"]


def test_native_launch_plan_resolves_a_distinct_bundle_per_project() -> None:
    manifests = sample_manifest.load_manifests(REPO_ROOT)
    projects = verify_samples.native_launch_projects(manifests, REPO_ROOT)
    assert [project for project, _ in projects] == [
        "2d-platformer",
        "arena-shooter",
        "kart-racer",
        "marble-rush",
        "presentation-probe",
        "roll-a-ball-urp",
    ]
    stage_dirs = [verify_samples.native_stage_dir(project) for project, _ in projects]
    assert len(set(stage_dirs)) == len(stage_dirs)
    for (project, project_dir), stage_dir in zip(projects, stage_dirs, strict=True):
        assert project_dir == REPO_ROOT / "samples" / project
        command = verify_samples.stage_command(project_dir, stage_dir)
        assert command[command.index("--project") + 1] == str(project_dir)
        assert command[command.index("--stage") + 1] == str(stage_dir)


def test_samples_lane_source_never_names_the_removed_sample_flag() -> None:
    source = (REPO_ROOT / "tools" / "verify_samples.py").read_text(encoding="utf-8")
    assert '"--sample"' not in source
    assert "'--sample'" not in source


def test_packaged_proof_packages_the_contract_project_own_bundle(tmp_path: Path) -> None:
    project_dir = REPO_ROOT / "samples" / "marble-rush"
    output_dir = tmp_path / "packaged"
    command = verify_samples.package_command(project_dir, output_dir)
    assert "--package-desktop" in command
    assert "--package-sample" not in command
    assert command[command.index("--project") + 1] == str(project_dir)
    assert command[command.index("--package-desktop") + 1] == str(output_dir)


def test_packaged_replay_runs_the_packaged_artifact_bundle(tmp_path: Path) -> None:
    app = tmp_path / "Marble Rush.app"
    resources = app / "Contents" / "Resources"
    resources.mkdir(parents=True)
    (resources / "bundle.manifest").write_text("{}", encoding="utf-8")
    assert verify_samples.packaged_bundle_dir(app) == resources
    executable = app / "Contents" / "MacOS" / "Marble Rush"
    command = verify_samples.packaged_replay_command(executable)
    assert command == [str(executable), "--control-stdio"]


def test_checked_in_manifests_split_scripted_and_headless_editor_proof() -> None:
    manifests = sample_manifest.load_manifests(REPO_ROOT)
    by_project = {manifest.project: manifest for manifest in manifests}
    assert set(by_project) == {
        "arena-shooter",
        "marble-rush",
        "2d-platformer",
        "kart-racer",
        "presentation-probe",
        "roll-a-ball-urp",
    }
    for manifest in manifests:
        for front_end in manifest.front_ends:
            assert sample_manifest.entries_for_front_end(manifest, front_end), (
                f"{manifest.project} declares no {front_end} proof"
            )
        scripted = {
            entry.id for entry in sample_manifest.entries_for_front_end(manifest, "scripted")
        }
        editor = {
            entry.id for entry in sample_manifest.entries_for_front_end(manifest, "headless_editor")
        }
        assert scripted, f"{manifest.project} declares no scripted proof"
        assert scripted.isdisjoint(editor)
        for entry_id in scripted | editor:
            entry = next(entry for entry in manifest.entries if entry.id == entry_id)
            assert entry.enabled
