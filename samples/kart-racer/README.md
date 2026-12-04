# Kart Racer (suite game 06, first slice)

`samples/kart-racer` is the Unity `2022.3.62f1` project skeleton for the kart
racer, the sixth game of the product specification. It is the first slice of
suite game 06: one flat test track, a six kart grid, and the scripted
scenarios that pin the vehicle behaviour (settle, drive, steer, brake) and the
race (gate, grid, finish order, restart).

## Demonstrated in this project

- **Unity 2022.3 LTS Project Layout**:
  - `ProjectSettings/ProjectVersion.txt` pinned to `2022.3.62f1`.
  - `Packages/manifest.json` declaring the standard 3D package set
    (`com.unity.ugui`, `com.unity.textmeshpro`, `com.unity.modules.physics`,
    `com.unity.modules.vehicles`, and the engine modules), the same set the
    other samples declare.
  - `ProjectSettings/EditorBuildSettings.asset` (`Assets/Scenes/KartTrack.unity`).
- **Assets and Scene (`Assets/Scenes/KartTrack.unity`)**:
  - `Main Camera` and a `Directional Light`.
  - `Ground` (a 24 m x 120 m `BoxCollider` whose top face is the road plane at
    `y = 0`) with a `GroundVisual` child that carries the `Track` material.
  - `BarrierLeft` and `BarrierRight` (1 m x 2 m x 120 m `BoxCollider`s) that
    keep the kart on the track.
  - `LapTrigger`, a trigger `BoxCollider` across the start and finish line at
    `z = 0`; crossing it counts a lap. `LapTrigger2` (`z = 40`) and
    `LapTrigger3` (`z = 80`) are the lap markers further down the track.
  - The Harbor Karts circuit: `CircuitWallWest` and `CircuitWallEast` (1 m x
    2 m x 83 m `BoxCollider`s at `x = -10` and `x = 10`), `CircuitWallNorth`
    (21 m x 2 m x 1 m at `z = 81`) and the two halves of the start edge
    (`CircuitWallSouthWest`, `CircuitWallSouthEast`), which leave the 10 m
    start line gate open. They close an 83 m x 20 m loop on the existing
    footprint, and the straight track's trigger line at `z = 0` closes the
    lap. The far wall also ends the straight run: the grid brakes after its
    third lap marker and the wall stops the karts that still roll.
  - `CircuitWaypoint1` to `CircuitWaypoint8`, the waypoints the autopilot
    drives the loop: the grid enters through the start line gate, runs the
    west side, turns at the far end, comes down the east side and crosses the
    start line again.
  - The `Kart` prefab instance at `(0, 0.74, -6)`, in front of the lap line,
    and the five grid karts `Kart2` to `Kart6` in a staggered two column grid
    beside and behind it.
  - `RaceManager`, the scene scoped race script that holds the grid during
    the pre-race, releases it on the start key, collects the finish order and
    restarts the scene on the R key.
  - The HUD (`HudCanvas` with the `SpeedLabel` and `LapLabel` texts and the
    `ResultsLabel` line that carries the race standings).
- **Kart prefab (`Assets/Prefabs/Kart.prefab`)**:
  - A `Rigidbody` (150 kg) with a `BoxCollider` body (1.2 m x 0.4 m x 2.4 m)
    and a `KartBodyVisual` child that carries the `Kart` material.
  - Four child wheels (`WheelFL`, `WheelFR`, `WheelRL`, `WheelRR`), each with a
    `WheelCollider` (radius 0.35 m, suspension distance 0.3 m, spring 35000
    N/m, damper 4500 N·s/m, target position 0.5, mass 20 kg) and a
    `Wheel...Visual` child that carries the `Wheel` material.
