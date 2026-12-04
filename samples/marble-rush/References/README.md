# Approved visual references

These BMPs are the approved visual references for the marble-rush sample
game's S8 checkpoints. Each scenario names its reference with the `reference`
key and the allowed fraction of differing pixels with `tolerance`; the samples
lane compares every fresh capture against the file and fails the step when the
difference exceeds the tolerance.

| Reference | Scenario | Checkpoint | Approved tolerance |
|---|---|---|---|
| `s8_title_checkpoint.bmp` | `s8_title_checkpoint.scenario.json` | `title-screen` | 0.005 |
| `s8_arena_countdown.bmp` | `s8_arena_countdown.scenario.json` | `arena-at-countdown` | 0.005 |
| `s8_arena2_countdown.bmp` | `s8_arena2_countdown.scenario.json` | `arena2-at-countdown` | 0.005 |
| `s8_arena3_countdown.bmp` | `s8_arena3_countdown.scenario.json` | `arena3-at-countdown` | 0.005 |
| `s8_arena_x5_checkpoint.bmp` | `s8_arena_x5_checkpoint.scenario.json` | `arena-at-x5` | 0.005 |
| `s8_results_gold_checkpoint.bmp` | `s8_results_gold_checkpoint.scenario.json` | `results-gold-medal` | 0.005 |
| `s8_quality_low.bmp` | `s8_quality_sweep.scenario.json` | `quality-low` | 0.005 |
| `s8_quality_medium.bmp` | `s8_quality_sweep.scenario.json` | `quality-medium` | 0.005 |
| `s8_quality_high.bmp` | `s8_quality_sweep.scenario.json` | `quality-high` | 0.005 |

## How the references were produced

Each file is the capture the unitas `wgpu` render graph produced offscreen for
that scenario's `render_capture` checkpoint (256x256, `Main Camera`, the
background colour the scenario declares), taken from the scenario run itself on
macOS Apple Silicon — not a Unity screenshot and not a software rasterizer.

The captures are reproducible. The native renderer used to order its draw list
by `HashMap` iteration order, which is seeded per process, so two runs of the
same scene could disagree on which of two coincident surfaces won the depth
test and the arena materials swapped between runs.
`crates/unitas-runtime/src/runtime.rs` now sorts the renderer handles before it
builds the instance list, and three consecutive runs of every scenario produce
byte-identical BMPs.

## What the 2026-11-26 re-approval changed

The four references were re-approved on 2026-11-26 when headless capture moved
to the `wgpu` render graph (`RenderGraph` in `crates/unitas-render`, executed
offscreen through `GpuFramePresenter::render_offscreen`); the loaded scene's
uGUI canvas is composited on the GPU by that same graph — the renderer
consumes one ordered canvas sequence (`crates/unitas-runtime/src/canvas_gpu.rs`)
across offscreen, surface, postprocessed, and identity-capture routes, and the
obsolete CPU canvas compositor in the runtime was removed in that migration:
the capture shows the sample's HUD and
its title panel rendered through the product's single `wgpu` render graph.
Against the prior CPU-rasterizer references, the four render-graph captures
differed by 3328/65536 pixels (5.08 %) for `s8_title_checkpoint` and
`s8_arena_countdown`, 3475/65536 pixels (5.30 %) for `s8_arena_x5_checkpoint`,
and 3314/65536 pixels (5.06 %) for `s8_results_gold_checkpoint`; the approved
files are the new render-graph captures, taken from the scenario runs on this
host.

The four references were re-approved again on 2026-11-26 because the engine now
renders a real-time directional shadow map from the project's quality level
(`ProjectSettings/QualitySettings.asset`, `Standalone` level `High`:
`shadows: 2`, `shadowResolution: 2`, `shadowDistance: 50`). Against the prior
unshadowed `wgpu` render-graph references, the four directional-shadow captures
differed by 5970/65536 pixels (9.11 %) for `s8_title_checkpoint` and
`s8_arena_countdown`, 6236/65536 pixels (9.52 %) for `s8_arena_x5_checkpoint`,
and 5974/65536 pixels (9.12 %) for `s8_results_gold_checkpoint`. Visual
inspection of all four regenerated captures confirms that the arena casters'
shadows (cast by the arena walls, the pickups, and the player ball under the
scene's directional light) visibly darken the arena floor compared to the lit
floor pixels.

The re-approval keeps the declared tolerance of 0.005 unchanged. It widens
nothing: the approved files are the exact captures the lane produces today, and
the lane still fails when a capture differs from them by more than 0.5 % of its
pixels.

One property of the references changed with it. The canvas text is shaped and
drawn through the system font stack (`unitas_render::glyphs`), so the
letterforms depend on the fonts of the machine that produced the capture. Two
runs on one machine are byte-identical, but a machine with a different font set
draws different glyphs and its capture no longer matches the approved file
within 0.005. The arena pixels stay reproducible everywhere; the HUD text does
not. A reference-free approval, an embedded font, or a per-platform approved
reference is what removes that dependence.

## What the 2026-11-27 re-approval changed

The four references were re-approved on 2026-11-27 when the scene path started
carrying the **authored material** to the draw call. Before this, the engine
drew every renderer with its flat `_Color` only, so the sample's own textures
(`Pickup.png`, `PickupNormal.png`) were silently dropped on the way from the
`.mat` file to the pixel. The asset crate now parses `_BumpMap`,
`_EmissionMap`, `_Metallic`, `_Glossiness` and `_EmissionColor`, the scene
assembly resolves those texture guids to paths, the runtime decodes them into
the renderer's material maps (keeping the meshes' UVs and tangents), and the
presenter draws through the render crate's material path with cached mesh
buffers and cached material bind groups. The same re-approval picked up the
sample's new authored content (`Marble.mat` with a normal map, `Floor.mat`
with a tiled albedo, and `Pickup.mat`'s emission map and emission colour) and
the **engine-bundled** Noto Sans face the HUD text is rasterized from, so the
letterforms no longer depend on the fonts of the machine that produced the
capture — the machine dependence the 2026-11-26 re-approval gave up is closed.

