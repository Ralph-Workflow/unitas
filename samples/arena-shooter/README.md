# Arena Shooter (suite game 07, skeleton)

`samples/arena-shooter` is the Unity `2022.3.62f1` project skeleton for the
twin-stick arena shooter, the seventh game of the product specification
(`docs/product-specification/sample-games/07-arena-shooter.md`). It holds the
project settings, the package manifest, the scripted scenarios and the proof
manifest, and it is the contract the content and script workers build
against.

## Real status of this slice

- **The project skeleton is here.** `ProjectSettings/` (pinned to
  `2022.3.62f1`, the `Player`, `Enemies` and `Walls` layers, a 1/60 s fixed
  step, and `Assets/Scenes/Arena.unity` as the only build scene),
  `Packages/manifest.json` (URP 14.0.11, Shader Graph 14.0.11, Cinemachine
  2.9.7, Input System 1.7.0, uGUI 1.0.0, TextMeshPro 3.0.6, Test Framework
  1.1.33 and the engine modules), and `Scenarios/`.
- **`Assets/` is empty on purpose.** The scene, the prefabs, the
  `WaveDefinition`, `WeaponDefinition`, `EnemyDefinition` and
  `UpgradeDefinition` assets, the materials and the input action asset belong
  to the content worker. Their `.meta` GUIDs are fixed in
  `samples/arena-shooter/GUIDS.md`, so the content worker writes the YAML
  against fixed identifiers.
- **The scripts are not here.** The eleven gameplay scripts and the four
  ScriptableObject type scripts belong to the script worker. Their `.meta`
  GUIDs are fixed in `samples/arena-shooter/GUIDS.md`. The scripts must emit
  the log lines of the assertion contract table verbatim.
- **The scenarios are authored and parse.** Every scenario document in
  `Scenarios/` was parsed by the editor's scenario reader (the format check
  reports `Scenario format error` for a bad document; none of these raise
  one). They do not run yet: the game they drive does not exist, so the
  scripted, packaged and editor entries of the proof manifest are claimed
  and not yet measured. The samples lane for this project is red until the
  scripts and the content land.
- **The headless editor entries are disabled.** Every `editor_*` entry in
  `Scenarios/sample-proof.json` carries `enabled: false` with the reason
  `editor tools pending`. The cut line flips them on when the editor-tools
  unit lands; until then the manifest declares the `headless_editor` front end
  with no enabled proof.

## The scenarios

| Scenario | What it proves | Spec slice |
|---|---|---|
| `Scenarios/happy_path_record.json` | The recorded happy path for seed 1234: the drone waits at the arena centre, the recorded window clears waves 1 to 3, and the run ends with the recorded score, kills and best multiplier. The run's report carries the recorded input window. | S2 |
| `Scenarios/happy_path_replay.json` | The same run from the committed recording `Scenarios/arena_input.json`: the replay reproduces the recorded score, kills and best multiplier exactly. | S2 |
| `Scenarios/peak_load.json` | The peak-load state: the debug command enters wave 10 with God Mode on, the pools reach their caps (2,000 projectiles, 300 enemies), a fire request is dropped when the projectile pool is empty, no projectile leaves the arena, and nothing is instantiated after the warm-up. | S3 |
| `Scenarios/seeded_arenas.json` | Seeded arenas: seed 1234 generates an arena whose floor mesh needs 32-bit indices, seed 1234 repeats its layout, seed 1235 generates a different layout, and seed 1235 repeats its own layout. The entry runs with `--repeat 2`, so two runs of the same scenario must produce the same generation line. | S4 |
| `Scenarios/debug_overlay.json` | The debug overlay: it opens at the contract position, it consumes its own click (the weapon does not fire), it moves when it is dragged, God Mode is on, the game time runs at half speed, 50 Swarmers spawn, and the drone takes no damage. | S12 |
| `Scenarios/retry_same_seed.json` | Loss and retry: the drone loses its last life, the results screen shows no medal, the retry keeps seed 1234 and regenerates the same layout, every pool reports full availability, and no enemy or projectile remains. | S16 |

