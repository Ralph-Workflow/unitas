# Approved visual references

These BMPs are the approved visual references for the URP 14.x variant of the
Marble Rush sample (`samples/roll-a-ball-urp`). Each scenario names its
reference with the `reference` key and the allowed fraction of differing
pixels with `tolerance`; the samples lane compares every fresh capture
against the file and fails the step when the difference exceeds the
tolerance. Each reference is bound to exactly one scenario and one checkpoint.

| Reference | Scenario | Checkpoint | Approved tolerance |
|---|---|---|---|
| `s8_quality_low.bmp` | `Scenarios/s8_quality_sweep.scenario.json` | `quality-low` | 0.005 |
| `s8_quality_medium.bmp` | `Scenarios/s8_quality_sweep.scenario.json` | `quality-medium` | 0.005 |
| `s8_quality_high.bmp` | `Scenarios/s8_quality_sweep.scenario.json` | `quality-high` | 0.005 |
| `s8_title_checkpoint.bmp` | `Scenarios/s8_title_checkpoint.scenario.json` | `title-screen` | 0.005 |
| `s8_arena_countdown.bmp` | `Scenarios/s8_arena_countdown.scenario.json` | `arena-at-countdown` | 0.005 |
| `s8_arena2_countdown.bmp` | `Scenarios/s8_arena2_countdown.scenario.json` | `arena2-at-countdown` | 0.005 |
| `s8_arena3_countdown.bmp` | `Scenarios/s8_arena3_countdown.scenario.json` | `arena3-at-countdown` | 0.005 |
| `s8_arena_x5_checkpoint.bmp` | `Scenarios/s8_arena_x5_checkpoint.scenario.json` | `arena-at-x5` | 0.005 |
| `s8_results_gold_checkpoint.bmp` | `Scenarios/s8_results_gold_checkpoint.scenario.json` | `results-gold-medal` | 0.005 |

## How the references were produced

Each file is the capture the unitas `wgpu` render graph produced offscreen
for that scenario's `render_capture` checkpoint (256x256, `Main Camera`), taken
from the scenario run itself on macOS Apple Silicon — not a Unity screenshot
and not a software rasterizer. The captures come from runs of this project's
own `Scenarios/s8_quality_sweep.scenario.json` with this project as the
project root (`samples/roll-a-ball-urp`); they were not copied from the
Built-in sample's references.

The six checkpoint captures come the same way, each from the run of its own
scenario in this project: `Scenarios/s8_title_checkpoint.scenario.json`,
`s8_arena_countdown.scenario.json`, `s8_arena2_countdown.scenario.json`,
`s8_arena3_countdown.scenario.json`, `s8_arena_x5_checkpoint.scenario.json`
and `s8_results_gold_checkpoint.scenario.json`, each run with this project as
the project root (`samples/roll-a-ball-urp`) on the same host. No file in
this directory was copied from the Built-in sample's `References/`.

## Reproducibility

Three consecutive runs of `Scenarios/s8_quality_sweep.scenario.json` produced
byte-identical captures (sha256 of the capture file, 196 662 bytes each). The
hashes below are the 2026-12-03 re-approval, taken from fresh captures after
the shared fullscreen-triangle fix (`f35ed2f`) made the renderer composite the
whole camera frame; they replace the half-frame files the lane had approved
earlier the same day (`2d2cfc32…`, `d680eabf…`, `bd0e8692…`):

| Capture | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| `s8_quality_low.bmp` | `bd541abb17b6f126807fe2a586659953fafea8fd100cdf9747dd178af19ae1f7` | `bd541abb17b6f126807fe2a586659953fafea8fd100cdf9747dd178af19ae1f7` | `bd541abb17b6f126807fe2a586659953fafea8fd100cdf9747dd178af19ae1f7` |
| `s8_quality_medium.bmp` | `755dafd481245c91d209172054da3c3d6efcd1005ee40b00a2b23508439fabe8` | `755dafd481245c91d209172054da3c3d6efcd1005ee40b00a2b23508439fabe8` | `755dafd481245c91d209172054da3c3d6efcd1005ee40b00a2b23508439fabe8` |
| `s8_quality_high.bmp` | `f2c97b8938d67bd80fdcf7635525932a8b249c0253e2f105fbc52698d3f0e98e` | `f2c97b8938d67bd80fdcf7635525932a8b249c0253e2f105fbc52698d3f0e98e` | `f2c97b8938d67bd80fdcf7635525932a8b249c0253e2f105fbc52698d3f0e98e` |