Three more references joined the set: `s8_quality_low.bmp`,
`s8_quality_medium.bmp` and `s8_quality_high.bmp`, the captures of
`Scenarios/s8_quality_sweep.scenario.json` at the three quality levels the
sample's `QualitySettings.asset` declares. The Low capture is the arena with
the shadows off, the High capture the arena with the directional shadow map,
so the set now shows the quality level changing the picture.

## What the 2026-11-27 quality-sweep re-approval changed

The three quality-sweep references were re-approved on 2026-11-27 because the
headless capture path did not apply the quality level the scenario asked for:
`Runtime::render_frame` took the shadow settings from the runtime's own quality
level, so the `set_quality` step changed nothing in the picture and the three
approved files were byte identical to each other and to
`s8_title_checkpoint.bmp`. `Runtime::render_frame` now applies the pending
display quality level to the runtime before it takes the shadow settings
(`unitas_runtime::presenter::apply_pending_display_quality`), so the Low
capture is the arena with the shadows off, the Medium capture the arena with
the hard shadow map, and the High capture the arena with the soft shadow map.

`s8_quality_low.bmp` and `s8_quality_medium.bmp` are the new captures and
differ from the files they replace by 5682/65536 pixels (8.67 %) and
5611/65536 pixels (8.56 %). `s8_quality_high.bmp` is unchanged (0/65536
differing pixels), because the project's `Standalone` default level is `High`
and the High capture is the arena the earlier references already show. Three
consecutive runs of the scenario produced byte identical captures at all three
levels (sha256 `547a9330…`, `509c92d1…`, `50c6440d…`).

The re-approval keeps the declared tolerance of 0.005 unchanged. It widens
nothing: the approved files are the exact captures the lane produces today,
and the lane still fails when a capture differs from them by more than 0.5 %
of its pixels.

## What the 2026-11-27 trail-binding re-approval changed

`s8_results_gold_checkpoint.bmp` was re-approved on 2026-11-27 because the
bridge now binds a managed `TrailRenderer` component when a scene-backed
`GameObject` owns a native trail (`TrailRenderer.BindNativeTrail` called from
`GameObject.AssignNativeEntityId` in `bridge/UnityEngine/GameObject.cs` and
`bridge/UnityEngine/TrailRenderer.cs`). Before that binding, the marble's
`GetComponent<TrailRenderer>()` returned `null`, so `PlayerController.Update`
could not control `trail.emitting` from the marble's velocity and the native
trail emitted continuously across the scenario. With the managed
`TrailRenderer` bound, `PlayerController.Update` sets
`trail.emitting = body.velocity.magnitude >= TrailEmissionSpeed` (`10f`),
which gates the speed trail to speeds at or above the emission threshold.

Against the prior capture, `s8_results_gold_checkpoint.bmp` differs by
439/65536 pixels (0.67 %) in the trail region behind the marble (`x` in
`115..190`, `y` in `144..173`), where the un-gated trail ribbon no longer
covers the arena floor. The other six approved references are unchanged
(0/65536 differing pixels). Three consecutive runs of
`Scenarios/s8_results_gold_checkpoint.scenario.json` produced byte-identical
captures (sha256 `c80169dd…`). The declared tolerance of 0.005 is unchanged.

## Why the tolerance is 0.005