`Scenarios/arena_input.json` is the committed input stream of the happy path:
version 1, `delta_seconds` 0.016666666666666666, `duration_frames` 1800 and
sixteen key events. It is exactly the window the record scenario captures
(`record_input` opens before the first injection and closes after the last
one, so the stream's frames and its `duration_frames` are the record
scenario's own tick counts). The replay step reads it from the sample
directory, the same way the kart racer reads `Scenarios/race_input.json`.

## Assertion contract

Every line below is a literal the game's scripts must write with
`Debug.Log`. The scenario checkpoints match the literal as an ordinal
substring, and the packaged entries match it as a regular expression against
the packaged player's stderr, where the player's `Debug.Log` output lands.
The lines carry no paraphrase: the script worker writes them exactly.

| Scenario | Entry | Exact literal the script emits | Exact regex the packaged entry uses |
|---|---|---|---|
| `happy_path_record.json`, `happy_path_replay.json` | `happy_path_record`, `happy_path_replay`, `happy_path_packaged` | `Enemy killed: kills 1, score 10, multiplier x1` | `Enemy killed: kills 1, score 10, multiplier x1` |
| `happy_path_record.json`, `happy_path_replay.json` | `happy_path_record`, `happy_path_replay`, `happy_path_packaged` | `Enemy killed: kills 44, score 3240, multiplier x8` | `Enemy killed: kills 44, score 3240, multiplier x8` |
| `happy_path_record.json`, `happy_path_replay.json` | `happy_path_record`, `happy_path_replay`, `happy_path_packaged` | `Wave 1 cleared: 24 kills, score 1640` | `Wave 1 cleared: 24 kills, score 1640` |
| `happy_path_record.json`, `happy_path_replay.json` | `happy_path_record`, `happy_path_replay`, `happy_path_packaged` | `Upgrade screen open: wave 2, cards 3` | `Upgrade screen open: wave 2, cards 3` |
| `happy_path_record.json`, `happy_path_replay.json` | `happy_path_record`, `happy_path_replay`, `happy_path_packaged` | `Wave 2 cleared: 12 kills, score 960` | `Wave 2 cleared: 12 kills, score 960` |
| `happy_path_record.json`, `happy_path_replay.json` | `happy_path_record`, `happy_path_replay`, `happy_path_packaged` | `Wave 3 cleared: 8 kills, score 640` | `Wave 3 cleared: 8 kills, score 640` |
| `happy_path_record.json`, `happy_path_replay.json` | `happy_path_record`, `happy_path_replay`, `happy_path_packaged` | `Run summary: score 3240, kills 44, best multiplier x8` | `Run summary: score 3240, kills 44, best multiplier x8` |
| `happy_path_record.json`, `happy_path_replay.json` | `happy_path_record`, `happy_path_replay` | `Enemy killed twice` (must not appear; `absent_logs`) | not a packaged regex |
| `peak_load.json` | `peak_load`, `peak_load_packaged` | `Debug command peak_load: seed 1234 wave 10 peak state ready, god mode on` | `Debug command peak_load: seed 1234 wave 10 peak state ready, god mode on` |
| `peak_load.json` | `peak_load`, `peak_load_packaged` | `Pool peak: projectiles 2000, enemies 300` | `Pool peak: projectiles 2000, enemies 300` |
| `peak_load.json` | `peak_load`, `peak_load_packaged` | `Fire request dropped: pool empty` | `Fire request dropped: pool empty` |
| `peak_load.json` | `peak_load`, `peak_load_packaged` | `Arena containment: 0 projectiles outside the arena` | `Arena containment: 0 projectiles outside the arena` |
| `peak_load.json` | `peak_load`, `peak_load_packaged` | `Instantiations after warm-up 0` | `Instantiations after warm-up 0` |
| `peak_load.json` | `peak_load`, `peak_load_packaged` | `Pool cap exceeded` (must not appear; `absent_logs`) | not a packaged regex |
| `seeded_arenas.json` | `seeded_arenas`, `seeded_arenas_packaged` | `Arena generated: seed 1234` (the full line continues `, layout hash <hash>, vertices <count>, spawns <count>`) | `Arena generated: seed 1234` |
| `seeded_arenas.json` | `seeded_arenas`, `seeded_arenas_packaged` | `Arena vertex count above 65535` | `Arena vertex count above 65535` |
| `seeded_arenas.json` | `seeded_arenas`, `seeded_arenas_packaged` | `Arena layout stable: seed 1234` | `Arena layout stable: seed 1234` |
| `seeded_arenas.json` | `seeded_arenas`, `seeded_arenas_packaged` | `Arena layout differs: seed 1235` | `Arena layout differs: seed 1235` |
| `seeded_arenas.json` | `seeded_arenas`, `seeded_arenas_packaged` | `Arena layout stable: seed 1235` | `Arena layout stable: seed 1235` |
| `seeded_arenas.json` | `seeded_arenas`, `seeded_arenas_packaged` | `Arena layout unstable` (must not appear; `absent_logs`) | not a packaged regex |
| `debug_overlay.json` | `debug_overlay`, `debug_overlay_packaged` | `Debug overlay open at 16, 16` | `Debug overlay open at 16, 16` |
| `debug_overlay.json` | `debug_overlay`, `debug_overlay_packaged` | `Debug overlay moved to 56, 56` | `Debug overlay moved to 56, 56` |
| `debug_overlay.json` | `debug_overlay`, `debug_overlay_packaged` | `Debug overlay click consumed: weapon did not fire` | `Debug overlay click consumed: weapon did not fire` |
| `debug_overlay.json` | `debug_overlay`, `debug_overlay_packaged` | `God mode on` | `God mode on` |
| `debug_overlay.json` | `debug_overlay`, `debug_overlay_packaged` | `Time scale 0.5` | `Time scale 0\.5` |
| `debug_overlay.json` | `debug_overlay`, `debug_overlay_packaged` | `Debug spawn 50: enemies spawned 50` | `Debug spawn 50: enemies spawned 50` |
| `debug_overlay.json` | `debug_overlay`, `debug_overlay_packaged` | `God mode: damage taken 0` | `God mode: damage taken 0` |
| `debug_overlay.json` | `debug_overlay`, `debug_overlay_packaged` | `Weapon fired` (must not appear; `absent_logs`) | not a packaged regex |
| `retry_same_seed.json` | `retry_same_seed`, `retry_same_seed_packaged` | `Drone destroyed: lives 0` | `Drone destroyed: lives 0` |
| `retry_same_seed.json` | `retry_same_seed`, `retry_same_seed_packaged` | `Results screen open: wave 1, kills 0, score 0, medal none` | `Results screen open: wave 1, kills 0, score 0, medal none` |
| `retry_same_seed.json` | `retry_same_seed`, `retry_same_seed_packaged` | `Retry same seed: seed 1234` | `Retry same seed: seed 1234` |
| `retry_same_seed.json` | `retry_same_seed`, `retry_same_seed_packaged` | `Arena layout stable: seed 1234` | `Arena layout stable: seed 1234` |
| `retry_same_seed.json` | `retry_same_seed`, `retry_same_seed_packaged` | `Pool reset: projectiles 2000, enemies 300` | `Pool reset: projectiles 2000, enemies 300` |
| `retry_same_seed.json` | `retry_same_seed`, `retry_same_seed_packaged` | `Live objects after retry: enemies 0, projectiles 0` | `Live objects after retry: enemies 0, projectiles 0` |
| `retry_same_seed.json` | `retry_same_seed`, `retry_same_seed_packaged` | `Live object leaked after retry` (must not appear; `absent_logs`) | not a packaged regex |

### The numbers behind the happy path

The score model is the contract, and the content it reads is the contract:

- A kill scores `10 x multiplier` points.
- The multiplier starts at `x1`, rises one step for each kill that lands
  within 1.5 s of the previous kill, is capped at `x8`, and never falls on
  its own: only damage resets it to `x1`.
- The recorded input keeps the kill cadence under 1.5 s, so the first eight
  kills climb from `x1` to `x8` and the remaining 36 kills are scored at
  `x8`: the wave 1 score is `10 x (1 + 2 + ... + 8 + 8 x 16) = 1640`, the
  wave 2 score is `10 x 8 x 12 = 960`, the wave 3 score is
  `10 x 8 x 8 = 640`, and the run total is `3240`.
- The wave content the numbers read: wave 1 is 24 enemies, wave 2 is 12 and
  wave 3 is 8, so the run ends with 44 kills and a best multiplier of `x8`.
  The enemy types of the waves are the content worker's choice; the
  scenarios pin the counts, not the types.
- The three upgrade cards the seed offers after wave 2 come from the seed
  itself, so the scenario pins the wave and the card count, not the card
  names.

If the implementation's deterministic run produces different numbers (a
slower kill cadence lowers the early multipliers), the scenario JSON and this
table change together, in one change: the table and the scenario are one
contract.