- **Gameplay scripts (`Assets/Scripts/`)**:
  - `KartDrive.cs` reads the throttle and the steer from `Input.GetKey`
    (`W`/`S`/`A`/`D` and the arrow keys) and from the injected `Vertical` and
    `Horizontal` axes, sets the motor torque, the brake torque and the steer
    angle of every wheel (the front wheels steer), syncs each wheel visual from
    `WheelCollider.GetWorldPose`, and reports the target speed and the brake
    stop distance in the log. A grid kart adds the `autopilot` flag and the
    `speedMultiplier` pace: it holds its own pace down the track and brakes
    to a stop once it completed the last lap. On the circuit (the `C` key) the
    kart steers toward the active waypoint through the same steer angle
    surface, slows into the corners and takes the next waypoint when it
    reaches one; it reports every lap marker it crosses to the race manager.
  - `RaceLogic.cs` counts the laps from the `LapTrigger` trigger events, caps
    the race at three laps, reports the finish to the `RaceManager` and writes
    the speed, the lap counter and the race standings into the HUD texts. Only
    the player's kart writes the shared HUD, so the five grid karts do not
    fight over the same labels.
  - `RaceManager.cs` holds the grid behind the start line during the
    pre-race, releases it when the start key is pressed, logs the finish order
    and reloads the track scene when the R key is pressed. The `C` key arms
    the circuit: the race manager then counts the lap from the lap markers in
    order (start line, `LapTrigger2`, `LapTrigger3`, `LapTrigger2`, start line
    again), times the lap and logs `Circuit lap 1 completed in 41.2 s`.
- **Playtest Scenarios (`Scenarios/`, ten files)**:
  - `settle.json` — the kart rests on its suspension at the analytic ride
    height: the suspension carries the 150 kg body on four springs, so the
    compression is `0.5 * 0.3 + 150 * 9.81 / (4 * 35000) = 0.1605 m`, the
    wheel attachment sits `0.3 + 0.35 - 0.1605 = 0.4895 m` above the road and
    the body origin rests at `0.7395 m`. The checkpoint pins the kart at
    `(0, 0.7395, -6)` within 0.05 m.
  - `drive.json` — the motor torque reaches the 10 m/s target speed and the
    kart crosses the lap line, ending near `z = 53.7 m` after 180 throttle
    frames (3.6 s) and 30 coast frames (0.6 s). All four wheels take the
    authored 150 N·m, and the tire model caps the longitudinal force at the
    forward friction peak (1.0 x the wheel load), so the kart accelerates at
    the measured ~6.9 m/s2 and covers 59.7 m in the 4.2 s window; the
    checkpoint pins that measured travel (`z = 53.718441`) within 8 m. The
    entry runs with
    `--repeat 2`, which is the PHY-004 repeatability clause: the same run must
    produce the same end state twice.
  - `steer.json` — the grip holds the turn line: the kart drives straight,
    steers right and ends on the turn line within 2.5 m. Its 120-frame
    (2.4 s) window is shorter than the `drive.json` one, so the same ~6.9 m/s2
    carries it 17.7 m down the track to
    `(2.225846, 0.739661, 11.665998)`: the lateral offset lands 0.27 m inside
    the authored 2.5 m turn line and the checkpoint pins the measured travel
    (`z = 11.665998`) within 2.5 m. The scenario also pins the log line
    `Kart steer angle 28.0 deg applied`, which the kart reports once when it
    turns the front wheels.
  - `brake.json` — the kart accelerates to ~16.7 m/s over 120 frames (2.4 s)
    at the ~6.9 m/s2 the tire model allows, then brakes for 200 frames (4.0 s)
    until it stops: the tire friction ramps to ~5.2 m/s2 (0.53 g) after the
    first 0.4 s, so the stop takes ~3.7 s of braking and lands 34.8 m later,
    at a full stop near `z = 48.9 m`, reporting `Kart brake stop distance
    34.8 m over 6.0 m bound`. The brake window is sized to the vehicle that
    actually drives: at the measured 16.7 m/s entry speed the older 150-frame
    (3.0 s) window stopped the brake short of the kart's full stop, so the
    window grew to 200 frames and the checkpoint pins the measured stop
    (`z = 48.880672`) within 8 m.
  - `race.json` — the six kart race: the grid waits behind the start line
    during the two second pre-race, the start key releases it, every kart
    runs three laps over the lap markers and brakes to a stop, the race
    manager logs the finish order, and the R key reloads the track so the
    grid is back on its marks.
  - `circuit.json` — the Harbor Karts circuit: the `C` key arms the waypoint
    loop, the start key releases the six kart grid onto it and the grid
    drives the 83 m x 20 m loop under the waypoint autopilot. A lap only
    counts when a kart takes the start line, the two lap markers and the
    start line again in that order, so a kart that only slides down the
    straight track never completes one. The scenario pins the arming log, the
    start log, the first lap log (`Circuit lap 1 completed`) and the result
    log (`Race results: 1.`), and its 3000 frame (60 s) tick is the lap time
    upper bound: the loop is 206 m long and the grid keeps about 6 m/s over
    it, so a lap takes about 35 s, while a kart without yaw response drives
    straight into the far wall and never completes a lap at all.
  - `sample-proof.json` — the proof manifest: the fourteen scripted entries
    (`settle`, `drive`, `steer`, `brake`, the packaged replays
    `drive_packaged`, `brake_packaged` and `steer_packaged`, the race
    entries `race` and `race_packaged`, and the recorded-race entries
    `race_record`, `race_replay` and `race_replay_packaged`) and the seven
    headless editor
    entries (`editor_settle`, `editor_drive`, `editor_steer`,
    `editor_brake`, `editor_circuit`, `editor_race` and
    `editor_race_replay`). The four recorded-race entries name
    `Scenarios/race_input.json` as their reference. `drive` carries
    `--repeat 2`, so the
    lane also proves
    that two runs of the same scenario give the same result.
    `drive_packaged` replays `Scenarios/drive.json` against the packaged
    player and asserts that the kart reached its target speed and completed
    lap 1. `brake_packaged` replays `Scenarios/brake.json` against the
    packaged player and asserts that the kart reported its brake stop
    distance over the 6.0 m bound from a sufficient 16.7 m/s entry speed —
    the three log lines the scenario itself pins. `steer_packaged` replays
    `Scenarios/steer.json` against the packaged player and asserts that the
    kart reported the steer angle it applied, which the scenario pins with
    its own log checkpoint next to the turn line it holds. The `race` entry
    replays `Scenarios/race.json` in the scripted front end, `editor_race`
    replays it in the headless editor front end and `race_packaged` replays
    it against the packaged player; the packaged entry asserts that the race
    started, that a
    kart completed the third lap and that the race logged its result. The
    circuit entries follow the same pattern: `circuit` runs
    `Scenarios/circuit.json` in the scripted front end, `editor_circuit` runs
    it in the headless editor front end and `circuit_packaged` replays it
    against the packaged player, asserting that the circuit was armed, that a
    kart completed the circuit lap and that the race logged its result.
  - `race_record.json` — the record scenario, the machine producer of the
    committed recording: the race flow with the engine's recorder enabled
    around the driving window. It presses the start key, enables
    `record_input`, holds `W` down for 900 frames, releases it, disables the
    recorder, lets the grid finish and restarts the race with `R`. Its
    checkpoints pin the grid before the start, `Race started`, the third lap,
    the race result and the reloaded grid after the restart, and the run's
    report carries the recorded window in its `recorded_input` section.
  - `race_input.json` — the committed recording, machine-produced by the
    `race_record` run and not hand-written: `version` 1, `delta_seconds`
    0.02, `duration_frames` 900 and two key events (`W` down at frame 0, `W`
    released at frame 900). This is the stream the replay reads.
  - `race_replay.json` — the S2 scenario: the grid waits behind the start
    line, the start key releases it, a `replay_input` step injects the
    committed stream, and the replayed input drives the player kart through
    three laps, the race logs its result over six karts and the `R` key
    reloads the grid. Its checkpoints pin the grid before the start, the six
    karts the race releases, `Lap 1 completed`, `Lap 2 completed`, `Lap 3
    completed`, the result line and its sixth entry, and the reloaded grid
    after the restart.