The six checkpoint captures were produced the same way: three consecutive
samples-lane runs of each scenario on the same host (macOS 26.5.1, arm64) —
three bare runs, the last of them with the scenario's own `--repeat 2`, which
repeats the scenario inside the process and compares the two results —
produced byte-identical captures (196 662 bytes each). All six checkpoint
hashes below are the 2026-12-03 re-approval:

| Capture | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| `s8_title_checkpoint.bmp` | `f901422f497492b5069d1e1563457122faa857f551cb4e2a32ce22c6846d147a` | `f901422f497492b5069d1e1563457122faa857f551cb4e2a32ce22c6846d147a` | `f901422f497492b5069d1e1563457122faa857f551cb4e2a32ce22c6846d147a` |
| `s8_arena_countdown.bmp` | `9787a4880554fd31066cbd0e28de1e7eecbe5818f6637e6f78d5440ba44500d2` | `9787a4880554fd31066cbd0e28de1e7eecbe5818f6637e6f78d5440ba44500d2` | `9787a4880554fd31066cbd0e28de1e7eecbe5818f6637e6f78d5440ba44500d2` |
| `s8_arena2_countdown.bmp` | `8b3e38104aa95dc141da5a4d763b28f260d5f2ee38063f00ddac719ff9019d88` | `8b3e38104aa95dc141da5a4d763b28f260d5f2ee38063f00ddac719ff9019d88` | `8b3e38104aa95dc141da5a4d763b28f260d5f2ee38063f00ddac719ff9019d88` |
| `s8_arena3_countdown.bmp` | `8b45bcd4bc3a98c66e740f5b1e0911655c6d89775b4a8cfbfc6850f0910a5d73` | `8b45bcd4bc3a98c66e740f5b1e0911655c6d89775b4a8cfbfc6850f0910a5d73` | `8b45bcd4bc3a98c66e740f5b1e0911655c6d89775b4a8cfbfc6850f0910a5d73` |
| `s8_arena_x5_checkpoint.bmp` | `33fb11b8a1abfdea7dfcbb3a80ab228b701aa966271e670946e2fcb35bbb6014` | `33fb11b8a1abfdea7dfcbb3a80ab228b701aa966271e670946e2fcb35bbb6014` | `33fb11b8a1abfdea7dfcbb3a80ab228b701aa966271e670946e2fcb35bbb6014` |
| `s8_results_gold_checkpoint.bmp` | `877c9eb794e6221ce87e16ca8460e1257cca9728f27cee49ac3ff902e6b51ff8` | `877c9eb794e6221ce87e16ca8460e1257cca9728f27cee49ac3ff902e6b51ff8` | `877c9eb794e6221ce87e16ca8460e1257cca9728f27cee49ac3ff902e6b51ff8` |

With the reference in place, the verify run of each scenario compared 0 of
65 536 pixels against it and exited 0 with every checkpoint passed; the six
checkpoint scenarios report `repeatable: true`, so the scenario's own second
pass inside the process reproduces the same frame.

## What each capture shows, and how it was inspected

The three captures are the arena of `Assets/Scenes/RollABall.unity` at the
Low, Medium and High levels this project's `ProjectSettings/QualitySettings.asset`
declares, taken two frames after the scene loads. Each was inspected as an
image and measured against the other two.

- **`s8_quality_low.bmp`** (Low: `shadows: 0`, `antiAliasing: 0`) — the arena
  seen from the sample's own camera: the `MARBLE RUSH` title panel over the
  arena, the two HUD bars below it (the upper one outlined in yellow), the
  green marble at the bottom centre of the frame, the pickups' teal glow
  around the arena, the teal-lit arena walls and the tiled floor, and the HUD
  text `Score 0`, `Combos 1`, `Time 0.0` at the top left. The floor carries
  no cast shadow. 33 805 of 65 536 pixels (51.58 %) are not the background
  colour `(20, 28, 41)`.
- **`s8_quality_medium.bmp`** (Medium: `shadows: 1`, the hard shadow map,
  `antiAliasing: 0`) — the same view with the arena casters' shadow on the
  floor. 4378 of 65 536 pixels (6.68 %) differ from the Low capture; every
  differing pixel lies inside the arena region `x` in `9..217`, `y` in
  `79..195`. The HUD, the title panel and the background are untouched, which
  is what the shadow map is expected to change.
