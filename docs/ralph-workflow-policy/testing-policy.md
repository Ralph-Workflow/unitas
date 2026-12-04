<!-- ralph-policy-schema: v7 -->
<!-- ralph-policy-id: testing-policy.md -->
# Testing Policy

## Purpose and scope

This policy governs how agents plan, write, run, and maintain automated
tests — and which acceptance criteria MUST NOT become tests at all. It
applies to every change that adds, modifies, or removes behaviour that
could regress without a test.

Automated coverage is one of four verification lanes. Human judgment,
scheduled checks against real resources, and one-off probes are real
verification work, but they are not this suite's work: Suite admission
routes each criterion to its lane. Misrouting a criterion INTO the default
suite is a violation, not surplus diligence.

Cite lanes BY NAME, never by number — the verification policy numbers its
own lanes differently.

## Default requirements

Each rule is MANDATORY unless it says SHOULD. Where two genuinely cannot
both hold, record the conflict and the choice on the change, and order what
gets DEFERRED: coverage last, then suite mass, then the time budget. This
orders what waits, never what breaks; it never authorizes raising a time
limit. Lawful moves are in Test optimization and retirement, re-routing via
Suite admission, and fixing the production seam.

1. Assert stable observable contracts at the narrowest useful boundary.
   Public-surface, contract, package, and unit tests are all valid when they
   express behavior cheaply without coupling to incidental internals.
2. Prefer narrow unit tests for pure functions, parsers, validators, and
   choice tables where every branch is reachable from the signature alone.
3. Refactor the production boundary only when a test reveals a real
   cohesion, dependency, or I/O-seam problem. Never invent a public API
   solely to accommodate a test.
4. Automated testing is mandatory for first-party behavior that Suite
   admission routes to the automated lane. A missing framework or
   hard-to-test code requires a real seam and gate; it does not make testing
   inapplicable. Another lane is not an exemption — the criterion is
   verified there, with its own recorded evidence and owner.
5. Tests MUST be deterministic. A test that can pass or fail without a
   behavior change is a defect: fix it, or quarantine it under rule 27.
   Removal is governed by rule 29. Never retry until green, and never
   configure the runner to retry for you.
6. Unit tests MUST isolate every ambient dependency behind an in-memory
   fake: time and timezone, filesystem, network, subprocess, randomness,
   global singleton mutation. Integration, contract, system, and end-to-end
   tests MAY use controlled real resources where that interaction is the
   behavior under test; those MUST be isolated, reproducible, bounded, and
   cleaned up.
7. Mock real I/O by default — it is the dominant source of slow, flaky
   tests. Real external resources are the EXCEPTION, permitted only at the
   layers where that interaction is the behavior under test. Within a test,
   prefer a REAL implementation when it is fast, deterministic, and simply
   wired; otherwise prefer a fake upholding the real contract over a stub
   hardcoding returns, and either over asserting how a collaborator was
   called.
8. Every suite MUST enforce a runner-level time limit — per-test and/or
   whole-suite — that TERMINATES the run when exceeded and FAILS the gate. A
   wrapper that only compares elapsed time after the command exits never
   stops a hung or crash-looping test and does not count. A suite with no enforced
   limit is itself a violation, not a slow-but-tolerable suite: agents block
   on this pipeline, so one unbounded test hangs a run indefinitely.
   Convention and reviewer vigilance do not count.