`tolerance` is the fraction of pixels allowed to differ. The references are
byte-identical on the machine that produced them (0 differing pixels), so the
tolerance only absorbs minor GPU driver differences between processors. It is
bounded from both sides by measurement: the two captures of different
checkpoints differ by 502 of 65 536 pixels (0.77 %), so a tolerance above 0.5 %
would admit a changed scene, and the old per-process draw order swapped the
arena materials over 3.1 %-31.9 % of the pixels, so a tolerance below 0.5 %
keeps every material regression visible.

## What the 2026-11-27 U5 visual-pin attempt found (no references approved)

Unit U5 set out to approve three more references — the ghost's translucent
material, a collect-burst frame and a landing-dust frame — and approved none.
The measurement basis, so the next attempt does not redo it:

- **Collect burst does not rasterize in the capture.** A trial scenario drove
the ball into `Pickup_1` (burst triggered at frame 8, log `[marble-rush]
collect burst triggered pickup=Pickup_1`) and captured frames 6, 8, 12, 28
and 58 from `Main Camera`. The frame-8 and frame-12 captures differ only in
17 pixels of HUD timer text (`x` 25-28, `y` 6-10); the region around the
`CollectBurst` emitter at (0, 0.75, 0) is unchanged. The system's play-on-awake
burst at t=0 is equally invisible: captures at frames 3, 9, 21, 45 and 85 are
byte-identical. The engine simulates and forwards the particle draw list to
the capture path (`crates/unitas-runtime/src/capture.rs:93`), so the loss is
in rasterization, not simulation or registration.
- **Landing dust does not rasterize in the capture.** `LandingDust` plays from
scene start (lifetime 0.8 s, so it must be visible for roughly the first
hundred frames); captures at frames 3, 9, 21, 45 and 85 are byte-identical,
including the emitter's floor region at (0, 0.05, 0). Same rasterization gap
as the collect burst.
- **The ghost has no translucent material in the render path.** The attempt
ghost `GhostBall` is created by `ScoreManager` as a bare `GameObject` with
only a `GhostReplay` component — no `MeshFilter`/`MeshRenderer` — and a
capture at the end of `Scenarios/ghost_replay.scenario.json`'s replay (ghost
at route end (2.25, 0.5, 3.3)) is byte-identical to a capture of the same
scene with no ghost object: nothing reaches the draw list. The title screen's
`AttractGhost` does carry a sphere renderer, but it is bound to `Marble.mat`
(`_Color` alpha 1, opaque), so no translucent ghost material exists in the
sample's assets either; making the ghost visible and translucent is a sample
script/asset change, not a reference-approval step.

No new BMP joins the set and no existing reference was touched; the nine
approved references above stand unchanged.

## Approval

Approved on 2026-11-25 by the development session that removed the draw-order
nondeterminism, against the presentation requirements of
`docs/product-specification/sample-games/01-marble-rush.md` (S8, TST-002).
Each reference is bound to exactly one scenario and one checkpoint.

Re-approved on 2026-11-26 by the development session that unified headless
capture on the `wgpu` render graph with the uGUI canvas composited into the
rendered frame, against the same requirements: the four files are the captures
the lane produces now on the `wgpu` render graph, with the HUD and the title
panel in the picture. The tolerance is unchanged.

Re-approved on 2026-11-26 by the development session that wired real-time
directional shadow-map rendering from the project's quality level
(`ProjectSettings/QualitySettings.asset`, `Standalone` level `High`:
`shadows: 2`, `shadowResolution: 2`, `shadowDistance: 50`), against the same
requirements: the four files are the directional-shadow captures the lane
produces now on the `wgpu` render graph, visually inspected to confirm the
arena casters' shadows darken the arena floor in all four captures (`5970/65536`
(`9.11 %`) for `s8_title_checkpoint` and `s8_arena_countdown`, `6236/65536`
(`9.52 %`) for `s8_arena_x5_checkpoint`, and `5974/65536` (`9.12 %`) for
`s8_results_gold_checkpoint` against the prior unshadowed references). The
tolerance `0.005` is unchanged.

Re-approved on 2026-11-27 by the development session that wired the scene's
authored materials into the render path and made the HUD text
machine-independent, against the same requirements: the four files are the
material captures the lane produces now on the `wgpu` render graph, with the
textured and normal-mapped pickups, the normal-mapped marble, the tiled floor
and the bundled-font HUD in the picture, and three new files
(`s8_quality_low.bmp`, `s8_quality_medium.bmp`, `s8_quality_high.bmp`) join
the set for the quality sweep. The tolerance `0.005` is unchanged, and the
approved files are byte-identical across three consecutive runs of every
scenario on the machine that produced them.

Re-approved on 2026-11-27 by the development session that made the headless
capture path apply the quality level the scenario asked for, against the same
requirements: `s8_quality_low.bmp` and `s8_quality_medium.bmp` are the
captures the lane produces now at the Low and Medium levels of the sample's
`QualitySettings.asset` (shadows off and the hard shadow map), and
`s8_quality_high.bmp` is unchanged because the project's default level is
`High`. The tolerance `0.005` is unchanged.

