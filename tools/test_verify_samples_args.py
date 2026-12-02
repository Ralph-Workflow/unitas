from __future__ import annotations

import contextlib
import io
from pathlib import Path
from unittest import mock

from tools import sample_manifest, verify_samples

SELECTION_REFUSED = 2
FAKE_PACKAGE = (Path("player"), Path("bundle"))


def _entry(
    entry_id: str,
    front_ends: tuple[str, ...] = ("scripted",),
    *,
    packaged: bool = False,
) -> sample_manifest.ScenarioEntry:
    contract = sample_manifest.PackagedProofContract(("score",)) if packaged else None
    return sample_manifest.ScenarioEntry(
        id=entry_id,
        scenario=f"Scenarios/{entry_id}.scenario.json",
        arguments=(),
        persistence=None,
        references=(),
        enabled=True,
        reason=None,
        packaged=contract,
        front_ends=front_ends,
    )


def _manifest(
    project: str,
    entries: tuple[sample_manifest.ScenarioEntry, ...],
    front_ends: tuple[str, ...] = ("scripted",),
) -> sample_manifest.SampleManifest:
    return sample_manifest.SampleManifest(
        project=project,
        front_ends=front_ends,
        entries=entries,
        path=f"samples/{project}/Scenarios/sample-proof.json",
    )


def _corpus() -> list[sample_manifest.SampleManifest]:
    return [
        _manifest("demo", (_entry("one"), _entry("two"))),
        _manifest("other", (_entry("three"),)),
    ]


def _packaged_manifest(project: str) -> sample_manifest.SampleManifest:
    return _packaged_manifest_with(project, ("replay",))


def _packaged_manifest_with(
    project: str, entry_ids: tuple[str, ...]
) -> sample_manifest.SampleManifest:
    return _manifest(
        project,
        tuple(
            _entry(entry_id, front_ends=("scripted", "packaged_replay"), packaged=True)
            for entry_id in entry_ids
        ),
        front_ends=("scripted", "packaged_replay"),
    )


def _selection_error(selection: verify_samples.LaneSelection) -> str:
    caught: str | None = None
    try:
        verify_samples.select_manifests(_corpus(), selection)
    except verify_samples.SelectionError as error:
        caught = str(error)
    assert caught is not None
    return caught


def test_selection_keeps_only_the_named_project_and_entry() -> None:
    selection = verify_samples.LaneSelection(projects=("demo",), ids=("two",))
    selected = verify_samples.select_manifests(_corpus(), selection)
    assert [manifest.project for manifest in selected] == ["demo"]
    assert [entry.id for entry in selected[0].entries] == ["two"]


def test_selection_spans_every_named_project() -> None:
    selection = verify_samples.LaneSelection(projects=("demo", "other"), ids=("one", "three"))
    selected = verify_samples.select_manifests(_corpus(), selection)
    kept = [(manifest.project, [entry.id for entry in manifest.entries]) for manifest in selected]
    assert kept == [("demo", ["one"]), ("other", ["three"])]


def test_unknown_project_is_refused() -> None:
    caught = _selection_error(verify_samples.LaneSelection(projects=("no-such-project",)))
    assert "no-such-project" in caught


def test_unknown_id_is_refused() -> None:
    caught = _selection_error(verify_samples.LaneSelection(ids=("no-such-id",)))
    assert "no-such-id" in caught


def test_selection_that_matches_nothing_is_refused() -> None:
    selection = verify_samples.LaneSelection(projects=("demo",), ids=("three",))
    caught = _selection_error(selection)
    assert "matched no scenario" in caught


def test_no_selection_keeps_every_manifest_and_entry() -> None:
    manifests = _corpus()
    selected = verify_samples.select_manifests(manifests, verify_samples.LaneSelection())
    assert selected == manifests
    kept = [entry.id for manifest in selected for entry in manifest.entries]
    assert kept == ["one", "two", "three"]


def test_one_packaged_contract_still_runs() -> None:
    manifests = [_packaged_manifest("demo")]
    selection = verify_samples.LaneSelection(projects=("demo",))
    contracts = verify_samples.packaged_contracts(manifests)
    outcome = verify_samples.packaged_step_outcome(contracts, selection)
    assert outcome == verify_samples.PACKAGED_RUN