### The other contracts the scripts have to meet

- The drone is a scene object named `Drone`, and it waits at
  `(0, 1, 0)` within 0.05 m: the arena floor is at `y = 0` and the drone
  hovers 1 m above it. Every scenario pins that pose before its input.
- The debug overlay opens at screen `(16, 16)` and is 320 x 260 pixels
  large. Its header strip, the screen rect `(16, 16)` to `(336, 40)`, is the
  drag handle, and a drag from `(100, 28)` to `(140, 68)` moves the window to
  `(56, 56)`. Every pointer event inside the window rect is consumed by the
  overlay and never reaches the weapon.
- The debug commands are bound to keys the scenario runner can inject. The
  engine's `KeyCode` has no function keys, so the specification's `F3`
  binding is not reachable and the overlay opens on `B` instead:

  | Key | Command | Log line |
  |---|---|---|
  | `B` | toggle the debug overlay | `Debug overlay open at 16, 16` |
  | `G` | toggle God Mode | `God mode on` |
  | `K` | skip the wave | the wave director's own wave line |
  | `N` | spawn 50 Swarmers | `Debug spawn 50: enemies spawned 50` |
  | `O` | fill the Overdrive meter | the score state's own meter line |
  | `R` | regenerate the arena with the current seed | `Arena layout stable: seed <seed>` |
  | `Y` | regenerate the arena with seed 1235 | `Arena layout differs: seed 1235` |
  | `X` | destroy the drone | `Drone destroyed: lives 0` |
  | `Z` | enter the wave-10 peak state with God Mode on | `Debug command peak_load: seed 1234 wave 10 peak state ready, god mode on` |

  The `Return` key confirms the results screen, and the confirmation is
  `Retry Same Seed`.