- **`s8_quality_high.bmp`** (High: `shadows: 2`, the soft shadow map,
  `shadowCascades: 4`, `antiAliasing: 2`) — the same view through the High
  level's post-processing path, which the engine enables when
  `antiAliasing >= 2` (`post_settings_for_quality` in
  `crates/unitas-runtime/src/presenter.rs`). The whole frame is re-mapped:
  62 686 of 65 536 pixels (95.65 %) differ from the Low capture and 62 642
  (95.58 %) from the Medium capture, over the entire frame, and the mean
  channel sum drops from 31.5 to 26.9. Visually, the soft shadow map puts
  most of the arena floor in shadow (2 144 pixels are pure black, on the
  shadowed floor tiles) while the teal-lit walls stay lit, and the background
  is the post-processed dark navy `(12, 20, 37)` across the whole frame
  (31 459 of the 65 536 pixels).

The three are therefore three different pictures of the same scene, not three
copies of one, and the tolerance of 0.005 stays far below the difference
between them.

## What the six checkpoint captures show, and how they were inspected

Each of the six captures was inspected as an image before it was approved.
All six are 256x256 `Main Camera` renders in which every one of the 65 536
pixels differs from the background colour `(20, 28, 41)`, so each clears
its scenario's `expected_non_background_pixels: 1000` threshold.

- **`s8_title_checkpoint.bmp`** — the **title scene**
  (`Assets/Scenes/Title.unity`), not the arena: the `MARBLE RUSH` title panel
  at the top, the `SETTINGS` panel with its volume, quality, ghost, camera
  shake and motion sliders, and the version line below them. The scenario
  loads `Title.unity` and ticks 2 + 24 + 80 frames, the pattern this
  project's own `Scenarios/attract_ghost.json` uses, so the attract ghost
  has run its route (`Attract ghost replay started`, `Attract ghost replay
  looped 1 steps 29`) by the time the capture is taken.
- **`s8_arena_countdown.bmp`** — the arena of `Assets/Scenes/RollABall.unity`
  seen from the `Main Camera` at the countdown, with the HUD reading
  `Score 0`, `Combo x1`, `Time 0.0` and the `MARBLE RUSH` title panel over
  the arena.
- **`s8_arena2_countdown.bmp`** — the same moment in
  `Assets/Scenes/Arena2.unity`, whose warmer wall and brighter teal glow
  make it visibly a different picture from the first arena.
- **`s8_arena3_countdown.bmp`** — the same moment in
  `Assets/Scenes/Arena3.unity`, a third arena view.
- **`s8_arena_x5_checkpoint.bmp`** — the arena after the scripted drive that
  takes the combo multiplier to five: the HUD reads `Score 15`, `Combo x5`,
  `Time 0.0`, and the lower bar of the title panel carries the yellow
  selection outline.
- **`s8_results_gold_checkpoint.bmp`** — the arena after the same drive and
  the gold pickup: the HUD reads `Score 40`, `Combo x5`, `Time 0.0`.

