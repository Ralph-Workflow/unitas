from __future__ import annotations

import contextlib
import io

from tools import sample_manifest, verify_samples

SELECTION_REFUSED = 2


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
    return _manifest(
        project,
        (_entry("replay", front_ends=("scripted", "packaged_replay"), packaged=True),),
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
        rc = verify_samples.packaged_player_proof({}, manifests, selection)
    assert rc == 0
    assert "packaged-player-proof: not in selection" in stdout.getvalue()


def test_two_packaged_contracts_still_fail() -> None:
    manifests = [_packaged_manifest("demo"), _packaged_manifest("other")]
    selection = verify_samples.LaneSelection(projects=("demo", "other"))
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        rc = verify_samples.packaged_player_proof({}, manifests, selection)
    assert rc == 1
    assert "declare 2 packaged replay contracts" in stdout.getvalue()


def test_the_full_lane_still_requires_a_packaged_contract() -> None:
    manifests = [_manifest("demo", (_entry("one"),))]
    contracts = verify_samples.packaged_contracts(manifests)
    outcome = verify_samples.packaged_step_outcome(contracts, verify_samples.LaneSelection())
    assert outcome == verify_samples.PACKAGED_FAIL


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
