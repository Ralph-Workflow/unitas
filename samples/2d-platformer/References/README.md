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

The declared tolerance of 0.0 is unchanged. The approved file is the exact
capture the lane produces today, and the lane still fails when a capture
differs from it by any pixel.

`hud_render.bmp` is a new approval. It captures the same scene at 640x360, so
the canvas scaler doubles the HUD and the check proves the HUD is laid out and
scaled with the capture resolution, not drawn at a fixed size.