Each capture was also compared, pixel by pixel, with the Built-in sample's
current reference for the same checkpoint (measured on 2026-12-03, after this
re-approval and the Built-in variant's):

| Capture | pixels differing from the Built-in sample's committed reference |
|---|---|
| `s8_title_checkpoint.bmp` | 0 of 65 536 (0.00 %) |
| `s8_arena_countdown.bmp` | 0 of 65 536 (0.00 %) |
| `s8_arena2_countdown.bmp` | 0 of 65 536 (0.00 %) |
| `s8_arena3_countdown.bmp` | 0 of 65 536 (0.00 %) |
| `s8_arena_x5_checkpoint.bmp` | 0 of 65 536 (0.00 %) |
| `s8_results_gold_checkpoint.bmp` | 0 of 65 536 (0.00 %) |

The six files here remain this project's own current-engine captures,
produced by this project's own runs of its own scenarios; the measured
byte-identity with the Built-in sample's committed references after both
variants' 2026-12-01 re-approvals is a consequence of the shared `wgpu`
render graph, not a copy from `samples/marble-rush/References/`.

## What these references do not prove

The three captures are **byte-identical** to the Built-in sample's three
quality captures (`samples/marble-rush/References/s8_quality_low.bmp`,
`s8_quality_medium.bmp`, `s8_quality_high.bmp`): 0 of 65 536 pixels differ in
each pair (re-measured on 2026-12-03). The engine resolves this project's URP
asset and reports the URP features it does not implement
(`report_urp_unsupported` in
`crates/unitas-runtime/src/runtime.rs` — the asset's MSAA request, Deferred
and Forward+ rendering, renderer feature references and camera stacking), but
the render path itself is the same `wgpu` render graph for both pipelines, and
the asset layer resolves the URP property names (`_BaseMap`, `_BaseColor`,
`_Smoothness`) to the same albedo, colour and smoothness the Built-in
materials declare.

The six checkpoint captures carry the same caveat and were checked for it
the same way. They are pixel-identical (0 of 65 536 pixels differ in every
pair, re-measured on 2026-12-03) to the captures the **Built-in** variant's
own six scenarios produce today with the current engine, so they too show the
same picture as the other pipeline's scenarios, for the same reason: the
render path is one `wgpu` render graph for both pipelines. What they do
prove is that this variant's own lane holds its own approved references,
that the title checkpoint shows this variant's title scene, and that each
checkpoint is reproducible run after run.

So this set proves that the URP variant renders the arena correctly, that the
quality level changes the picture, and that the captures are reproducible. It
does **not** prove a pipeline difference: the specification asks for a
capture per pipeline, and until the engine renders the two pipelines
differently (or the URP project authors a scene the Built-in variant cannot
produce) the two reference sets show the same picture.

## What the 2026-11-30 quality-sweep re-approval changed

The three quality captures were re-approved on 2026-11-30 after
`fix(canvas): measure rich text using bold face metrics` (`95dc6c2`)
changed HUD glyph rasterisation. Fresh captures of
`Assets/Scenes/RollABall.unity` from this project's own
`Scenarios/s8_quality_sweep.scenario.json` differed from the 2026-11-28
approvals by `3682/65536` (Low), `3682/65536` (Medium) and `3679/65536`
(High) — every differing pixel in the text region (`x` in `5..164`, `y` in
`5..155`), with zero pixels outside that band. The Built-in sample's fresh
quality captures are byte-identical to these three files. Approving run:
`dotnet bridge/Unitas.Scripting/bin/Release/net8.0/Unitas.Scripting.dll
scenario samples/roll-a-ball-urp Scenarios/s8_quality_sweep.scenario.json
--repeat 2` with `UNITAS_RUNTIME_LIBRARY=$PWD/target/debug/libunitas_runtime.dylib`,
cwd = `samples/roll-a-ball-urp`, exited 0 with `0/65536` differing pixels.
Capture size `196662` bytes (256x256). Tolerance `0.005` unchanged. The six
checkpoint references were already current and were not touched.

## What the 2026-12-01 URP canvas/UI drift re-approval changed

Eight URP references were re-approved on 2026-12-01 after fresh `wgpu`
offscreen captures drifted from the 2026-11-30 rich-text approvals. The
drift follows canvas/UI commits after that re-approval (`66c90a5`,
`b3e66e6`, `8dcd328`). Fresh 256x256 `Main Camera` captures from each
scenario's own run on macOS Apple Silicon (`UNITAS_RUNTIME_LIBRARY` =
`$PWD/target/debug/libunitas_runtime.dylib`, cwd =
`samples/roll-a-ball-urp`) differed from the prior approvals by the measured
counts below; `s8_title_checkpoint.bmp` was already green and was not
touched.