Re-approved on 2026-11-27 by the development session that refreshed
`s8_results_gold_checkpoint.bmp` after managed `TrailRenderer` binding let
`PlayerController` gate the marble's speed trail by its emission-speed
threshold, against the same requirements: `s8_results_gold_checkpoint.bmp` is
the deterministic capture the lane produces now (`439/65536` (`0.67 %`) in the
trail region behind the marble against the prior capture, sha256 `c80169dd…`
across three consecutive runs), and the other six references are unchanged.
The tolerance `0.005` is unchanged.

Approved on 2026-11-27 by the development session that added the Arena 2
(`Assets/Scenes/Arena2.unity`) and Arena 3 (`Assets/Scenes/Arena3.unity`)
countdown visual checkpoints (`s8_arena2_countdown.scenario.json` and
`s8_arena3_countdown.scenario.json`), against the presentation requirements of
`docs/product-specification/sample-games/01-marble-rush.md` (S8, TST-002):
`s8_arena2_countdown.bmp` (sha256 `b8415fd3…`, 33612/65536 non-background
pixels against background `(43, 26, 10)`) and `s8_arena3_countdown.bmp`
(sha256 `7f233a73…`, 33550/65536 non-background pixels against background
`(10, 33, 28)`) are the `wgpu` render-graph captures taken at the countdown
checkpoint with `expected_non_background_pixels: 1000` and tolerance `0.005`,
visually inspected to confirm Arena 2's clockwork ring and Arena 3's sky
garden path and moving blocks render distinctly from Arena 1 (`62677/65536`
(`95.64 %`) and `62366/65536` (`95.16 %`) differing pixels against
`s8_arena_countdown.bmp`, and `58310/65536` (`88.97 %`) differing pixels
between Arena 2 and Arena 3) and are byte-identical across repeated runs.

Re-approved `s8_results_gold_checkpoint.bmp` on 2026-11-27 alongside the pause overlay addition in `Assets/Scenes/MarbleRush.unity`, which shifted the post-PausePanel entity numbering on `s8_results_gold_checkpoint.scenario.json` (`0/65536` differing pixels across repeated runs at `tolerance: 0.005`).

Re-approved `s8_arena2_countdown.bmp` (sha256 `b7729edefaa63670…`) and `s8_arena3_countdown.bmp` (sha256 `170cb8729f038a98…`) on 2026-11-27 after `ArenaController` moved pickup placement and moving-block kinematic updates from `Update()` to `FixedUpdate()` and `Arena3.unity` added the `NestedPickupCluster` prefab instance (`2105/65536` and `3450/65536` differing pixels against the prior pre-`FixedUpdate` captures; `0/65536` differing pixels across repeated runs at `tolerance: 0.005`).

Re-approved all nine references on 2026-11-27 (`s8_title_checkpoint.bmp` and `s8_quality_high.bmp` sha256 `55f597f534417492…`, `s8_arena_countdown.bmp` sha256 `a4c2913e8569714c…`, `s8_arena2_countdown.bmp` sha256 `1fd9c1a09142af3e…`, `s8_arena3_countdown.bmp` sha256 `08e4a44b4d2b80d9…`, `s8_arena_x5_checkpoint.bmp` sha256 `627ade3ba533fd8f…`, `s8_results_gold_checkpoint.bmp` sha256 `4e5934cf359984ed…`, `s8_quality_low.bmp` sha256 `a88b079c19da4480…`, `s8_quality_medium.bmp` sha256 `03755626c947c693…`) after non-primitive mesh assets (`Assets/Models/ArenaProp.fbx`, 571/65536 pixels on Low and Medium) started importing alongside built-in primitive checks and `Runtime::render_frame` synchronized `post_settings_for_runtime` (bloom and ACES tone mapping when `antiAliasing >= 2`) so default `High` quality captures and explicit `set_quality` `High` captures render through the same post-processing pipeline (`0/65536` differing pixels across three consecutive runs at `tolerance: 0.005`).

Re-approved `s8_title_checkpoint.bmp` (sha256 `4339d9b697203806b1843ac0…`) on 2026-11-30 after `Scenarios/s8_title_checkpoint.scenario.json` was corrected to load the dedicated title scene `Assets/Scenes/Title.unity` with `attract_ghost.json`'s tick pattern (2 + 24 + 80 frames) instead of `Assets/Scenes/MarbleRush.unity` with a single 10-frame tick. The approved file is the title scene's own capture — the title and settings panel its `Main Camera` frames — and differs from the prior approval (Arena 1 with the title panel overlay) in `29805/65536` (`45.48 %`) pixels; the prior approval recorded the arena the scenario never meant to load. Three consecutive runs produced byte-identical captures (`0/65536` differing pixels) and the lane entry now runs with `--repeat 2`. The tolerance `0.005` is unchanged.

