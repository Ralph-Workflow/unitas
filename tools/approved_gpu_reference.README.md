# Approved GPU reference (device lane)

`tools/approved_gpu_reference.bmp` is the device lane's approved GPU frame
baseline: a 320x240 24-bit uncompressed BMP (230454 bytes) that
`tools/verify_device.py` compares against the frame the device-profile player
captures. The comparison is `compare_bmp_files`, which fails when the mean
absolute channel error over the whole frame exceeds `DEFAULT_TOLERANCE = 4.0`.

## What the 2026-12-03 re-approval changed

The approved file was re-approved against the current renderer. The previous
file was last committed at `caccafc` (2026-11-27), before the per-camera post
composition rework (`38e67a9`, 2026-12-03 12:11) and before the shared
fullscreen-triangle fix (`f35ed2f`, 2026-12-03 14:16). `f35ed2f` changed the
shared fullscreen-triangle vertex shader in
`crates/unitas-render/src/gpu_shader.rs` from `select(-1.0, 3.0, corner >= 1.0)`
to `select(-1.0, 3.0, corner == 1.0)`, so the triangle spans
`(-1,-1), (3,-1), (-1,3)` and covers the whole clip square. Before that fix the
triangle was `(-1,-1), (3,-1), (3,3)`, so the composite blit left the upper-left
half of every composited frame unwritten at the shared target's clear colour.
The old approved file captured that stale half-frame artifact; the renderer at
HEAD is the correct one, so the reference was re-approved, not the renderer.

### Measurement (old approved file vs the current renderer's capture)

| Measurement | Value |
|---|---|
| differing pixels | `44052/76800` (`57.3594 %`) |
| lane metric (mean channel error) | `10.0771` against tolerance `4.0000` (`max_diff=255`) |
| per-channel signed delta (actual - reference) mode | R `+12` (`25391`), G `+20` (`25291`), B `+36` (`25222`) |
| per-channel signed delta min / max | R `-80 / +226`, G `-76 / +255`, B `-67 / +240` |
| per-channel absolute delta mode | `0` for R (`44946`), G (`37108`), B (`34008`) |
| stale reference, pure black pixels in the unwritten upper-left triangle | `36626/38649` |
| current capture, pure black pixels in the same triangle | `1656/38649` |
| error contributed by that triangle / by the rest of the frame | `9.8572` / `0.2199` of `10.0771` |

Spatial shape: in the old approved file the black/non-black boundary sits on
the old triangle edge `c = w * (1 - r/h)` within one pixel on every sampled
row (row 0: boundary column 319 vs edge 320.00; row 60: 239 vs 240.00; row 120:
120 vs 160.00 where the HUD text band is drawn on top of the clear colour;
row 228: 15 vs 16.00), and the current capture has no black wedge at all: the
strong-difference region (per-pixel mean absolute difference above 4) is
bounded by the same diagonal (row 0: columns 0..318; row 48: 0..254; row 168:
0..94; row 228: 0..14) and the rendered background colour `(12,20,36)` and the
HUD appear in that half of the current frame. The residual difference inside
the old-covered triangle is `7259` pixels with a per-pixel mean absolute
difference of `2.326` (max per-channel `49`), which is capture noise, not the
half-frame artifact.

### After the re-approval

The approved file is the exact capture the lane produces today: it is
byte-identical to `target/device-lane/actual_gpu_frame.bmp`
(sha256 `b68ee427062c9914960266bb0e15ed50f108dc0a69a4c7c4c4f575a0ffba936a`,
previously `f1ef0570f16f0732d70dfdc3516e9248c55025f06d73472aa653a9e9765ddde3`),
and two consecutive captures are byte-identical (`0` differing pixels), so the
capture is deterministic. The lane's comparison now reads mean channel error
`0.0000` with `max_diff=0` against the unchanged tolerance `4.0000`.

### Exact commands

```
make verify-device
python3 tools/verify_device.py
# lane steps, against the already-built device-profile player:
target/device-lane/unitas-player --project samples/marble-rush --stage target/device-lane/bundle
target/device-lane/unitas-player target/device-lane/bundle --capture-reference target/device-lane/actual_gpu_frame.bmp
python3 tools/verify_device.py --compare target/device-lane/actual_gpu_frame.bmp tools/approved_gpu_reference.bmp
target/device-lane/unitas-player target/device-lane/bundle --verify-device tools/approved_gpu_reference.bmp --frames 240
```

### Capture conditions

- Host: macOS 26.5.1 (Darwin 25.5.0, arm64), Apple Silicon.
- Worktree `/Volumes/Crucial X9/ext-Projects/unitas/wt-c`, branch `wt-c`, HEAD
  `ed046a1` ("perf(verification): reduce scan and test latency", 2026-12-03
  15:39:38 -0800). The renderer sources that decide this frame
  (`crates/unitas-render/src/gpu_shader.rs`, `gpu_offscreen.rs`, `post.rs`,
  `gpu_multisample.rs`) were unmodified against HEAD when the frame was
  captured; the only changed file under `crates/unitas-render/src/` at that
  moment was the unit test file `post_effects_tests.rs`, which does not enter
  the rendered frame.
- Player: `target/debug/unitas-player`, built by the lane's own build gate
  (`cargo build -p unitas-build --bin unitas-player --features device`) at
  2026-12-03 16:13 and staged as `target/device-lane/unitas-player`; the
  capture comes from that device-profile binary, not from a headless capture.
- Project: `samples/marble-rush`, staged bundle `target/device-lane/bundle`;
  capture is a 320x240 24-bit uncompressed BMP with the same header as the
  previous approved file.

### Tolerance

The device lane tolerance was not weakened. `tools/verify_device.py` keeps
`DEFAULT_TOLERANCE = 4.0` and the lane's `reference-compare` step still uses
that value; the re-approval removes a stale artifact, it does not relax the
gate.