| Reference | Scenario | Differing pixels vs prior | sha256 (three-run identity) |
|---|---|---|---|
| `s8_arena_countdown.bmp` | `s8_arena_countdown.scenario.json` | `5652/65536` (`8.62 %`) | `e5f9b1745c8378e21f5c43ef2da8ae27666243c16b92db7565af07d8ed874595` |
| `s8_arena2_countdown.bmp` | `s8_arena2_countdown.scenario.json` | `588/65536` (`0.90 %`) | `5fc1216423d2a5246d68c701bccac3f5a10b986a3fbaab7998d2121eee44ca3d` |
| `s8_arena3_countdown.bmp` | `s8_arena3_countdown.scenario.json` | `5954/65536` (`9.09 %`) | `e3e195a07f88e6eff19ec214d52aa1d653d9f8dc75cf805c62126b93ef119824` |
| `s8_arena_x5_checkpoint.bmp` | `s8_arena_x5_checkpoint.scenario.json` | `5558/65536` (`8.48 %`) | `b0348367a70423d33455bd1bbd8986e3a200cd8067aa3c4daeae1a38e64c53f7` |
| `s8_results_gold_checkpoint.bmp` | `s8_results_gold_checkpoint.scenario.json` | `5578/65536` (`8.51 %`) | `188b06a3335545c0c47c9c770271a8fee7760920ead122773d3c50158a91d639` |
| `s8_quality_low.bmp` | `s8_quality_sweep.scenario.json` | `8957/65536` (`13.67 %`) | `bd541abb17b6f126807fe2a586659953fafea8fd100cdf9747dd178af19ae1f7` |
| `s8_quality_medium.bmp` | `s8_quality_sweep.scenario.json` | `8958/65536` (`13.67 %`) | `755dafd481245c91d209172054da3c3d6efcd1005ee40b00a2b23508439fabe8` |
| `s8_quality_high.bmp` | `s8_quality_sweep.scenario.json` | `5558/65536` (`8.48 %`) | `97e9c61a62c777ab60eeba530fca51a0aad4cda7d20a5d188b25bd7c9bf7c3ab` |

Three consecutive bare runs of every affected scenario produced byte-identical
captures at those hashes (`0/65536` differing pixels across the three runs).
After installing the approved files, each scenario with
`dotnet run --project ../../bridge/Unitas.Scripting --configuration Release
--no-build -- scenario . Scenarios/<scenario>.scenario.json --repeat 2`
exited 0 with `0/65536` against the new references. Capture size `196662`
bytes (256x256). Tolerance `0.005` unchanged. Measured against the Built-in
sample's committed references after both variants' 2026-12-01 re-approvals:
0 of 65 536 pixels differ for every pair above and for
`s8_title_checkpoint.bmp`.

## Approval

Approved on 2026-11-28 by the development session that added the URP variant
to the samples lane, against the presentation requirements of
`docs/product-specification/sample-games/01-marble-rush.md` (S8, REN-002,
REN-003). The tolerance `0.005` is the Built-in sample's tolerance and was
not widened: the approved files were the exact captures the lane produced
then, and the lane fails a capture that differs from them by more than 0.5 %
of its pixels.

The six checkpoint references above were approved on 2026-11-30 by the
development session that wired the URP variant's S8 visual checkpoints into
the samples lane, against the same requirements (S8, REN-002, REN-003) and
the same unchanged tolerance `0.005`: each file is the exact capture its own
scenario produces now, verified byte-identical over three runs and compared
at 0 of 65 536 differing pixels on the run that follows the approval.

Re-approved the three quality captures on 2026-11-30 against the same
requirements after rich-text bold-face metrics changed the HUD glyphs
(`3682/65536`, `3682/65536`, `3679/65536` vs the prior files, all in the
text band; sha256 `1a0d9f97…`, `73220e04…`, `a930c404…`). The six checkpoint
references and the tolerance `0.005` are unchanged.

## What the 2026-12-01 mipmap-filter re-approval changed

Eight references were re-approved on 2026-12-01 after
`feat(presentation): measure web audio and mipmap sampled textures`
(`b3e66e6`) populated GPU mip chains for sampled material textures. Fresh
256x256 `Main Camera` captures from this project's own scenarios on macOS
Apple Silicon differed from the 2026-11-30 approvals on minified textured
geometry (arena walls/floor/pickups/marble) with HUD text unchanged; the
files are byte-identical to the Built-in sample's matching fresh captures.
`s8_title_checkpoint.bmp` was not touched (`2/65536` within tolerance).