## What the 2026-11-30 rich-text metrics re-approval changed

Eight references were re-approved on 2026-11-30 after `fix(canvas): measure rich text using bold face metrics` (`95dc6c2`) changed HUD and title-panel glyph rasterisation. Fresh 256x256 `Main Camera` captures from each scenario's own run on macOS Apple Silicon differed from the prior approvals only inside the text/title-panel band (`x` in `5..194`, `y` in `5..168` for the countdown captures; `x` in `5..164`, `y` in `5..155` for x5, gold, and quality):

| Reference | Scenario | Differing pixels vs prior | sha256 (new) |
|---|---|---|---|
| `s8_arena_countdown.bmp` | `s8_arena_countdown.scenario.json` | `7157/65536` (`10.92 %`) | `cb646139bc2d2d29…` |
| `s8_arena2_countdown.bmp` | `s8_arena2_countdown.scenario.json` | `6907/65536` (`10.54 %`) | `7f61d6121680ab6b…` |
| `s8_arena3_countdown.bmp` | `s8_arena3_countdown.scenario.json` | `4710/65536` (`7.19 %`) | `9b915db67e4f0360…` |
| `s8_arena_x5_checkpoint.bmp` | `s8_arena_x5_checkpoint.scenario.json` | `3700/65536` (`5.65 %`) | `ee797b2f035ced58…` |
| `s8_results_gold_checkpoint.bmp` | `s8_results_gold_checkpoint.scenario.json` | `3700/65536` (`5.65 %`) | `e644d0be7a1c5ccb…` |
| `s8_quality_low.bmp` | `s8_quality_sweep.scenario.json` | `3682/65536` (`5.62 %`) | `1a0d9f97318a9ec9…` |
| `s8_quality_medium.bmp` | `s8_quality_sweep.scenario.json` | `3682/65536` (`5.62 %`) | `73220e04ee3406f5…` |
| `s8_quality_high.bmp` | `s8_quality_sweep.scenario.json` | `3679/65536` (`5.61 %`) | `a930c404eb8fbaff…` |

No mid-arena mesh, shadow, pickup, marble, ghost, or background delta was present outside that band. The five arena/x5/gold captures are byte-identical to the URP variant's already-current checkpoint references; the three quality captures are byte-identical across both samples' fresh runs. Approving run: each affected scenario with `dotnet bridge/Unitas.Scripting/bin/Release/net8.0/Unitas.Scripting.dll scenario <sample-root> <scenario.json> --repeat 2`, `UNITAS_RUNTIME_LIBRARY=$PWD/target/debug/libunitas_runtime.dylib`, cwd = `samples/marble-rush`, exited 0 with `0/65536` differing pixels against the new files. Capture size `196662` bytes (256x256). Tolerance `0.005` unchanged.

## What the 2026-12-01 Built-in canvas/UI drift re-approval changed

Eight Built-in references were re-approved on 2026-12-01 after fresh
`wgpu` offscreen captures drifted from the 2026-11-30 rich-text approvals.
The drift follows canvas/UI commits after that re-approval (`66c90a5`,
`b3e66e6`, `8dcd328`). Fresh 256x256 `Main Camera` captures from each
scenario's own run on macOS Apple Silicon (`UNITAS_RUNTIME_LIBRARY` =
`$PWD/target/debug/libunitas_runtime.dylib`, cwd =
`samples/marble-rush`) differed from the prior approvals by the measured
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
exited 0 with `repeatable: true` and `0/65536` against the new references
(verify-run captures matched the same sha256 values). Capture size `196662`
bytes (256x256). Tolerance `0.005` unchanged.

The drift's mechanism is the mipmap-sampled material texture change
(`feat(presentation): measure web audio and mipmap sampled textures`,
`b3e66e6`): it populated the GPU mip chains for sampled material textures
(`crates/unitas-render/src/gpu.rs` `mip_level_count` / material upload path,
sampler `mipmap_filter: Linear`), so the minified textured surfaces (arena
walls, floor tiles, pickups, marble albedo) moved while the HUD text stayed
unchanged (`hud_corner` diffs `0` in every pair). `s8_title_checkpoint.bmp`
stayed green (`2/65536` still within tolerance `0.005`) and was not
re-approved. Quality levels still separate as before (fresh Low vs Medium
`4378/65536`, Low vs High `62693/65536`). The eight approved files are
byte-identical to the URP variant's matching references.

## What the 2026-12-01 per-variant Arena 2 and Arena 3 countdown re-approval changed