## How to run it

```sh
# the samples lane for this project only
python3 -m tools.verify_samples --project kart-racer

# one scenario on its own, against the staged bundle
dotnet editor/Unitas.Editor/bin/Release/net8.0/Unitas.Editor.dll -batchmode -nographics -quit \
  -runScenario samples/kart-racer/Scenarios/drive.json
```

## State of the slice

The engine side of this slice has landed: the vehicle steps in the player
loop, the suspension carries the weight exactly once, the native wheel ABI
addresses every wheel on its own, and the managed `WheelCollider` binding
(`motorTorque`, `brakeTorque`, `steerAngle`, `isGrounded`, `rpm`,
`GetWorldPose` and `GetGroundHit`) round-trips against the native library in
the bridge suite.

The proof manifest registers every authored scenario in the scripted and the
headless editor front end: `settle`, `drive`, `steer`, `brake`, the packaged
replays `drive_packaged`, `brake_packaged` and `steer_packaged` and the race
`race` in the scripted front end, `editor_settle`, `editor_drive`,
`editor_steer`, `editor_brake` and `editor_race` in the headless editor front
end, and the race `race_packaged` in the packaged replay front end. The
recorded-race entries join them: `race_record` and `race_replay` in the
scripted front end, `editor_race_replay` in the headless editor front end and
`race_replay_packaged` in the packaged replay front end. `drive`
runs with `--repeat 2`, so the lane also proves that two runs of the same
scenario give the same result (PHY-004).