9. The suite budget is DRAWN FROM the gate budget, not parallel to it. The
   suite is one step among type checking, linting, formatting, and audits,
   so record its MEASURED time as a POINT VALUE strictly below the project's
   recorded `verification_time_budget` — never a range, never that budget in
   full. The runner-enforced limit of rule 8 is the suite's HARD CAP below,
   never that measurement, on the verification policy's rule 9 shared-host
   terms. Moving the runner limit from the measurement to that cap is not
   budget growth: the recorded `suite_time_budget` does not change.
   The guide and cap bind CONTROLLABLE time — the suite's measured time minus
   its cost floor, recorded with the gate's floors in the verification
   policy's `verification_cost_floor` fact and governed by that policy's
   rule 9; test execution never counts toward a floor. Guide: ~0.5s of
   controllable time per 1k LOC, deliberately half the verification
   policy's whole-gate guide, leaving the remainder for other steps. HARD
   CAP 60 seconds above the suite's recorded cost floor. Past ~120k LOC the
   cap binds, and it does not move. A suite over the cap MUST first be
   optimized as far as the run allows (rules 7, 11, 14, 15, and 17 and the
   verification policy's rule 9); only the residual is recorded: its
   measured time as `suite_time_budget`, enforced with the verification
   policy's 25% shared-host allowance, and its excess in that policy's
   `verification_budget_overage`, on its rule 9 terms — the suite can never
   get slower, the excess only shrinks, and new suite cost is offset while
   it remains. The whole gate's own cap still bounds the suite. A recorded
   gate enforced limit tighter than 120 seconds of controllable time binds
   before either number here. These
   limits govern the DEFAULT SUITE; named profiles and quarantine carry
   their own budgets.
10. A timeout is a HARD failure, never a route to green.
    - Per-test: raising it is almost always wrong. Repair the test, usually
      by mocking its I/O (rule 7).
    - Suite: the enforced limit is the cap of rule 9. The recorded
      `suite_time_budget` measurement may SHRINK freely and grows only as a
      reviewed change tracking more genuinely-fast tests that satisfies rule
      16, re-measured on a warm, otherwise idle run, and only once measured
      runtime crosses 80% of the current budget with every test still fast. A
      suite under its cap MUST NOT relax toward the guide or cap: both are
      ceilings, never entitlements. The suite measurement is ratcheted at the
      recorded `suite_time_budget`; it MUST NOT grow absent a reviewed change.
      <!-- ralph-control: suite-budget-ratchet -->
11. A PERFORMANCE failure is a HARD failure, at least as serious as a
    functional one: a functional failure is one broken behavior, a slow or
    hanging suite is usually a broken ARCHITECTURE that keeps producing
    bugs. The usual root cause is a missing seam — production code that
    cannot run without real I/O, subprocesses, sleeps, network, or agents,
    which is the signature of tests bound to internals instead of driving
    the system as a black box. Add the seam. Do NOT raise the timeout,
    split the suite to dodge the budget, or skip/xfail to get green.
12. Every bug fix to behaviour in the automated lane MUST add a regression
    test that fails on the bug and passes on the fix; the name SHOULD encode
    the regression. A fix routed to another lane records its regression
    evidence THERE — never nowhere.
13. Every new behaviour in the automated lane MUST add positive coverage.
    Negative coverage is mandatory where rejection, failure, permission,
    boundary, or recovery behavior exists AND that behavior is not
    already protected by an existing deterministic check (a
    status-code assertion, a permission-denial unit test, a recovery
    integration test, a published external contract, a named profile's
    evidence). Mandatory-negative does NOT duplicate coverage that
    already exists at the cheapest sufficient layer; cite the existing
    check that protects the same fault when declining. Other lanes
    record evidence there.
14. Shape the suite so the cheapest, most isolated layers carry the most
    cases: many fast tests at the lowest layer a behavior supports, fewer
    integration tests across a seam, a thin cap of end-to-end. The ratio is
    stack-dependent, not a quota — code decomposing into pure units leans to
    unit tests, UI-heavy code shifts toward component and integration tests.
    Invariant across every stack: broad and cheap at the base, narrow and
    expensive at the top.
15. Keep case enumeration OUT of slow layers. Exhaustive branch, edge,
    boundary, and negative coverage (rule 13) belongs at the unit or
    component layer. Integration tests cover contracts and failure modes
    across a seam that unit tests cannot see. End-to-end tests are the
    SCARCEST resource: a few critical journeys plus the failure paths whose
    breakage would be catastrophic — never the place to enumerate variations.
16. ADMISSION: every new test MUST name the distinct failure it catches that
    no existing test catches, name the nearest existing test found, and
    state the search performed. To decline a test as already covered, name
    that test by file and test name — an unnamed claim is not a reason.
    WHEN UNCERTAIN, ADD THE TEST and flag it for the suite review: an
    uncertain duplicate is far cheaper than an uncovered behaviour. This
    rule stops redundant mass; it never justifies writing less.
    A parametrised sweep over a documented domain satisfies this rule
    COLLECTIVELY — name the failure the sweep catches, not one per case —
    and counts as ONE unit of mass under rule 26 however many cases the
    runner reports, so a compliant sweep cannot manufacture a mass finding.
17. Tests MUST be order-independent and parallel-safe. No test may depend on
    another having run, on runner order, or on a sibling's leftovers. Shared
    mutable state, fixed ports, fixed temp paths, shared working
    directories, and unguarded global or environment mutation are DEFECTS.
    Parallelism is the primary lever for holding the budget as the suite
    grows; one order-coupled test forfeits it for the whole suite.
18. Tests MUST NOT depend on ambient properties the project does not pin:
    locale, timezone, encoding, filesystem case-sensitivity or path
    separator, CPU count, memory, word size, shell and PATH. Pin the value
    in the test rather than inheriting the machine's. A test that passes
    only on its author's machine is a defect however reliably it passes
    there. Where the DEVICE or platform is itself the behavior under test,
    route to a named profile.
19. Tests MUST be structure-insensitive and behavioral: assert what the unit
    does, not how it is built. Asserting private internals, call counts and
    order, log text, or exact message wording is forbidden UNLESS that
    string is a contract published BY THIS PROJECT — then cite in the test
    where it is published. A third party's wording is never such a contract.
    A test needing edits during a behavior-preserving refactor is a defect.
20. A test MUST be able to fail. Zero-assertion tests, assertions behind a
    skippable conditional, a constant asserted against itself, and
    assert-no-exception where the contract is a value are DEFECTS.
21. A test MUST NOT assert what a static gate already proves. Type
    conformance, lint, formatting, and schema validity belong to the
    type-checking and linting policies; re-asserting them at runtime is pure
    mass. This never reaches first-party code whose runtime JOB is to
    validate, parse, reject, or serialize — exercising a parser is testing
    behaviour, and such a test is never removable under this rule.
22. Absolute wall-clock duration, throughput, frame rate, and memory
    footprint are NEVER default-suite assertions: hardware-, load-, and
    cache-dependent, they are flaky everywhere and meaningful nowhere. Route
    them to a named profile on declared hardware, compared against a
    recorded baseline rather than a constant. This governs assertions INSIDE
    tests, not the runner-enforced timeouts of rules 8-10, which are budget
    gates; a red timeout is never excused by citing this rule.
23. Generative and property-based tests MUST run from a PINNED seed
    committed to the repository — printing a fresh random seed satisfies
    neither this rule nor rule 5. Randomized exploration belongs in a named
    profile. Any counterexample it shrinks MUST be committed as a fixed
    regression test, with or without an accompanying fix. Assertions over
    non-deterministic generated output, including model output, do not
    belong in the default suite; route them to a profile scored against a
    threshold.
24. Snapshot, golden-file, and approval tests are BOUNDED tools, for
    genuinely large structural artifacts only. Each snapshot MUST be small
    enough that its diff is reviewable, MUST be committed so that diff
    appears in the change under review, and MUST NOT be regenerated in the
    change that made its gate red. A snapshot nobody reads is a change
    detector, not coverage.
25. Coverage percentage is a FLOOR, never the target: a line can execute
    without its consequences being asserted, so a high number is fully
    compatible with a suite that asserts nothing. Treat it as a floor, not a
    ceiling to aim at. Where the stack supports it, check assertion quality
    directly — mutation analysis over CHANGED LINES is the strongest signal
    and is bounded enough to run per change — and never raise a coverage
    threshold as a substitute.
26. SUITE MASS is governed, not free. Record `suite_test_count_command` and
    review the trend at the suite review. A suite growing faster than the
    distinct failures it catches is degrading even while every test stays
    fast and green, because a test costs on every run, refactor, and review
    — not only in seconds. Compare against rule 25's signal or the
    distinct-failure count from the last review; resolve growth by
    retirement, not absorption.
27. FLAKE QUARANTINE is a named, bounded, owned lane, never a synonym for
    skipping. A non-deterministic test MAY be quarantined so it stops
    blocking merges, only under all of: recorded with an owner and an expiry
    date; still run and reported where an owner sees it; fixed or DELETED at
    that expiry. The expiry MUST be short — a week is the common default —
    and MUST NOT be extended; a second quarantine of the same test is a
    deletion. Quarantine MUST be bounded by a recorded maximum size; at that
    maximum nothing further may be quarantined until the backlog clears.
    Quarantined tests run outside the DEFAULT SUITE's budget so a hanging
    test cannot block merges — but never unbounded: they carry their own
    runner-enforced timeout recorded in
    `quarantine_mechanism_expiry_and_max_size`, because rule 8 admits no
    suite without a limit. Deleting a test at its expiry is the ONE removal
    exempt from rule 29, and requires citing the quarantine record, owner,
    and expiry date.
28. The suite MUST run to completion from a clean clone on a supported
    machine, using only the documented setup and secret mechanism. A test
    needing a credential a contributor cannot obtain that way, a
    hand-provisioned account, or a resource that will not exist next quarter
    does not belong in the default suite — route it per Suite admission.
    This governs the DEFAULT SUITE; a named profile exists precisely because
    it cannot meet this bar.
29. REMOVAL IS NEVER A ROUTE TO GREEN. A failing test MUST NOT be deleted,
    un-collected, or otherwise removed. Removing a test requires observing
    it GREEN immediately beforehand and RECORDING that run — the command and
    its actual output, dated, on the change — and the removing change MUST
    NOT be the change that made it red. When a test fails, the only lawful
    moves are fixing the production code or fixing the test, and "fixing the
    test" never means weakening an assertion so a later change can retire it
    as vacuous. Lawful grounds are enumerated in Test optimization and
    retirement; the sole exemption is a quarantine expiry under rule 27.

## Suite admission

Before adding a test or check, search for the nearest existing coverage and
record exactly one `REMOVE`, `MERGE`, `REPLACE`, or `KEEP` disposition for the
nearest control. Route distinct coverage to the cheapest sufficient layer.
Every default-lane addition MUST be budget-neutral through a recorded removal,
merge, or replacement; never raise the aggregate ceiling. The
browser-time carve-out in the AUTOMATED TEST lane below is the only exception
to "every addition" — the carve-out never raises the aggregate ceiling
either, it only relaxes the mandatory-offset requirement. Give every
retained control an owner and retention review trigger so obsolete ceremony
is removed without deleting a red test to obtain green.

Route each acceptance criterion to one lane — or to a named destination
recorded with an owner — and record the routing where the change is
reviewed. Forcing a criterion into the suite is how suites grow large,
slow, and untrusted.

The C# bridge test suite (`bridge/Unitas.Bridge.Tests`) is admitted to the
default automated test lane alongside pytest and cargo test; it is owned by the
testing owner (repository maintainers), triggered on every change, and verified
deterministically by `make verify` (via `make dotnet-test`).

1. AUTOMATED TEST — the default. Use when the criterion is objective,
   machine-decidable, expressible as a stable observable contract, and
   reproducible from a clean clone (rule 28). Most behavior lands here. A
   criterion that could land here MUST NOT be routed elsewhere;
   inconvenience is never a routing reason, and if the obstacle yields to a
   fake, a smaller fixture, or a seam (rules 6-7), this lane wins.
   A criterion measured against a PUBLISHED EXTERNAL STANDARD — a contrast
   ratio, an RFC, a wire format, a schema — belongs here even when the
   surrounding judgment is perceptual: the threshold is stable across
   redesigns, so only the taste question goes to review.

   - BROWSER-TIME BUDGET: the default-lane browser time budget is a measured
     value (declared in this policy's `RALPH-FACT: browser_budget_seconds`).
     EVERY retained browser journey — whether admitted below the budget
     or at/over it — MUST cover a distinct browser-only risk that no
     other check (unit, integration, contract, named profile) covers; the
     journey's ticket MUST name that risk and the existing check that
     fails to substitute for it. A retained journey whose distinct
     browser-only risk is replaced by a cheaper test must be retired.
     BELOW the measured budget, a new browser journey is admitted WITHOUT
     any mandatory time offset elsewhere in the lane; the
     distinct-browser-only-risk requirement above is the only
     qualification, and the cost-neutral offset rule (every admitted
     default-lane addition MUST be budget-neutral through a recorded
     REMOVE / MERGE / REPLACE) is the only experimental relaxation. AT
     or OVER the measured budget, admission requires BOTH a time offset
     elsewhere in the lane AND a distinct-risk justification naming
     the browser-only risk the retained journey covers that no other
     check covers. The aggregate ceiling (`default_budget_seconds`) is
     never raised; the rule only changes how new browser journeys are
     admitted against the ceiling.
2. HUMAN REVIEW — use when the criterion is perceptual, aesthetic,
   ergonomic, or editorial with no published standard behind it: visual
   balance, whether wording reads in the product's voice, whether a layout
   feels crowded, whether an error message actually helps. These are
   judgments, not assertions; encoding one as a constant yields a test that
   fails on every legitimate redesign and never on a genuinely bad result.
   Manual exploratory verification belongs here. Route to the
   `RALPH-REVIEW:` line of the owning policy, or to THIS policy's line when
   no policy in the project owns it. Automation MAY supply evidence for the
   judgment; it MUST NOT supply the verdict.
3. NAMED PROFILE — use when the check is repeatable and worth keeping but
   cannot meet the default suite's constraints. Qualifying categories are
   declared ONCE, in the verification policy's Gate lanes, and are not
   restated here so the two cannot drift. Routing here is invalid unless the
   same change also adds the profile as a runnable command and records it
   there with ALL FIVE fields — command, named owner, trigger or schedule,
   fails-hard-when-run, and last-run date with staleness horizon. An
   unrunnable or undeclared profile is an unrouted criterion.
4. ONE-OFF EVIDENCE — use when the verification is not repeatable and is not
   meant to be: an expiring credential, a sandbox to be torn down, a
   one-time migration, a capacity probe, a spike. State what makes it
   unrepeatable in a way still true next quarter. Perform it, record the
   dated command and actual output as evidence on the change, and do NOT
   commit it as a test. A check that cannot pass six months from now on a
   clean clone is a receipt, not a test — and filing a receipt in the suite
   makes it a scheduled failure a future agent will "fix" by deleting the
   assertion.

Three binding consequences:

* Any check whose verdict can change WITHOUT a change in this repository is
  not a default-suite test: a third party's uptime, a new security
  advisory, a package index, a certificate authority, DNS. Vendor liveness
  is a monitoring question — route it to the project's operational alerting
  with a named alert and owner. Whether our client handles the vendor's
  documented responses and failures is the automated lane against a fake,
  with a contract test in the named-profile lane to detect drift.
* When two lanes both seem to apply, the properties of the CHECK decide, not
  the convenience of the credential. A rate-limited API is a named profile
  even when the key is obtainable locally.
* No lane other than the automated one means unverified. Each carries its
  own owner and DATED evidence recorded on the change — the command and
  actual output where a command ran, the reviewer and verdict where a
  judgment was made. A criterion with no lane, no owner, and no record is a
  blocker.

## Test optimization and retirement

Optimize before changing limits, preserving the clearest test for every
contract:

1. Delete TDD scaffolding once a clearer test pins the same behavior; never
   delete the sole coverage for a live contract.
2. Collapse an integration case to a unit test when a seam expresses the
   same observable contract more cheaply.
3. Retire an end-to-end test once a deterministic integration test covers
   the same contract; keep the smallest higher-layer test for boundaries the
   lower layer cannot observe.
4. Restore parallelism by fixing order-coupling (rule 17), not by pinning
   the offending tests to serial execution.

Retirement is maintenance, never a route to green — rule 29 governs, so a
test is removed only from observed and recorded green. Subject to that, a
test MUST be removed when any of the following holds, and removal needs the
same evidence as addition — name what is no longer covered and why that is
correct:

* It asserts nothing, or its assertions cannot fail (rule 20).
* It duplicates a cheaper test's observable contract and catches no distinct
  failure of its own (rule 16).
* It pins internals, call sequences, or wording that is not a contract
  published by this project (rule 19).
* It asserts what a static gate already proves (rule 21).
* It pins a third party's behavior rather than this project's handling of it.
* It passes only under an unpinned locale, timezone, encoding, CPU count, or
  filesystem semantics (rule 18).
* Its fixture expired: an embedded date, certificate, token, or vendor
  snapshot no longer reflecting reality. Regenerate against a controlled
  clock, or retire it.
* The behaviour it covers is unreachable from any production entry point —
  delete the code, then the test.
* It passed its quarantine expiry without a fix (rule 27).
* The behavior it covered has been deleted.

A test deleted on these grounds is not lost coverage and MUST NOT be
reinstated to raise a count or percentage.

## Guard inventory

| Guard | Owner | Protected outcome | Detected condition | Claim scope | Enforcement | Retirement trigger |
|---|---|---|---|---|---|---|
| Cheapest-layer regression | Testing owner | every bug fix to behavior carries a regression test that fails on the bug and passes on the fix — a regression test runs inside the default suite and fails on the pre-fix revision | the suite report lists the test that reproduces the defect, its name encodes the regression or specification identifier, and the suite exit status | the suite report's regression-test names and the suite exit status | deterministic: make test | when a regression test moves to a named profile |
| Real-boundary set | Testing owner | browser / database / network-adapter / packaging / subprocess risks are covered at the real boundary — each test drives a gate through its public command interface | the suite report shows the gate command each test exercises, and the declared profiles cover the real-boundary risks the project has: the web lane drives the browser, the samples lane drives the packaging and the native launch, and the gate tests drive the subprocess boundary | the suite report's per-test gate command and the declared profiles' real-boundary coverage | deterministic: make test | when the tests drive the gates through an internal interface instead |
| Deterministic seam | Testing owner | the suite produces the same result on every run | the suite exits 0 on a repeated run with no network access | the suite exits 0 on a repeated run | deterministic: make test | when a test needs an external service |
| Browser budget, not cardinality | Testing owner | the default-lane browser time budget is a measured value plus a distinct-risk inventory — the web lane's 90-second browser-driver budget is recorded as `browser_budget_seconds`, and a new browser journey either fits that budget or carries a distinct-risk justification | the `browser_budget_seconds` fact declares the measured browser budget, and the web lane's driver step runs under `DRIVER_BUDGET_SECONDS` | the `browser_budget_seconds` fact and the web lane's driver-step budget | advisory: the web lane's driver step is bounded by the recorded budget while the browser lane itself is a declared non-default profile; review: at every new browser journey and at every change to the recorded budget | when the browser lane moves into the default gate |
| Narrowest observable boundary | Testing owner | tests assert at the narrowest useful boundary; exposing a private method or adding a wrapper solely to satisfy a test is a violation — each test asserts on the observable result of one gate | the test names the gate it exercises and the finding it expects, and the clean-code policy records the private-method and wrapper prohibition | the test names the gate it exercises | advisory: a reviewer decides whether a boundary is the narrowest useful one; review: at every test review | when a test-quality gate can judge the boundary |
| `suite-budget-ratchet` Suite budget ratchet | Testing owner | the suite budget does not grow without a reviewed change | the suite report records the suite duration against the recorded budget | the suite report records the suite duration | deterministic: make test | when the suite duration is measured and recorded by the gate |
| Runner-enforced timeout | Testing owner | a hung or crash-looping test cannot block the gate | the timed gate runner terminates the step's process group at its budget and the gate exits non-zero | the gate prints the terminated step and the budget it exceeded | deterministic: make test | when the test framework itself enforces a per-test limit |

## Project facts to resolve

The `RALPH-FACT:` lines below record verified project facts. Agents rely
on them when enforcing this policy and MUST keep them current as the
project evolves.

RALPH-FACT: test_command: make test
RALPH-FACT: test_command_prerequisites: none
RALPH-FACT: primary_test_framework: pytest
RALPH-FACT: secondary_test_frameworks: cargo test for the Rust crates (executed via python3 tools/verify.py cargo-test), the C# bridge console runner (bridge/Unitas.Bridge.Tests) for the UnityEngine bridge, executed as twelve shards batched at BRIDGE_TEST_SHARD_FANOUT := 3 concurrent processes that together run the whole suite (the Makefile declares BRIDGE_TEST_SHARD_COUNT := 12, BRIDGE_TEST_SHARDS := 1 2 3 4 5 6 7 8 9 10 11 12, and BRIDGE_TEST_SHARD_FANOUT := 3), the C# PlayerHost console runner (bridge/Unitas.PlayerHost.Tests), and the C# editor runner (editor/Unitas.Editor.Tests) for the editor host and the native editor ABI (default automated lane, owned by the repository maintainers); the Python tooling keeps pytest as the primary framework (executed via python3 tools/verify.py pytest, which adds -n 8 when pytest-xdist is installed)
RALPH-FACT: test_isolation_strategy: each test builds its own fixtures under the pytest tmp_path; no state is shared between tests
RALPH-FACT: io_mocking_approach: the gate runner reads the working tree and never writes outside it; tools/test_verify.py uses unittest.mock.patch.object to stub subprocess.run for the dotnet-format cache and digest tests (the patched command is `tools.verify.subprocess.run` and `tools.verify_rust_cache.subprocess.run`) and module path constants (verify.MAKEFILE, verify.POLICY_DIR, verify_perf.DEVICE_PLAYER_BINARY, and verify_benchmark paths) for isolated failure-mode tests; tools/test_verify_timed.py patches os.killpg for the timed-gate fork-sweep test; tools/test_verify_perf.py patches verify_perf.run_bounded_step to stand in for the measured command; tools/test_cla.py uses an in-memory FakeGitHub double for the GitHub API
RALPH-FACT: suite_time_budget: 7.94 seconds wall for the default suite (`make test`) on an Apple Silicon host on 2026-11-25, of which 7.27 seconds is controllable time above the recorded 0.67-second suite cost floor — the measurement each re-measurement is compared against, never a limit the gate fails on
RALPH-FACT: suite_enforced_limit: 61 seconds for the default suite (`make test`), the recorded 0.67-second suite cost floor plus the 60-second cap of rule 9, enforced by the timed gate runner in the Makefile (`python3 tools/verify.py timed test-suite 61 ...`), which terminates the suite's process group at the limit and fails the gate; the suite fails only past this limit, never because a run came in slower than the recorded measurement, and a contended overrun gets exactly one re-run
RALPH-FACT: per_test_timeout: the Rust test gate enforces a runner-level limit of 60 seconds per test binary (`RUST_TEST_BINARY_TIMEOUT_SECONDS` in `tools/verify.py`), and the C# dotnet lane enforces a runner-level limit of 110 seconds per suite shard and per standalone suite (`DOTNET_SHARD_TIMEOUT_SECONDS`, applied through `python3 tools/verify.py run-once` in the `bridge-test-shards`, `editor-test-shards`, and `dotnet-test-playerhost` targets); a binary, shard, or suite that exceeds its limit is terminated and the gate fails naming the hung step, so a hung or crash-looping test is stopped and identified instead of blocking the run until the outer 124-second `timed` group kill fires; the whole-suite limit remains the outer bound; both limits are judged on contention-adjusted time, so a step slowed by other work on the same host is not terminated for the host's load — the runner measures the host share outside the gate's own process tree, rooted at `UNITAS_GATE_ROOT_PID` and falling back to the runner's own process when that variable is unset, and grants at most the three-factor contention extension the `timed` runner already uses — while an uncontended host still terminates the step at exactly 110 seconds or 60 seconds; the `run-once` shard runner judges on that extended deadline alone: it never re-runs and applies no second contention-adjusted verdict; the Rust lane runs its test binaries at their own libtest parallelism, so the lane's heavy binaries keep the CPU their own work needs instead of competing with each other
RALPH-FACT: timeout_enforcement_mechanism: the timed gate runner (`python3 tools/verify.py timed <label> <budget-seconds> <command>`) starts every gate step in its own process group and terminates that whole group when the step passes its budget, failing the gate with exit 1; the default suite limit is 61 seconds (`make test`) and each step inside it is held to 124 seconds, so a hung or crash-looping test is stopped at the limit instead of blocking the run; a step whose attempt overruns its budget is re-run ONCE with the same budget — the runner prints `gate <label> is re-run once with the same <budget>s budget` and, when that re-run fits the budget, `gate <label> passed on the re-run` — while a step that fails with a non-zero exit code is returned at once and never re-run; the timed mechanism and its failure path are covered by the timed-gate tests in `tools/test_verify_timed.py`, and the `run-once` runner (no re-run, terminates the shard's process group at its contention-adjusted limit, names the terminated shard, exit 124) is covered by the hung-dotnet-suite tests in `tools/test_verify_timed.py`
RALPH-FACT: parallel_execution_mechanism: the default suite (`make test` -> `make test-steps`) runs `python3 tools/verify.py pytest` (which invokes `pytest -q`, adding `-n 8` when `xdist` is available) in parallel with a Rust sequence that first runs `python3 tools/verify.py cargo-test-compile` under `VERIFY_BUDGET_SECONDS` into the local `~/.cache/unitas/test-rs-<worktree key>` target dir (`cargo test --workspace --lib --tests --bins --no-run --message-format=json --target-dir ~/.cache/unitas/test-rs-<worktree key>`), writes `~/.cache/unitas/test-rs-<worktree key>/unitas-rust-test-binaries.json`, and then `python3 tools/verify.py cargo-test` under `SUITE_BUDGET_SECONDS` loads that manifest and executes without a second `--no-run`; `cargo-test` runs the compiled test binaries through a ThreadPoolExecutor (`RUST_TEST_CONCURRENCY = max(32, 2 * (os.cpu_count() or 4))`, so light-package binaries keep draining while the heavy-global cap holds player-launching binaries to twenty-four at once) with a per-package semaphore of 16 (`RUST_TEST_PACKAGE_CONCURRENCY = 16`) except the recorded heavy packages (`RUST_TEST_HEAVY_PACKAGES`), which use a per-package semaphore of 12 (`RUST_TEST_HEAVY_PACKAGE_CONCURRENCY = 12`) so a package holding many binaries drains in parallel rather than one at a time, while remaining free to overlap across heavy packages (`RUST_TEST_HEAVY_GLOBAL_CONCURRENCY = 24`) so the host runs at most twenty-four heavy binaries at once and their player-launching binaries are not starved by each other under the 60-second per-binary limit; the heavy integration binaries spend most of their wall time waiting on a build lock, a child process, or a file, so they overlap instead of queueing behind each other (at four at a time the suite needed far longer than its own window and left a third of the binaries unstarted), and the heavy caps stay below the light-package default, which the repository's own policy test asserts; `order_test_binaries` round-robins across packages (heavy packages first in the rotation, then light) so light-package binaries are not queued behind every heavy binary and can start while heavy packages are still draining; compiled Rust test binaries are staged into a local `~/.cache/unitas/rust-test-stage-<worktree key>` directory before execution when that stage keeps a binary off the workspace volume: a binary that cargo built on the workspace volume is copied or hard-linked into the stage, and a binary that already lives off the workspace volume runs where cargo built it, because copying it onto a stage on another device would move gigabytes for no benefit, and the .NET gate copies `libunitas_runtime.dylib` / `libunitas_editor_abi.dylib` into a local `REPO_ROOT/.cache/unitas/gate-native` directory so shards do not mmap those libraries from the workspace volume under contention; in `make verify`, `verify-scan-gates`, `verify-static-gates`, `verify-test-gates`, and `verify-dotnet-gates` run concurrently as four top-level sub-makes
RALPH-FACT: slow_test_report_command: pytest -q --durations=10
RALPH-FACT: suite_test_count_command: pytest --collect-only -q
RALPH-FACT: assertion_quality_check: make banned-constructs
RALPH-FACT: supported_platform_matrix: macOS on Apple Silicon (the development host where the suite runs locally, with `libunitas_runtime.dylib` wired in the Makefile's `dotnet-test-run`, `bridge-test-shards`, and `editor-test-shards` targets) and Ubuntu 24.04 Linux configured in GitHub Actions (`.github/workflows/verify.yml` runs `make verify` and `.github/workflows/cla.yml` runs `python3 tools/cla.py` on `ubuntu-24.04`, with the first remote execution of `verify.yml` not yet observed as recorded in `verification-policy.md` `ci_integration_workflow`)
RALPH-FACT: external_dependency_test_approach: none — the suite runs offline against the working tree
RALPH-FACT: clean_clone_setup_command: python3 -m pip install pytest ruff mypy detect-secrets; the Rust toolchain (cargo, clippy, and rustfmt) comes from rustup; the .NET 8.0 SDK is provisioned via dotnet-install.sh
RALPH-FACT: flake_policy: a test that fails intermittently is fixed or deleted in the same change; no test is retried to obtain a green run
RALPH-FACT: quarantine_mechanism_expiry_and_max_size: no test is deselected or quarantined and no pytest test is skipped; eight Rust tests carry an #[ignore] attribute that names the non-default lane covering it — the eight performance measurements perf_scene_load, perf_physics_step, perf_step2d, perf_particles, perf_eval, perf_frame_loop, perf_world_scale and perf_audio_refill run in the make verify-perf lane through cargo test -- --ignored — so every ignored test names its lane and none is skipped without one
RALPH-FACT: suite_review_cadence_and_owner: every policy remediation pass, owned by the repository maintainers (the project maintainers recorded in docs/ralph-workflow-policy/policy-portfolio.toml for the default lane) and evidenced in this file by the dated `### Suite review 2026-11-26` entry below
RALPH-FACT: regression_test_convention: a bug fix adds a deterministic regression test that fails on the pre-fix revision and encodes the regression or specification identifier in its test name — evidenced in tools/test_verify_timed.py (for example test_timed_gate_reaps_a_descendant_that_forks_during_the_kill_sweep and test_timed_gate_runner_is_killable_when_its_parent_blocks_sigterm), crates/unitas-asset/tests/package_compatibility_tests.rs (cmp_002_* naming specification CMP-002), and bridge/Unitas.Bridge.Tests/SceneTrailRendererTests.cs (SceneTrailRendererIsMaterialized)
RALPH-FACT: browser_budget_seconds: 90 seconds for the web lane's browser-driver step (DRIVER_BUDGET_SECONDS in tools/verify_web.py), inside the lane's 180-second default budget (DEFAULT_BUDGET_SECONDS) and its 900-second build and 600-second publish budgets; inside the driver, tools/web_lane_driver.mjs launches Google Chrome and waits at most 20 seconds for its DevTools endpoint (CHROME_START_TIMEOUT_MS) and at most 20 seconds for the navigation (NAVIGATION_TIMEOUT_MS), reads the frame deadline with a 30-second timeout (FRAME_DEADLINE_SECONDS), stops Chrome within 2 seconds (CHROME_STOP_TIMEOUT_MS), and waits at most 2 seconds for the dash marker (DASH_MARKER_TIMEOUT_MS); the lane captures the browser console log and a screenshot under target/web-lane/

### Suite review 2026-11-26

| Metric | Recorded observation | Durable source |
|---|---|---|
| Python suite count (`pytest --collect-only -q`) | 131 tests collected across `tools/test_verify.py`, `tools/test_cla.py`, and `tools/test_verify_device.py`, each asserting a distinct gate, CLA, or device-verification failure mode | `tools/test_verify.py`, `tools/test_cla.py`, `tools/test_verify_device.py` |
| Rust workspace test binaries (`python3 tools/verify.py cargo-test`) | 73 test binaries across 11 workspace package shards, 0 failed | `crates/*/tests/`, `crates/*/src/` |
| C# default-lane runners (`make dotnet-test-run`) | 12 bridge shards (`bridge/Unitas.Bridge.Tests`), `bridge/Unitas.PlayerHost.Tests`, and batched editor shards (`editor/Unitas.Editor.Tests`), 0 failed | `bridge/Unitas.Bridge.Tests/`, `bridge/Unitas.PlayerHost.Tests/`, `editor/Unitas.Editor.Tests/` |
| Admitted / retired / duplicates / conflicts / quarantine | 4 size-gate tests admitted in `tools/test_verify.py:1686-1783`; 0 tests retired; 0 uncertain duplicates flagged under rule 16; 0 rule conflicts; 0 quarantined or skipped default-lane tests (7 Rust `#[ignore]` tests remain routed to `make verify-perf`, and the CoreCLR boot test in `crates/unitas-dotnet/tests/host.rs` now runs in the default lane) | this suite review entry and `tools/test_verify.py` |

Three prerequisite facts exist and are NOT interchangeable:
`clean_clone_setup_command` is the one-time bootstrap taking a fresh clone
to a runnable state (rule 28); `test_command_prerequisites` records only
what `test_command` needs BEYOND that bootstrap, and is `none` when the
bootstrap suffices; the verification policy's `gate_prerequisites` covers
the whole gate, of which the suite is one step.

Named non-default profiles are recorded once, in the verification policy's
`required_verification_profiles`. Do not duplicate that list here.

## AI execution instructions

This section is the testing-specific procedure only. The five generic
rules (truthful evidence, fail-closed verification, bounded execution,
no weakening of checks, explicit unverified-claim reporting), the
precedence over domain policies, the selective-applicability rule,
and the claim-scope rule are owned by the kernel starter
(`execution-kernel.md`) and MUST be loaded from there — do not
re-derive them here.

Work this order on every change. Each step names the rule that governs it;
follow the rule, do not re-derive it.

1. ROUTE every acceptance criterion through Suite admission, and state each
   lane by name, before writing any test.
2. NAME the distinct failure, the nearest existing test, and the search
   performed (rule 16). When uncertain, add the test.
3. ISOLATE: mock real I/O and pin every ambient dependency the test does not
   own — clock, timezone, locale, encoding, seed (rules 6, 7, 18, 23).
4. PREFER existing helpers, fixtures, and utilities; do not add a testing
   dependency the existing stack can express.
5. RETIRE superseded coverage in the same change, only from recorded green,
   saying what went and why (rules 29 and Test optimization and retirement).
6. RUN every `RALPH-COMMAND:` gate below.
7. UPDATE this policy when the test command, framework, isolation strategy,
   mocking approach, parallelism mechanism, profile set, or budget changes.

## High-churn evidence (B8)

Volatile reports (per-run test logs, mutation-analysis dumps, flaky-test
quartile charts, generated coverage HTML, snapshot diffs from a clean
clone) and large generated inventories (per-file generated coverage
JSON, every test's last-failure timestamp) go to ignored paths under
`/tmp` or to CI artifacts. Commit only compact, deterministic,
human-reviewable baselines whose diffs carry meaning: the
`browser_budget_seconds` fact, the `suite_test_count_command`, the
recorded suite review with its dated evidence, and a per-change
mutation score on the changed lines. A reviewer who pulls the change
must see a single small diff against a known baseline, not a thousand-
line inventory of auto-generated noise.

An agent MUST NOT:

* Default to white-box tests coupled to private internals (rule 19).
* Assert a subjective judgment — visual balance, tone, "feels right" — as a
  machine constant instead of routing it to human review.
* Commit a check depending on an expiring credential, a temporary sandbox,
  or a hand-provisioned resource as a default-suite test (rule 28).
* Add a test catching no failure an existing test catches, or that cannot
  fail at all (rules 16, 20).
* Take ANY action whose effect is that a previously-executing assertion no
  longer runs or no longer fails. This includes, and is not limited to:
  skipping, xfail, conditional skipif, deselection by name or marker,
  un-collection, renaming a file out of collection, DELETING THE TEST,
  runner-level rerun or retry configuration, reducing parallelism to mask
  order-coupling, lowering a coverage threshold, and raising, disabling, or
  removing a time limit. The general rule, scope, and lawful-past-the-red-
  gate test are owned by `execution-kernel.md` §Kernel rules; this list
  extends that rule with the test-specific mechanisms a tester can take to
  defeat an assertion, and is not a second source of truth. Retirement is
  the only lawful removal, and only from green (rule 29).
* Treat quarantine as a destination; its expiry is never extended (rule 27).
* Introduce wall-clock sleeps or uncontrolled external I/O.

## Verification

Run every gate below before claiming a change complies with this policy.

RALPH-COMMAND: make test
RALPH-REVIEW: review the suite for tests that catch no distinct failure, tests that cannot fail, criteria misrouted into automation instead of human review, order-coupled tests, expired fixtures, and quarantined tests past expiry; evidence: dated suite review recording the test count, the distinct-failure count this suite can catch, tests admitted, tests flagged as uncertain duplicates under rule 16, tests retired with the green run that authorized each removal, rule conflicts recorded since the last review, and quarantine status; owner: the named person or team recorded in the suite_review_cadence_and_owner fact

Expected result: a deterministic suite finishing inside its enforced
budget. On failure report the failing test names and the category —
assertion, collection error, timeout, environmental. A `timeout` is a HARD
failure: fix the slow test (rules 7, 10), never the budget.

The suite review above certifies the judgment no runner can make: whether
each test still earns its place. Rules 16, 19, 20, 21, 26 and Suite
admission depend on it, so it runs on the cadence in
`suite_review_cadence_and_owner`, and a review older than that cadence is
itself a finding. A green gate does not substitute for it — a suite of
worthless tests passes every gate this policy can automate.

## Exceptions

A narrower scope (e.g. no negative tests for purely declarative YAML
schemas) requires a documented reason in this section, the scope of
the exception, and the owner of the exception. Exceptions expire at the
next policy review; an expired exception without an updated reason
is treated as a violation.

## Maintenance triggers

Review this policy in the same workflow as any of:

* The test framework, runner, or command changes.
* A new test layer is introduced, or a named profile is added or retired.
* The isolation strategy, mocking approach, or fake-injection pattern
  changes.
* The suite budget, per-test timeout, timeout enforcement, or parallel
  execution mechanism changes.
* The verification policy's gate budget changes — the suite budget is drawn
  from it, so a change there restates the ceiling here.
* The count from `suite_test_count_command` grows without a matching growth
  in the distinct failures the suite catches.
* A test is quarantined, or a quarantined test reaches its expiry.
* The recorded suite review is older than its cadence.
* Coverage thresholds, assertion-quality checks, or other quality bars
  change.
* The supported platform matrix changes.
* A test dependency is added or replaced.

## Research basis

* publisher: Google Testing Blog / Google Engineering Practices
  title: "Just Say No to More End-to-End Tests"
  http: https://testing.googleblog.com/2015/04/just-say-no-to-more-end-to-end-tests.html
  review date: 2026-07-11

* publisher: Google Testing Blog
  title: "Flaky Tests At Google and How We Mitigate Them"
  http: https://testing.googleblog.com/2016/05/flaky-tests-at-google-and-how-we.html
  review date: 2026-07-11

* publisher: Martin Fowler
  title: "Test Pyramid"
  http: https://martinfowler.com/bliki/TestPyramid.html
  review date: 2026-07-11

* publisher: Kent C. Dodds
  title: "The Testing Trophy and Testing Classifications"
  http: https://kentcdodds.com/blog/the-testing-trophy-and-testing-classifications
  review date: 2026-07-14

* publisher: Pearson / Kent Beck
  title: "Test-Driven Development: By Example"
  http: https://www.pearson.com/en-us/subject-catalog/p/test-driven-development-by-example/P200000009421/9780321146533
  review date: 2026-07-12

* publisher: Kent Beck
  title: "Test Desiderata"
  http: https://testdesiderata.com/
  review date: 2026-08-08

* publisher: O'Reilly / Software Engineering at Google
  title: "Testing Overview"
  http: https://abseil.io/resources/swe-book/html/ch11.html
  review date: 2026-08-08

* publisher: O'Reilly / Software Engineering at Google
  title: "Test Doubles"
  http: https://abseil.io/resources/swe-book/html/ch13.html
  review date: 2026-08-08

* publisher: Martin Fowler
  title: "Eradicating Non-Determinism in Tests"
  http: https://martinfowler.com/articles/nonDeterminism.html
  review date: 2026-08-08

* publisher: Google Research
  title: "State of Mutation Testing at Google"
  http: https://research.google/pubs/state-of-mutation-testing-at-google/
  review date: 2026-08-08

## Portfolio ownership

Shared admission, composition, aggregate-budget, evidence, exception, and
lifecycle rules are owned by `policy-portfolio.toml`; they are not repeated
here. This file owns only its domain-specific observable outcomes, verified
facts, commands, and review triggers. Amendments update the effective portfolio
while its mandatory outcomes remain protected.

## Living document contract

This policy is a living document. Keep its domain-specific facts, commands,
requirements, and review triggers aligned with verified project reality.
Shared amendment admission and retention are governed once by
`policy-portfolio.toml`; generic rule protection and non-weakening are
governed by `execution-kernel.md §Kernel rules`.

## Ralph markers

* Policy id: `<!-- ralph-policy-id: testing-policy.md -->`
* Schema version: `<!-- ralph-policy-schema: v7 -->`

## Visual design evidence

An appearance assertion (CSS/class/style/DOM) is NOT evidence of design quality. Design proof requires captures graded visually via the criterion 8 verdict.

Criterion 8 verdict authority: a capture-backed criterion 8 verdict is agent-produced evidence and does not close the design review lane; the named human review verdict remains required.

Appearance assertions may protect implementation details and accessibility behaviour, but they must not be submitted as visual design proof. Tests and development results must identify the capture set and the visual verdict that supports a UI plan item.

RALPH-FACT: visual_verdict_artifact: tools/approved_gpu_reference.bmp (the committed 320x240 24-bit BMP GPU reference baseline compared by tools/verify_device.py compare_bmp_files at DEFAULT_TOLERANCE = 4.0) and the committed S8 BMP reference baselines under samples/marble-rush/References/ (s8_title_checkpoint.bmp, s8_arena_countdown.bmp, s8_arena2_countdown.bmp, s8_arena3_countdown.bmp, s8_arena_x5_checkpoint.bmp, s8_results_gold_checkpoint.bmp, s8_quality_low.bmp, s8_quality_medium.bmp, s8_quality_high.bmp, verified by make verify-samples); no Ralph criterion-8 web/DOM design_verdict artifact is active because the person-facing editor UI is not yet built
RALPH-FACT: visual_capture_handle: python3 tools/verify_device.py --compare <actual.bmp> <reference.bmp> [--tolerance <float>] (and python3 tools/verify_device.py --actual <capture.bmp>, which captures target/device-lane/actual_gpu_frame.bmp via target/debug/unitas-player --capture-reference and compares it against tools/approved_gpu_reference.bmp), alongside headless offscreen wgpu render-graph capture in crates/unitas-runtime/src/presenter.rs and make verify-samples
RALPH-FACT: design_capture_command: python3 tools/verify_device.py --compare tools/approved_gpu_reference.bmp tools/approved_gpu_reference.bmp (for GPU reference comparison in make verify-device; full device capture runs via make verify-device and sample checkpoint comparison via make verify-samples)