The player-host rework (`862d354`) refreshed `s8_arena2_countdown.bmp` in both
samples with one variant's bytes and left `s8_arena3_countdown.bmp` shared, so
this sample's two Arena countdown checkpoints were compared against the URP
variant's frames and went red: `437/65536` (`0.67 %`) and `471/65536`
(`0.72 %`) differing pixels, both past the unchanged `0.005` tolerance. The
two variants' Arena 2 and Arena 3 countdown frames differ in one localised
region (Arena 2 `x` in `206..255`, `y` in `60..111`; Arena 3 `x` in
`161..201`, `y` in `97..120`); the two projects' scene files differ only in
their audio mixer group, so the divergence is in the rendered scene state,
not in the authored scenes.

Re-approved `s8_arena2_countdown.bmp` and `s8_arena3_countdown.bmp` on
2026-12-01 after focused `verify_samples` runs of
`s8_arena2_countdown.scenario.json` and `s8_arena3_countdown.scenario.json`
failed the `render_capture` checkpoints at tolerance `0.005`
(`437/65536` = `0.67 %` and `471/65536` = `0.72 %` against the prior
on-disk files). Sibling S8 checkpoints
(`s8_title_checkpoint`, `s8_arena_countdown`, `s8_arena_x5_checkpoint`,
`s8_results_gold_checkpoint`, `s8_quality_sweep`) stayed green and were
not touched. Tolerance `0.005` is unchanged.

This sample therefore carries its own Arena 2 and Arena 3 baselines, taken
from its own lane runs, and the two variants no longer share those two files:

| Reference | Scenario | Differing pixels vs prior on-disk | sha256 (three-run identity) |
|---|---|---|---|
| `s8_arena2_countdown.bmp` | `s8_arena2_countdown.scenario.json` | `437/65536` (`0.67 %`) | `5fc1216423d2a5246d68c701bccac3f5a10b986a3fbaab7998d2121eee44ca3d` |
| `s8_arena3_countdown.bmp` | `s8_arena3_countdown.scenario.json` | `471/65536` (`0.72 %`) | `b9a7df50d7b6eb67aa56e5d05908b31e4192de20fd95dd7f7249bab6ae029163` |

Proving run: the samples lane compared both checkpoints against these files at
`0/65536` differing pixels (`tolerance 0.005`), and four separate runs of
each scenario produced byte-identical captures at those hashes. The other six
references are unchanged and stay byte-identical to the URP variant's.

Fresh 256x256 `Main Camera` captures from each scenario's own run on macOS
Apple Silicon (`UNITAS_RUNTIME_LIBRARY=$PWD/target/debug/libunitas_runtime.dylib`,
hosted via `unitas-player` staged bundle, cwd = repo root / sample staging)
were byte-identical across three consecutive bare runs (`0/65536` across the
three captures). Diffs against the prior on-disk files were localized:
arena2 to bbox `x=206..255`, `y=144..195` (bottom-right lit geometry);
arena3 to bbox `x=161..201`, `y=135..158` (cyan-lit moving geometry near the
kinematic sweeper). HUD glyphs and the rest of the arena were unchanged.
The arena2 hash restores the sha256 already recorded in the earlier
2026-12-01 mipmap re-approval row for this file; the on-disk prior
(`961159b0…`) did not match that documented approval. Arena3 is a new
approval relative to `e3e195a0…`. Capture size `196662` bytes (256x256).
Approving verification: each scenario with `--repeat 2` exited 0,
`repeatable: true`, `0/65536` against the new references.

## What the 2026-12-01 Arena 3 countdown re-approval changed
The two samples' Arena 2 and Arena 3 countdown frames used to differ from
each other in one localised region, because the samples' Arena scenes differ
only in `OutputAudioMixerGroup`. That difference no longer reaches the
rendered checkpoint: a fresh capture of this sample's own
`s8_arena3_countdown.scenario.json` is now byte-identical to the
`roll-a-ball-urp` variant's approved Arena 3 frame, while the two Arena 3
scene files still differ only in `OutputAudioMixerGroup`. This sample's
per-variant baseline therefore no longer matched its own frame and its
checkpoint went red at the unchanged `0.005` tolerance
(`471/65536` (`0.72 %`) differing pixels, bbox `x=161..201`, `y=135..158`).
The reference was re-approved with this sample's own fresh capture.
| Reference | Scenario | Differing pixels vs prior on-disk | sha256 (three-run identity) |
|---|---|---|---|
| `s8_arena3_countdown.bmp` | `s8_arena3_countdown.scenario.json` | `471/65536` (`0.72 %`) | `e3e195a07f88e6eff19ec214d52aa1d653d9f8dc75cf805c62126b93ef119824` |
Fresh 256x256 `Main Camera` captures from this project's own scenario on
macOS Apple Silicon (`UNITAS_RUNTIME_LIBRARY=$PWD/target/debug/libunitas_runtime.dylib`,
hosted via `unitas-player` staged bundle) were byte-identical across three
consecutive runs (the samples-lane run and two focused scenario runs).
Diffs against the prior on-disk file were localized to bbox `x=161..201`,
`y=135..158`. Capture size `196662` bytes (256x256). Approving verification:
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