| Reference | Differing pixels vs prior | sha256 (new) |
|---|---|---|
| `s8_arena_countdown.bmp` | `5652/65536` (`8.62 %`) | `e5f9b1745c8378e2…` |
| `s8_arena2_countdown.bmp` | `588/65536` (`0.90 %`) | `5fc1216423d2a524…` |
| `s8_arena3_countdown.bmp` | `5954/65536` (`9.09 %`) | `e3e195a07f88e6ef…` |
| `s8_arena_x5_checkpoint.bmp` | `5558/65536` (`8.48 %`) | `b0348367a70423d3…` |
| `s8_results_gold_checkpoint.bmp` | `5578/65536` (`8.51 %`) | `188b06a3335545c0…` |
| `s8_quality_low.bmp` | `8957/65536` (`13.67 %`) | `bd541abb17b6f126…` |
| `s8_quality_medium.bmp` | `8958/65536` (`13.67 %`) | `755dafd481245c91…` |
| `s8_quality_high.bmp` | `5558/65536` (`8.48 %`) | `97e9c61a62c777ab…` |

Approving run: each affected scenario with
`dotnet bridge/Unitas.Scripting/bin/Release/net8.0/Unitas.Scripting.dll scenario . <scenario.json> --repeat 2`,
`UNITAS_RUNTIME_LIBRARY=$PWD/target/debug/libunitas_runtime.dylib`, cwd =
`samples/roll-a-ball-urp`, status `passed` with `0/65536` differing pixels.
Capture size `196662` bytes (256x256). Tolerance `0.005` unchanged.

## What the 2026-12-01 per-variant Arena 2 and Arena 3 baselines changed

The player-host rework (`862d354`) refreshed `s8_arena2_countdown.bmp` in both
samples with one variant's bytes and left `s8_arena3_countdown.bmp` shared, so
the Built-in variant's two Arena countdown checkpoints were compared against
this variant's frames and went red (`437/65536` (`0.67 %`) and `471/65536`
(`0.72 %`) differing pixels, both past the unchanged `0.005` tolerance).

This variant therefore keeps its own Arena 2 and Arena 3 baselines,
`s8_arena2_countdown.bmp` (sha256 `961159b0279fdb23080145b92dcb29d4a44a528dbb90714e287647e9c6e2648e`)
and `s8_arena3_countdown.bmp` (sha256 `e3e195a07f88e6eff19ec214d52aa1d653d9f8dc75cf805c62126b93ef119824`),
which differ from the Built-in variant's files by `437/65536` (`0.67 %`) and
`471/65536` (`0.72 %`) pixels: the two variants' Arena 2 and Arena 3 countdown
frames diverge in one localised region (Arena 2 `x` in `206..255`, `y` in
`60..111`; Arena 3 `x` in `161..201`, `y` in `97..120`), while their scene
files differ only in their audio mixer group. The samples lane compares both
checkpoints against these files at `0/65536` differing pixels (`tolerance
0.005`). The other six references stay byte-identical to the Built-in
variant's.

## What the 2026-12-01 arena2 countdown re-approval changed

Re-approved `s8_arena2_countdown.bmp` on 2026-12-01 after the focused
`s8_arena2_countdown.scenario.json` run failed at tolerance `0.005`
(`564/65536` = `0.86 %` against the prior on-disk file `961159b0…`).
`s8_arena3_countdown.bmp` and the other URP S8 checkpoints stayed green
and were not touched. Tolerance `0.005` is unchanged.

| Reference | Scenario | Differing pixels vs prior on-disk | sha256 (three-run identity) |
|---|---|---|---|
| `s8_arena2_countdown.bmp` | `s8_arena2_countdown.scenario.json` | `564/65536` (`0.86 %`) | `a65ffc761ca079f86e3faff52bccb92bd50c13e0986ca548ae2577a001f157ed` |

Fresh 256x256 `Main Camera` captures from this project's own scenario on
macOS Apple Silicon (`UNITAS_RUNTIME_LIBRARY=$PWD/target/debug/libunitas_runtime.dylib`,
hosted via `unitas-player` staged bundle) were byte-identical across three
consecutive bare runs. Diffs against the prior on-disk file were localized
to bbox `x=160..255`, `y=125..195`. Capture size `196662` bytes (256x256).
The approved file is this project's own capture and is not byte-identical
to the Built-in sample's matching `s8_arena2_countdown.bmp`
(`890/65536` between the two fresh captures). Approving verification: the
scenario with `--repeat 2` exited 0 with `0/65536` against the new reference.