def test_selection_without_a_packaged_contract_is_skipped() -> None:
    manifests = [_manifest("demo", (_entry("one"),))]
    selection = verify_samples.LaneSelection(projects=("demo",))
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        results = verify_samples.packaged_player_proof({}, manifests, selection)
    assert results == []
    assert "packaged-player-proof: not in selection" in stdout.getvalue()


def test_every_selected_packaged_contract_runs() -> None:
    manifests = [_packaged_manifest("demo"), _packaged_manifest("other")]
    selection = verify_samples.LaneSelection(projects=("demo", "other"))
    with (
        mock.patch.object(verify_samples, "package_project", return_value=FAKE_PACKAGE),
        mock.patch.object(verify_samples, "run_packaged_contract", return_value=0) as run,
    ):
        results = verify_samples.packaged_player_proof({}, manifests, selection)
    assert results == [("packaged-demo:replay", 0), ("packaged-other:replay", 0)]
    assert [call.args[0] for call in run.call_args_list] == ["demo", "other"]
    assert [call.args[1].id for call in run.call_args_list] == ["replay", "replay"]


def test_a_project_is_packaged_once_for_its_contracts() -> None:
    manifests = [_packaged_manifest_with("demo", ("one", "two"))]
    selection = verify_samples.LaneSelection(projects=("demo",))
    with (
        mock.patch.object(verify_samples, "package_project", return_value=FAKE_PACKAGE) as package,
        mock.patch.object(verify_samples, "run_packaged_contract", return_value=0),
    ):
        results = verify_samples.packaged_player_proof({}, manifests, selection)
    assert results == [("packaged-demo:one", 0), ("packaged-demo:two", 0)]
    assert package.call_count == 1


def test_a_failing_packaged_contract_fails_the_step() -> None:
    manifests = [_packaged_manifest("demo")]
    selection = verify_samples.LaneSelection(projects=("demo",))
    with (
        mock.patch.object(verify_samples, "package_project", return_value=FAKE_PACKAGE),
        mock.patch.object(verify_samples, "run_packaged_contract", return_value=1),
    ):
        results = verify_samples.packaged_player_proof({}, manifests, selection)
    assert results == [("packaged-demo:replay", 1)]


def test_the_full_lane_still_requires_a_packaged_contract() -> None:
    manifests = [_manifest("demo", (_entry("one"),))]
    contracts = verify_samples.packaged_contracts(manifests)
    outcome = verify_samples.packaged_step_outcome(contracts, verify_samples.LaneSelection())
    assert outcome == verify_samples.PACKAGED_FAIL


def test_the_full_lane_without_a_packaged_contract_fails() -> None:
    manifests = [_manifest("demo", (_entry("one"),))]
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        selection = verify_samples.LaneSelection()
        results = verify_samples.packaged_player_proof({}, manifests, selection)
    assert results == [("packaged-player-proof", 1)]
    assert "no packaged replay contract" in stdout.getvalue()


def test_help_documents_the_selection_flags() -> None:
    text = verify_samples.help_text()
    assert "--project" in text
    assert "--id" in text


def test_parse_selection_reads_repeated_flags() -> None:
    selection = verify_samples.parse_selection(
        ["--project", "demo", "--id", "one", "--project", "other"]
    )
    assert selection.projects == ("demo", "other")
    assert selection.ids == ("one",)


def test_main_refuses_an_unknown_project() -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        rc = verify_samples.main(["--project", "no-such-project"])
    assert rc == SELECTION_REFUSED
    assert "no-such-project" in stdout.getvalue()


def test_main_refuses_an_unknown_id() -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        rc = verify_samples.main(["--id", "no-such-id"])
    assert rc == SELECTION_REFUSED
    assert "no-such-id" in stdout.getvalue()


def test_main_rejects_an_unknown_argument() -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        rc = verify_samples.main(["--bogus"])
    assert rc == SELECTION_REFUSED
    assert "--bogus" in stdout.getvalue()