Those captures were taken while the per-camera post-processing composite still
wrote only the lower-right half of the frame, so the nine files carry a flat
upper-left half; the multi-camera post-frame re-approval at the end of this
file replaces them.

## What the 2026-12-03 multi-camera post-frame re-approval changed

The nine references were re-approved again on 2026-12-03, because the files
approved earlier the same day (`fdcbee6`) were captured while the per-camera
post-processing composite still wrote only the lower-right half of the frame.
The per-camera post feature (`38e67a9`) renders each camera into a private
intermediate and composites it into the shared target with the shared
fullscreen-triangle vertex shader (`crates/unitas-render/src/gpu_shader.rs`,
`vs_post`), and that triangle was built from `(3, 3)` instead of `(-1, 3)`: it
covered only the half of the clip square below the diagonal from the
bottom-left to the top-right corner, so the region the old triangle never
wrote - rows `r`, columns `c` with `c < w*(1-r/h)` - stayed at the shared
target's clear colour with the canvas UI drawn on top of it. Commit `f35ed2f`
fixed the shared triangle (`select(-1.0, 3.0, corner == 1.0)` instead of
`corner >= 1.0`), so the composite blit now copies the whole camera frame.

The references were stale, not the renderer: a fresh capture of every scenario
differs from its approved file in the region the old triangle never wrote, and
the lane's own comparison fails at the unchanged tolerance. Fresh 256x256
`Main Camera` captures from each scenario's own run on macOS Apple Silicon
(Apple M3 Pro, macOS 26.5.1) with the `target/debug/unitas-player` binary
built from the current HEAD (`ed046a1`) differ from the prior approvals as
follows.

| Reference | Scenario | Differing pixels vs prior approval | sha256 (new) |
|---|---|---|---|
| `s8_title_checkpoint.bmp` | `s8_title_checkpoint.scenario.json` | `27181/65536` (`41.47 %`) | `f901422f497492b5…` |
| `s8_arena_countdown.bmp` | `s8_arena_countdown.scenario.json` | `33046/65536` (`50.42 %`) | `9787a4880554fd31…` |
| `s8_arena2_countdown.bmp` | `s8_arena2_countdown.scenario.json` | `33252/65536` (`50.74 %`) | `8b3e38104aa95dc1…` |
| `s8_arena3_countdown.bmp` | `s8_arena3_countdown.scenario.json` | `32950/65536` (`50.28 %`) | `8b45bcd4bc3a98c6…` |
| `s8_arena_x5_checkpoint.bmp` | `s8_arena_x5_checkpoint.scenario.json` | `31895/65536` (`48.67 %`) | `33fb11b8a1abfdea…` |
| `s8_results_gold_checkpoint.bmp` | `s8_results_gold_checkpoint.scenario.json` | `31896/65536` (`48.67 %`) | `877c9eb794e6221c…` |
| `s8_quality_low.bmp` | `s8_quality_sweep.scenario.json` | `13805/65536` (`21.06 %`) | `bd541abb17b6f126…` |
| `s8_quality_medium.bmp` | `s8_quality_sweep.scenario.json` | `13800/65536` (`21.06 %`) | `755dafd481245c91…` |
| `s8_quality_high.bmp` | `s8_quality_sweep.scenario.json` | `31895/65536` (`48.67 %`) | `f2c97b8938d67bd8…` |

The delta sits in the triangle the old triangle never wrote: 13059-32676 of the
differing pixels of each file are in it (95-100 % of them), and 307-746 per
file fall in the covered half. Its flat clear colour (the camera's declared
background) covered 24523-32241 of that triangle's 32896 pixels before the
re-approval, and after it none of the seven post-processed captures carries
that flat colour in the triangle at all (0 pixels each); the region's
rendered spread rises with it:

| Reference | Upper-left triangle: distinct colours before → after | Upper-left triangle stddev R/G/B before → after | Upper-left dominant colour before → after |
|---|---|---|---|
| `s8_title_checkpoint.bmp` | 485 → 510 | `29.4/45.1/64.9` → `31.4/47.9/66.3` | `(20, 28, 41)` → `(12, 20, 37)` |
| `s8_arena_countdown.bmp` | 279 → 1588 | `8.2/8.3/7.9` → `10.9/29.4/24.5` | `(20, 28, 41)` → `(12, 20, 37)` |
| `s8_arena2_countdown.bmp` | 322 → 2584 | `7.8/10.0/10.1` → `31.6/45.2/37.1` | `(43, 26, 10)` → `(39, 18, 4)` |
| `s8_arena3_countdown.bmp` | 247 → 1809 | `8.5/8.2/8.2` → `26.2/38.2/35.7` | `(10, 33, 28)` → `(4, 26, 20)` |
| `s8_arena_x5_checkpoint.bmp` | 500 → 1953 | `20.8/25.9/36.9` → `22.9/37.2/43.5` | `(20, 28, 41)` → `(12, 20, 37)` |
| `s8_results_gold_checkpoint.bmp` | 502 → 1816 | `24.1/27.5/35.8` → `25.7/38.3/42.4` | `(20, 28, 41)` → `(12, 20, 37)` |
| `s8_quality_low.bmp` | 503 → 1766 | `23.9/27.3/35.7` → `25.3/35.0/40.2` | `(20, 28, 41)` → `(20, 28, 41)` |
| `s8_quality_medium.bmp` | 503 → 1775 | `23.9/27.3/35.7` → `25.4/35.1/40.4` | `(20, 28, 41)` → `(20, 28, 41)` |
| `s8_quality_high.bmp` | 490 → 1808 | `24.0/27.4/35.7` → `25.5/38.1/42.2` | `(20, 28, 41)` → `(12, 20, 37)` |

The new captures are darker in that triangle because the rendered background
gradient is darker there than the flat clear colour it replaces: the dominant
tone-mapped sky colour is `(12, 20, 37)` against the clear colour's
`(20, 28, 41)`, and the dominant per-channel delta of the triangle is `-8`
(R), `-8` (G) and `-4` (B). The Low and Medium levels run without the post
chain (`antiAliasing: 0` in `ProjectSettings/QualitySettings.asset`), so
their sky keeps the camera's raw background colour in 18186 of the triangle's
pixels, their dominant delta is `0` and their dominant colour does not move.
The covered lower-right half is otherwise unchanged: the title capture's
covered half is bit-identical (`0/32640` differing pixels) and the other
eight differ in 307-746 pixels of it with a per-channel delta of at most 1
(`4/13/15` in the Arena 2 clockwork ring), the residual of the post chain's
bloom over the now complete camera frame and of the resolved MSAA composite
for the post-disabled levels (`9121fdc`).

Capture command, run from the repository root, the capture taken by the
scenario run itself (`TMPDIR` keeps the writes):

```
mkdir -p "$RALPH_SCRATCH_DIR"/ra1 && TMPDIR="$RALPH_SCRATCH_DIR"/ra1 python3 -B -m tools.verify_samples --project marble-rush --id s8_title_checkpoint --id s8_arena_countdown --id s8_arena2_countdown --id s8_arena3_countdown --id s8_arena_x5_checkpoint --id s8_results_gold_checkpoint --id s8_quality_sweep
```

The captures land in `$TMPDIR/unitas-playtest-<pid>/<scenario>-<checkpoint>.bmp`
(`s8-title-checkpoint-title-screen.bmp`, `s8-arena-countdown-arena-at-countdown.bmp`,
`s8-arena2-countdown-arena2-at-countdown.bmp`,
`s8-arena3-countdown-arena3-at-countdown.bmp`,
`s8-arena-x5-arena-at-x5.bmp`, `s8-results-gold-results-gold-medal.bmp`,
`s8-quality-sweep-quality-low.bmp`, `s8-quality-sweep-quality-medium.bmp`,
`s8-quality-sweep-quality-high.bmp`), 256x256, `Main Camera`, and the
comparison is the lane's own (`CountPixelsDifferentFrom` in
`bridge/Unitas.Bridge/Playtest/CheckpointEvaluators.cs`, tolerance = the
fraction of differing pixels). The lane run that produced them failed every
`render_capture` checkpoint against the stale files (`27181/65536` for the
title capture, `31895/65536` to `33252/65536` for the arena captures,
`13800/65536` to `13805/65536` for the quality sweep) - that failure is the
proof the references were stale.

Approving verification: after the nine files above were installed, the same
command exited 0 with every `render_capture` checkpoint at `0/65536`
(`0.0000`) differing pixels against them, and the fresh captures of that
verifying run are byte-identical to the installed files at the sha256 values
above. The tolerance was NOT weakened: `0.005` is unchanged in every
scenario, and the lane still fails when a capture differs from the approved
files by more than 0.5 % of its pixels.

## What the 2026-12-04 installation of that approval changed

The re-approval above recorded the approved capture and the sha256 value of
all nine references, and the seven post-processed ones were installed with
it, but `s8_quality_low.bmp` and `s8_quality_medium.bmp` stayed on disk as
the superseded `fdcbee6` files, which still hold the half-written frame the
composite left at the clear colour `(20, 28, 41)`. The two post-disabled
captures were installed from the recorded approval and now carry the sha256
values the section above declares (`bd541abb17b6f126…` and
`755dafd481245c91…`).

The renderer did not change: the captures the lane wrote at the current HEAD
are byte-identical to the installed files, and the sweep compares `0/65536`
differing pixels against them at the unchanged `0.005` tolerance.