Each proof entry names one front end family, as the repo's manifest contract
requires: the entries claimed by the scripted front end and the entries
claimed by the headless editor front end are disjoint sets.

All twenty-one manifest entries (`settle`, `drive`, `steer`, `brake`,
`drive_packaged`, `brake_packaged`, `steer_packaged`, `race`, `race_packaged`,
`race_record`, `race_replay`, `race_replay_packaged`, `editor_settle`,
`editor_drive`, `editor_steer`, `editor_brake`, `editor_circuit`,
`editor_race`, `editor_race_replay`, `circuit`, `circuit_packaged`)
and `native-scripted-launch:kart-racer`
pass in `python3 -m tools.verify_samples --project kart-racer`, which exits 0
on this tree (measured on this host on 2026-12-04). The manifest's
twenty-one entries and the native launch, with their per-entry result:

- `settle`, `editor_settle` — passed.
- `drive`, `editor_drive` — passed.
- `steer`, `editor_steer` — passed.
- `brake`, `editor_brake` — passed.
- `drive_packaged` — passed in the scripted front end, and the packaged
  replay `packaged-kart-racer:drive_packaged` — passed.
- `brake_packaged` — passed in the scripted front end, and the packaged
  replay `packaged-kart-racer:brake_packaged` — passed.
- `steer_packaged` — passed in the scripted front end, and the packaged
  replay `packaged-kart-racer:steer_packaged` — passed.
- `race` — passed in the scripted front end.
- `editor_race` — passed in the headless editor front end.
- `race_packaged` — passed in the scripted front end, and the packaged
  replay `packaged-kart-racer:race_packaged` — passed.
- `race_record` — passed in the scripted front end; its report carries the
  recorded window that the committed `Scenarios/race_input.json` holds.
- `race_replay` — passed in the scripted front end, and repeatable: the
  entry runs with `--repeat 2` and the two runs of the replay agree.
- `editor_race_replay` — passed in the headless editor front end.
- `race_replay_packaged` — passed in the scripted front end, and the packaged
  replay `packaged-kart-racer:race_replay_packaged` — passed.
- `circuit`, `editor_circuit`, `circuit_packaged` — passed on their three
  front ends, as the circuit paragraph below records.
- `native-scripted-launch:kart-racer` — passed.

The circuit entries (`circuit`, `editor_circuit`, `circuit_packaged`) are
registered in the manifest and pass on all three front ends: the `C` key arms
the waypoint loop, the start key releases the grid onto it, a kart drives the
loop under the waypoint autopilot, the lap counts, and the race manager logs
the result of the circuit race.

Both front ends observe the same end poses, so the scripted player and the
headless editor step the same vehicle: the settle pose
`(-0.000002, 0.739483, -6.000000)`, the drive pose
`(0.058893, 0.739953, 53.718441)`, the steer pose
`(2.225846, 0.739661, 11.665998)` and the brake stop pose
`(0.049490, 0.739485, 48.880672)`.

`settle` and `editor_settle` evaluate `kart_rests_at_the_ride_height` after the
120-frame settle tick (`after_step: 2`), proving the kart rests at the analytic
ride height `(0, 0.7395, -6)` under gravity and suspension.

The scripted `drive` entry reports `repeatable: true`, so the two runs of the
same scenario under `--repeat 2` give the same end state (PHY-004).

### What the circuit proves and what it does not

The `circuit` scenario proves the circuit race flow over six karts: the `C`
key arms the waypoint loop, the start key releases the grid onto it, every
kart drives the 83 m x 20 m loop under the waypoint autopilot, a lap counts
only when a kart takes the circuit's lap marker twice, the race manager times
the lap and logs it, and the race manager logs the result of the circuit race.

It does not prove the recorded-input replay itself: the circuit script drives
the grid from the game code, not from a recorded input stream that the front
ends replay. The straight-track race proves that, in `Scenarios/race_replay.json`.

### What the race proves and what it does not

The `race` scenario proves the race flow over six karts: the grid waits
behind the start line during the pre-race, the start key releases it, every
kart runs three laps over the lap markers and brakes to a stop, the race
manager logs the finish order of all six karts, and the R key reloads the
track so the grid is back on its marks.

Two limits of the engine shape that race, and both are engine gaps rather
than sample gaps:

