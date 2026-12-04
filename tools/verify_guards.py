from __future__ import annotations

import re
import tomllib
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Sequence

REPO_ROOT = Path(__file__).resolve().parent.parent
POLICY_DIR = REPO_ROOT / "docs" / "ralph-workflow-policy"
STARTER_GUARD_BASELINE_PATH = POLICY_DIR / "starter-guard-baseline.toml"
DETERMINISTIC_PATTERN = re.compile(r"^deterministic:\s*(\S.*)$")
ADVISORY_PATTERN = re.compile(r"^advisory:\s*([^;]+);\s*review:\s*(\S.*)$")
GUARD_CELL_COUNT = 7
GUARD_ENFORCEMENT_INDEX = 5
GUARD_OUTCOME_INDEX = 2
BASELINE_MISSING_FINDING = (
    "starter-guard-baseline.toml: the bundled starter guard baseline is missing"
)


def guard_rows(text: str) -> list[list[str]]:
    lines = text.splitlines()
    start = -1
    for index, line in enumerate(lines):
        if line.strip() == "## Guard inventory":
            start = index
            break
    if start == -1:
        return []
    rows: list[list[str]] = []
    for line in lines[start + 1 :]:
        stripped = line.strip()
        if stripped.startswith("#"):
            break
        if stripped.startswith("|"):
            rows.append([cell.strip() for cell in stripped.strip("|").split("|")])
        elif rows:
            break
    return rows[2:]


def normalize_guard_text(text: str) -> str:
    return " ".join(text.replace("*", "").replace("`", "").split()).lower()


def check_guard_enforcement(corpus: dict[str, str], commands: Sequence[str]) -> list[str]:
    findings: list[str] = []
    known = set(commands)
    for name, text in corpus.items():
        for index, cells in enumerate(guard_rows(text), start=1):
            if len(cells) != GUARD_CELL_COUNT:
                findings.append(f"{name}: guard row {index} has {len(cells)} cells")
                continue
            enforcement = cells[GUARD_ENFORCEMENT_INDEX]
            deterministic = DETERMINISTIC_PATTERN.match(enforcement)
            if deterministic is not None:
                if deterministic.group(1) not in known:
                    findings.append(
                        f"{name}: guard row {index} references unknown enforcer "
                        f"{deterministic.group(1)!r}"
                    )
                continue
            if ADVISORY_PATTERN.match(enforcement) is None:
                findings.append(f"{name}: guard row {index} has malformed enforcement")
    return findings


def check_guard_breadth(corpus: dict[str, str]) -> list[str]:
    findings: list[str] = []
    if not STARTER_GUARD_BASELINE_PATH.exists():
        return [BASELINE_MISSING_FINDING]
    baseline = tomllib.loads(STARTER_GUARD_BASELINE_PATH.read_text(encoding="utf-8"))
    for entry in baseline.get("guards", []):
        if not isinstance(entry, dict):
            findings.append("starter-guard-baseline.toml: a guards entry is not a table")
            continue
        filename = str(entry.get("file", ""))
        guard = str(entry.get("guard", ""))
        outcome = str(entry.get("protected_outcome", ""))
        rows = {
            cells[0]: cells
            for cells in guard_rows(corpus.get(filename, ""))
            if len(cells) == GUARD_CELL_COUNT
        }
        row = rows.get(guard)
        if row is None:
            findings.append(
                f"{filename}: no guard row named {guard!r} keeps the bundled starter's protection"
            )
            continue
        if normalize_guard_text(outcome) not in normalize_guard_text(row[GUARD_OUTCOME_INDEX]):
            findings.append(
                f"{filename}: guard row {guard!r} protects less than the bundled starter; "
                f"its protected outcome must keep {outcome!r}"
            )
    return findings