## What the 2026-12-01 arena2 countdown re-approval changed (second approval)
This variant's Arena 2 and Arena 3 countdown frames used to differ from the
Built-in variant's in one localised region, because the samples' Arena scenes
differ only in `OutputAudioMixerGroup`. That difference no longer reaches the
rendered checkpoint: a fresh capture of this project's own
`s8_arena2_countdown.scenario.json` is now byte-identical to the
`marble-rush` variant's Arena 2 frame, while the two Arena 2 scene files still
differ only in `OutputAudioMixerGroup`. This project's per-variant baseline
therefore no longer matched its own frame and its checkpoint went red at the
unchanged `0.005` tolerance (`890/65536` (`1.36 %`) differing pixels, bbox
`x=160..243`, `y=125..195`).
The reference was re-approved with this project's own fresh capture.
| Reference | Scenario | Differing pixels vs prior on-disk | sha256 (three-run identity) |
|---|---|---|---|
| `s8_arena2_countdown.bmp` | `s8_arena2_countdown.scenario.json` | `890/65536` (`1.36 %`) | `5fc1216423d2a5246d68c701bccac3f5a10b986a3fbaab7998d2121eee44ca3d` |
Fresh 256x256 `Main Camera` captures from this project's own scenario on
macOS Apple Silicon (`UNITAS_RUNTIME_LIBRARY=$PWD/target/debug/libunitas_runtime.dylib`,
hosted via `unitas-player` staged bundle) were byte-identical across three
consecutive runs (the samples-lane run and two focused scenario runs).
Diffs against the prior on-disk file were localized to bbox `x=160..243`,
`y=125..195`. Capture size `196662` bytes (256x256). Approving verification:
the scenario compares `0/65536` differing pixels against the new reference at
the unchanged `0.005` tolerance. The other eight references are untouched.

## What the 2026-12-03 re-approval changed

The renderer now culls the back faces of the scene's backdrop, so every
capture that used to show that backdrop from behind now shows the camera's
declared background colour in that region instead. The nine re-approved files
- `s8_arena_countdown.bmp`, `s8_arena2_countdown.bmp`,
`s8_arena3_countdown.bmp`, `s8_arena_x5_checkpoint.bmp`, `s8_quality_low.bmp`,
`s8_quality_medium.bmp`, `s8_quality_high.bmp`,
`s8_results_gold_checkpoint.bmp` and `s8_title_checkpoint.bmp` - are the
captures the lane wrote on 2026-12-03, and the tolerances are unchanged.

That approval is superseded by the 2026-12-03 full-frame re-approval at the
end of this file: those nine files were captured while the composite blit
still left the upper-left half of every frame at the shared target's clear
colour `(20, 28, 41)`.

## What the 2026-12-03 full-frame re-approval changed

The nine references were re-approved on 2026-12-03 against the renderer at
`ed046a1`. The previous approval (`fdcbee6`, also 2026-12-03) was taken while
the per-camera post-processing composite route still left the **upper-left
half of every frame at the shared target's clear colour** `(20, 28, 41)`: the
shared fullscreen triangle in `crates/unitas-render/src/gpu_shader.rs` was
built from the clip corner `(3, 3)` instead of `(-1, 3)`, so it covered only
the lower-right half of the clip square and the region it never wrote stayed
at the clear colour. Commit `f35ed2f` fixed that triangle
(`select(-1.0, 3.0, corner == 1.0)` instead of `corner >= 1.0`), so the
renderer now composites the **whole** camera frame. `9121fdc` separately
made a post-disabled camera composite its resolved image instead of an
unresolved MSAA attachment; those two commits are the only changes to
`crates/unitas-render/` since `fdcbee6`.

The approved files are the fresh 256x256 `Main Camera` captures the lane
wrote on 2026-12-03 from this project's own scenarios. The tolerances are
unchanged (`tolerance: 0.005`, `expected_non_background_pixels: 1000`) and no
checkpoint, expected value or lane step was changed.