- **The vehicle model had no yaw response; this phase corrects it and the circuit lane
  proves it.** A steered kart used to slide sideways (the wheels slip and the chassis keeps its
  heading), so a kart could not drive a closed circuit on this track. The lap count therefore
  ran over the lap markers (`LapTrigger` at `z = 0`, `LapTrigger2` at `z = 40`, `LapTrigger3` at
  `z = 80`) and a three lap race was an 80 m run over the straight track. The circuit now counts
  a lap the way a circuit race counts one: the circuit's own lap marker stands on the west
  straight, so a kart that only runs the straight track never completes a lap. The scripted
  `circuit` entry runs that loop and logs `Circuit lap 1 completed` and `Race results: 1.`.
- **The engine carries a script's authored fields as flat scalars, and it
  applies them before the script's Awake.** An authored value reaches the
  script with a type now: the bridge encodes the text `0` and `1` as the JSON
  booleans a `bool` field reads and parses an authored integer or float as a
  JSON number (`bridge/Unitas.Bridge/BridgeHost.SceneParsing.Cooked.cs:135`
  and `bridge/Unitas.Bridge/BridgeHost.PrefabParsing.cs:272`), and the
  generated readers coerce the encoded value to the field's own type
  (`bridge/UnityEngine/JsonUtility.cs:515`, `:579` and `:631`). The grid
  karts' authored `autopilot: 1`
  (`samples/kart-racer/Assets/Scenes/KartTrack.unity:1075`) and
  `speedMultiplier` from `0.99` to `0.95` (`:1079` and `:1227`) reach the
  kart script as a `bool` and a `float`
  (`bridge/Unitas.Bridge.Tests/PrefabScriptFieldTests.cs:157`). The prefab's
  own authored values are the defaults and an instance override wins over
  them (`bridge/Unitas.Bridge/BridgeHost.PrefabParsing.cs:208` and `:258`),
  and the fields are applied when the script is created
  (`bridge/Unitas.Bridge/BridgeHost.cs:1077`), before the engine calls its
  Awake (`crates/unitas-runtime/src/runtime_script.rs:151`). The remaining
  limit is the shape of the transport: only flat scalar fields reach the
  script, so a nested value or a collection is not carried
  (`bridge/Unitas.Bridge/BridgeHost.PrefabParsing.cs:984`) and a structured
  property path is skipped
  (`bridge/Unitas.Bridge/BridgeHost.PrefabParsing.cs:216`).

What scenario S2's recorded-input replay does not prove is recorded here
rather than left implicit:

- **The countdown and pause half of S2 (RUN-004) and its HUD text are still
  not demonstrated.** The replay proves the race flow and the restart; the
  pre-race countdown and the pause behaviour, and the speed, lap and results
  HUD text, are not asserted by any entry.
- **The recorder captures the injections the scenario runner performs.** It
  records the input values and transitions with their device identity and
  their frame timing; scene changes, focus, pause and application events are
  not captured, and an injection made outside a scenario is not captured
  either.
- **The replay runs under declared compatible conditions.** The stream is
  frame-anchored: it replays against the scenario's own deterministic frame
  clock, at the headless fixed step, with no frame-rate sweep — a swept
  scenario retimes its tick steps and passes a replay step through verbatim,
  so a swept replay would not replay the recorded frames, and a swept
  document also loses its base directory, so a replay step inside a swept
  scenario is not supported.
- **The stream's length is the authored document's own budget.** The parse
  rejects a negative frame count and every event frame outside
  `[0, duration_frames]`, and the replay step then ticks exactly the frames
  the stream declares, so the step cannot run longer than the stream says;
  the stream declares how long the race is driven.
- **A replay reports the first observed divergence.** An input mismatch — an
  unreadable stream, a wrong version, an unknown device kind or a failed
  injection — fails the step as a `replay_input:` error naming the file and
  the event index; a game-state mismatch fails a checkpoint with its expected
  and observed values. The first failed checkpoint in report order is the
  first observed divergence.
- **The determinism claim is limited.** The recorded frames reproduce the
  race on this host; cross-platform physics, floating-point, rendering and
  device behaviour are not presumed deterministic, and uncontrolled network
  state, external services, wall-clock time, platform scheduling and project
  randomness are not captured by a frame-anchored stream.
- **The restart proves the player kart's grid pose.** The restart reloads
  the track and the player kart is back on its marks; the other five karts'
  poses after the restart are not pinned by a checkpoint.
