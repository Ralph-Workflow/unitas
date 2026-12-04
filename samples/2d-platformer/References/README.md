# Approved visual references

These BMPs are the approved visual references for the 2d-platformer sample's
render-capture checkpoints. Each scenario names its reference with the
`reference` key and the allowed fraction of differing pixels with `tolerance`;
the samples lane compares every fresh capture against the file and fails the
step when the difference exceeds the tolerance.

| Reference | Scenario | Checkpoint | Capture size | Approved tolerance |
|---|---|---|---|---|
| `rootway_render.bmp` | `rootway_render.json` | `rootway-frame` | 320x180 | 0.0 |
| `hud_render.bmp` | `hud_render.json` | `hud-frame` | 640x360 | 0.0 |

## How the references were produced

Each file is the capture the unitas render graph produced offscreen for that
scenario's `render_capture` checkpoint (`Main Camera`, the camera's background
colour), taken from the scenario run itself on macOS Apple Silicon — not a
Unity screenshot and not a software rasterizer.

The captures are reproducible. Two consecutive runs of `hud_render.json`
produced byte-identical BMPs, and the lane runs every scenario twice
(`--repeat 2`), so a run whose capture disagrees with its own first run fails
the step.

The HUD text is shaped and drawn through the engine's bundled font
(`crates/unitas-render/src/glyphs.rs`, `BUNDLED_FONT`), so the letterforms do
not depend on the fonts installed on the machine that produced the capture.

## What the 2026-12-01 approval changed

`rootway_render.bmp` was re-approved on 2026-12-01 because the scene gained a
HUD: `Assets/Scenes/Rootway.unity` now carries a `HudCanvas` (screen-space
overlay, `CanvasScaler` reference resolution 320x180) with an `EmberBadge`
image and an `EmberLabel` text. Against the prior approved file, the new
capture differs by 276/57600 pixels (0.48 %) — the badge and the label; the
rest of the frame is unchanged.

The declared tolerance of 0.0 is unchanged. That file was the exact capture
the lane produced that day, and the lane still fails when a capture differs
from the approved file by any pixel.

`hud_render.bmp` is a new approval. It captures the same scene at 640x360, so
the canvas scaler doubles the HUD and the check proves the HUD is laid out and
scaled with the capture resolution, not drawn at a fixed size.

## What the 2026-12-02 approval changed

Both references were re-approved on 2026-12-02 because the scene gained the
S6 content: `Assets/Scenes/Rootway.unity` now carries `Checkpoint_2` and
`Ember_3` beside the existing `ThornHazard`.

`rootway_render.bmp` differs from the 2026-12-01 approved file by 4/57600
pixels (0.0069 %) - the new `Ember_3` sprite at (287, 105)-(288, 106), drawn
dimmed as `(134, 39, 0)`. The frame still holds 29 046 non-background pixels
against the black background.

`hud_render.bmp` differs by 36/230400 pixels (0.0156 %) - the same `Ember_3`
at (573, 209)-(578, 214) with its glow, the centre pixels `(255, 118, 0)`.
The frame holds 116 064 non-background pixels.

The declared tolerances of 0.0 are unchanged. Those files were the exact
captures the lane produced that day, and the lane still fails when a capture
differs from the approved file by any pixel.

## What the 2026-12-03 approval changed

The renderer now culls the back faces of the scene's backdrop, so the region
the backdrop used to cover shows the camera's declared background colour
instead. `rootway_render.bmp` and `hud_render.bmp` are re-approved against the
captures the lane wrote on 2026-12-03; the tolerances are unchanged.

In `hud_render.bmp` the frame keeps the same 112 927 background-quad pixels
and the same HUD pixels as the 2026-12-02 approval, and the 114 294 pixels
that used to hold the black back face now hold the camera's declared
background `(20, 28, 41)`. That half-frame split was an artifact of the
composite blit, not the approved state: the re-approval at the end of this
file puts the rendered backdrop in those pixels.

## What the 2026-12-03 re-approval changed

The files approved at commit `fdcbee6` were captured while the per-camera
composite blit still left the upper-left half of the frame at the shared
target's clear colour. The blit copies each camera's region with the shared
fullscreen-triangle vertex shader (`crates/unitas-render/src/gpu_shader.rs`),
and that triangle covered only the lower-right half of the clip square, so
every pixel the old triangle never wrote stayed at the clear colour
`(20, 28, 41)`. Commit `f35ed2f` fixed the triangle (`select(-1.0, 3.0,
corner == 1.0)` instead of `corner >= 1.0`), so the renderer now composites
the whole camera frame and the upper-left half holds the rendered scene
again.

Both references are re-approved against the captures the lane wrote on
2026-12-03 with the renderer at HEAD (`ed046a1`). The declared tolerances of
0.0 are unchanged, and the lane still fails when a capture differs from
either file by any pixel.

Measured against the `fdcbee6` files with PIL and numpy, the new captures
differ by 28712/57600 pixels (0.4985 %) in `rootway_render.bmp` and by
114875/230400 pixels (0.4986 %) in `hud_render.bmp`. Every differing pixel
lies in the upper-left triangle the old triangle never wrote (rows `r`,
columns `c` with `c < w*(1-r/h)`); the covered lower-right triangle differs
by 0 pixels, and the mean absolute difference is 6.59 over the upper-left
triangle against 0.0000 over the lower-right one in `rootway_render.bmp`,
and 6.63 against 0.0000 in `hud_render.bmp`.

The upper-left triangle now holds the rendered backdrop instead of the clear
colour. The pixels at `(20, 28, 41)` fall from 28552 to 0 in
`rootway_render.bmp` and from 114294 to 0 in `hud_render.bmp`, the backdrop
pixels at `(12, 20, 37)` rise from 28255 to 56795 and from 112927 to
227161, and the distinct colours rise from 123 to 130 and from 261 to 279:
the sprite and glow pixels the old triangle hid are in the frame again.

The captures came from the scenario run itself:

```
mkdir -p "$RALPH_SCRATCH_DIR"/ra3 && TMPDIR="$RALPH_SCRATCH_DIR"/ra3 python3 -B -m tools.verify_samples --project 2d-platformer --id rootway_render --id hud_render
```

They were written to `$TMPDIR/unitas-playtest-<pid>/rootway_render-rootway-frame.bmp`
and `$TMPDIR/unitas-playtest-<pid>/hud_render-hud-frame.bmp` on the host
`Elysia.local` (macOS 26.5.1, Apple M3 Pro, arm64), by the
`target/debug/unitas-player` binary built from HEAD (`ed046a1`). The first
run failed the reference comparison (28712/57600 and 114875/230400 against a
tolerance of 0.0), which is the proof that the approved files were stale.
After those captures were approved, the same command passed and the lane
reported `0/57600 (0.0000)` and `0/230400 (0.0000)`. Two runs produced
byte-identical captures.
