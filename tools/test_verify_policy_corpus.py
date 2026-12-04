from __future__ import annotations

from tools import verify


def test_language_coverage_flags_a_block_without_a_declaration() -> None:
    corpus = {"typechecking-policy.md": "RALPH-LANG: JavaScript\n"}
    findings = verify.check_language_coverage(corpus, {"JavaScript"})
    assert findings == [
        "typechecking-policy.md: the RALPH-LANG block for 'JavaScript' declares no "
        "RALPH-COMMAND, RALPH-INAPPLICABLE, or RALPH-PENDING line (Verification section)"
    ]


def test_language_coverage_accepts_a_pending_deferral() -> None:
    corpus = {
        "typechecking-policy.md": (
            "RALPH-LANG: JavaScript\n"
            "RALPH-PENDING: npx tsc --noEmit -p tsconfig.json (assumed 2026-12-04); "
            "review trigger: when tsconfig.json is provisioned\n"
        )
    }
    assert verify.check_language_coverage(corpus, {"JavaScript"}) == []


def test_language_coverage_flags_a_missing_language_block() -> None:
    corpus = {"typechecking-policy.md": "RALPH-LANG: Python\nRALPH-COMMAND: make typecheck\n"}
    findings = verify.check_language_coverage(corpus, {"JavaScript"})
    assert findings == [
        "typechecking-policy.md: no RALPH-LANG block for 'JavaScript'; add a "
        "RALPH-COMMAND, RALPH-INAPPLICABLE, or RALPH-PENDING line for it "
        "(Verification section)"
    ]


def test_language_coverage_rejects_an_undated_deferral() -> None:
    corpus = {
        "typechecking-policy.md": (
            "RALPH-LANG: JavaScript\nRALPH-PENDING: npx tsc --noEmit -p tsconfig.json\n"
        )
    }
    findings = verify.check_language_coverage(corpus, {"JavaScript"})
    assert findings == [
        "typechecking-policy.md: the RALPH-LANG block for 'JavaScript' declares no "
        "RALPH-COMMAND, RALPH-INAPPLICABLE, or RALPH-PENDING line (Verification section)"
    ]


def test_repository_declares_every_maintained_language() -> None:
    assert verify.check_language_coverage(verify.read_policy_corpus()) == []


def test_guard_breadth_accepts_the_corpus() -> None:
    assert verify.check_guard_breadth(verify.read_policy_corpus()) == []


def test_guard_breadth_flags_a_row_that_protects_less_than_the_starter() -> None:
    corpus = verify.read_policy_corpus()
    narrowed = corpus["clean-code-policy.md"].replace(
        "source carries no comments and no docstrings",
        "the audited sources carry no comment token",
    )
    findings = verify.check_guard_breadth({**corpus, "clean-code-policy.md": narrowed})
    assert findings == [
        "clean-code-policy.md: guard row 'Comment and docstring absence' protects less "
        "than the bundled starter; its protected outcome must keep "
        "'source carries no comments and no docstrings'"
    ]


def test_guard_breadth_flags_a_dropped_starter_row() -> None:
    corpus = verify.read_policy_corpus()
    dropped = corpus["clean-code-policy.md"].replace(
        "| Size and complexity limits |",
        "| Size ceiling conformance |",
    )
    findings = verify.check_guard_breadth({**corpus, "clean-code-policy.md": dropped})
    assert findings == [
        "clean-code-policy.md: no guard row named 'Size and complexity limits' keeps "
        "the bundled starter's protection"
    ]