- The game's own `Debug.Log` line when a fire burst starts is `Weapon
  fired`. The debug overlay scenario lists it in `absent_logs`: a click that
  the overlay uses must never start a burst.
- The line `Pool cap exceeded` is what the pool manager writes when a live
  count passes its cap, `Enemy killed twice` is what the score state writes
  when an enemy dies twice in one step, `Arena layout unstable` is what the
  arena generator writes when a regeneration does not repeat its layout, and
  `Live object leaked after retry` is what the pool manager writes when an
  object survives a retry. The scenarios list all four in `absent_logs`.

## Pre-assigned asset GUIDs

The GUIDs are fixed by the main session in `samples/arena-shooter/GUIDS.md`, and
that file is the single source of truth: every script `.meta` file, the
scene YAML, the prefab YAML and the ScriptableObject `.asset` files use the
GUID it lists, verbatim. This unit does not restate the table, so that the
two never drift apart.

What this unit's own files depend on:

| Asset path | GUID | Used by |
|---|---|---|
| `Assets/Scenes/Arena.unity` | `089c164daa84ad24b5175e483c8c1ee3` | `ProjectSettings/EditorBuildSettings.asset` |

The assets the scenarios need that `GUIDS.md` does not list yet are the
`Drone` prefab, the enemy definitions and prefabs of the types the waves
that are not covered by the two listed enemy definitions use, the wave assets
of waves 4 to 9, the weapon definitions of the weapons the drone picks up
after wave 4 and wave 8, and the remaining upgrade cards. The content worker
assigns those GUIDs and adds them to `GUIDS.md`. The scenario contract does
not depend on their identifiers: it pins the wave counts (24, 12 and 8
enemies), the pool sizes (2,000 projectiles and 300 enemies) and the seeds
(1234 and 1235), and every other number is the game's own.

The script namespace is `Unitas.Samples.ArenaShooter` for the eleven
gameplay scripts. The four ScriptableObject type scripts
(`WaveDefinition.cs`, `WeaponDefinition.cs`, `EnemyDefinition.cs` and
`UpgradeDefinition.cs`) carry the namespace too, and their GUIDs are the
ones `GUIDS.md` lists, because every `.asset` file references its type
script by GUID.

## Deferred slices

The scenarios above cover S2 (happy path), S3 (peak load), S4 (seeded
arenas), S12 (debug overlay) and the retry half of S16. The rest of the
specification's slices are deferred and have no scenario yet:

- **S1** open and inspect, and **S11** editor commands: the custom
  inspector and the Wave Designer window do not exist yet, which is why the
  headless editor entries are disabled.
- **S5** combo, graze and Overdrive, **S6** upgrades and synergy, **S7**
  effects and materials, **S8** and **S9** the leaderboard and its failures,
  **S10** data-driven content, **S13** shake, rumble and sound, **S14**
  events and messages, **S15** the project tests, and the build half of
  **S16**.
- The damage reset of the multiplier, the graze meter, the upgrade synergies,
  the pending-score queue, the generated walls blocking the drone and the
  per-quality visual checkpoints are part of those deferred slices: the
  scripts implement them, but no scenario proves them yet.

## How to run it

```sh
# the samples lane for this project only
python3 -m tools.verify_samples --project arena-shooter

# one scenario on its own, against the staged bundle
dotnet editor/Unitas.Editor/bin/Release/net8.0/Unitas.Editor.dll -batchmode -nographics -quit \
  -projectPath samples/arena-shooter \
  -runScenario samples/arena-shooter/Scenarios/happy_path_replay.json
```

The lane is red on this tree: the scene, the content and the scripts the
scenarios drive do not exist yet.

## Known repository consequence

The repository's own sample-set tests pin the directory list of `samples/`
and the project list of the checked-in proof manifests
(`tools/test_sample_manifest_front_ends.py`). They must learn the
`arena-shooter` project before `make verify` is green again; that file is
outside this unit's scope.