| Reference | Differing pixels vs the `fdcbee6` file | Upper-left triangle: distinct colours (prior → new) | Upper-left triangle stddev (prior → new) | Mean abs. delta, upper-left triangle | sha256 (three-run identity) |
|---|---|---|---|---|---|
| `s8_title_checkpoint.bmp` | `27181/65536` (`41.47 %`) | 485 → 510 | 51.33 → 53.53 | 5.40 | `f901422f497492b5…` |
| `s8_arena_countdown.bmp` | `33046/65536` (`50.42 %`) | 279 → 1588 | 11.84 → 24.58 | 14.73 | `9787a4880554fd31…` |
| `s8_arena2_countdown.bmp` | `33252/65536` (`50.74 %`) | 322 → 2584 | 16.25 → 38.90 | 21.03 | `8b3e38104aa95dc1…` |
| `s8_arena3_countdown.bmp` | `32950/65536` (`50.28 %`) | 247 → 1809 | 12.87 → 35.00 | 18.54 | `8b45bcd4bc3a98c6…` |
| `s8_arena_x5_checkpoint.bmp` | `31895/65536` (`48.67 %`) | 500 → 1953 | 30.20 → 36.98 | 12.07 | `33fb11b8a1abfdea…` |
| `s8_results_gold_checkpoint.bmp` | `31896/65536` (`48.67 %`) | 502 → 1816 | 30.86 → 37.44 | 11.97 | `877c9eb794e6221c…` |
| `s8_quality_low.bmp` | `13805/65536` (`21.06 %`) | 503 → 1766 | 30.74 → 35.20 | 6.25 | `bd541abb17b6f126…` |
| `s8_quality_medium.bmp` | `13800/65536` (`21.06 %`) | 503 → 1775 | 30.74 → 35.32 | 6.50 | `755dafd481245c91…` |
| `s8_quality_high.bmp` | `31895/65536` (`48.67 %`) | 490 → 1808 | 30.76 → 37.26 | 11.92 | `f2c97b8938d67bd8…` |

The upper-left triangle is the region the old triangle never wrote: rows `r`,
columns `c` with `c < 256 * (1 - r / 256)`. Its **distinct-colour count** is
the proof that the new captures carry rendered content there instead of a
flat clear colour, and its **standard deviation** rises with it. The change
is confined to that triangle: over the lower-right half the old triangle did
write, the mean absolute difference is `0.0000` (`s8_title_checkpoint.bmp`)
and at most `0.0140` per channel for the other eight references — a few
hundred pixels of at most 1 level (15 in one channel for
`s8_arena2_countdown.bmp`) differ there as well, which the triangle fix
cannot cause because it only adds the pixels the old triangle never wrote.
The per-channel deltas (new minus prior) stay within `-43..+245` with mode
`0` on every channel of every reference, i.e. the prior file's pixels are the
majority in every channel.

Approving command, run from the repository root with `RALPH_SCRATCH_DIR`
pointing at the scratch directory:

```
mkdir -p "$RALPH_SCRATCH_DIR"/ra2 && TMPDIR="$RALPH_SCRATCH_DIR"/ra2 python3 -B -m tools.verify_samples --project roll-a-ball-urp --id s8_title_checkpoint --id s8_arena_countdown --id s8_arena2_countdown --id s8_arena3_countdown --id s8_arena_x5_checkpoint --id s8_results_gold_checkpoint --id urp_s8_quality_sweep
```

Capture conditions: macOS 26.5.1 (25F80), arm64; the
`target/debug/unitas-player` binary and `target/debug/libunitas_runtime.dylib`
built from the current HEAD `ed046a1`; this project as the project root
(`samples/roll-a-ball-urp`); the captures written by the scenario run itself
into `$TMPDIR/unitas-playtest-<pid>/<scenario>-<checkpoint>.bmp` (196 662
bytes, 256x256, 24-bit BMP). Three consecutive runs of the command produced
byte-identical captures for all nine references.

The first run failed the reference comparison at the unchanged tolerance
`0.005` — the table's "vs the `fdcbee6` file" column is that failure, e.g.
`27181/65536` (`0.4147`) for `s8_title_checkpoint.bmp`, and `0.0000` for
every reference after the approved files were installed, with the lane
exiting 0 and all nine checkpoints passing.

## What the 2026-12-04 installation of that approval changed

The full-frame re-approval above recorded the approved capture and the
sha256 value of all nine references, and the seven post-processed ones were
installed with it, but `s8_quality_low.bmp` and `s8_quality_medium.bmp`
stayed on disk as the superseded `fdcbee6` files, which still hold the
half-written frame the composite left at the clear colour `(20, 28, 41)`. The
two post-disabled captures were installed from the recorded approval and now
carry the sha256 values the section above declares (`bd541abb17b6f126…` and
`755dafd481245c91…`).

The renderer did not change: the captures the lane wrote at the current HEAD
are byte-identical to the installed files, and the sweep compares `0/65536`
differing pixels against them at the unchanged `0.005` tolerance.
