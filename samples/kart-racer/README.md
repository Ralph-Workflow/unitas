# Kart Racer (suite game 06, first slice)

`samples/kart-racer` is the Unity `2022.3.62f1` project skeleton for the kart
racer, the sixth game of the product specification. It is the first slice of
suite game 06: one flat test track, one drivable kart, and the scripted
scenarios that pin the vehicle behaviour (settle, drive, steer, brake).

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
    `z = 0`; crossing it counts a lap.
  - The `Kart` prefab instance at `(0, 0.74, -6)`, in front of the lap line.
  - The HUD (`HudCanvas` with the `SpeedLabel` and `LapLabel` texts).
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
    stop distance in the log.
  - `RaceLogic.cs` counts the laps from the `LapTrigger` trigger events and
    writes the speed and the lap counter into the HUD texts.
- **Playtest Scenarios (`Scenarios/`, five files)**:
  - `settle.json` — the kart rests on its suspension at the analytic ride
    height: the suspension carries the 150 kg body on four springs, so the
    compression is `0.5 * 0.3 + 150 * 9.81 / (4 * 35000) = 0.1605 m`, the
    wheel attachment sits `0.3 + 0.35 - 0.1605 = 0.4895 m` above the road and
    the body origin rests at `0.7395 m`. The checkpoint pins the kart at
    `(0, 0.7395, -6)` within 0.05 m.
  - `drive.json` — the motor torque reaches the 10 m/s target speed and the
    kart crosses the lap line; the entry runs with `--repeat 2`, which is the
    PHY-004 repeatability clause: the same run must produce the same end
    state twice.
  - `steer.json` — the grip holds the turn line: the kart drives straight,
    steers right and ends on the turn line within 2.5 m.
  - `brake.json` — the brake stops the kart within the 6 m braking distance
    bound the kart itself reports (`Kart brake stop distance ... within 6.0 m
    bound`).
  - `sample-proof.json` — the proof manifest: the four scripted entries
    (`settle`, `drive`, `steer`, `brake`) and the two headless editor
    entries (`editor_settle`, `editor_drive`). `drive` carries `--repeat 2`,
    so the lane also proves that two runs of the same scenario give the same
    result. The `packaged_replay` front end is honestly omitted: the
    packaged proof comes with the build slice that follows.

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

The proof manifest registers every authored scenario: `settle`, `drive`,
`steer` and `brake` in the scripted front end, and `editor_settle` and
`editor_drive` in the headless editor front end. `drive` runs with
`--repeat 2`, so the lane also proves that two runs of the same scenario give
the same result (PHY-004).

The lane is red on the driving entries today (measured on this host on
2026-12-02), and the log says why: the kart rests on its suspension at the
analytic ride height, but it never travels down the track. The staged
bundle's cooked scene carries the four wheels with their suspension and
friction curves, and the bridge binds a `WheelCollider` to each of them, so
the wheels are there — but every driving run ends at the spawn depth
`z = -6.0`, so the motor torque produces no forward motion. The kart never
reaches its 10 m/s target speed and never crosses the lap trigger, so
neither `Kart target speed 10.0 m/s reached` nor `Lap 1 completed` reaches
the log. The brake scenario is the mirror image: the kart never moved, so
the brake has nothing to stop and reports `Kart brake stop distance 0.0 m
within 6.0 m bound`, which the two brake log checkpoints pin, while the stop
position checkpoint (the kart is expected to stop at `z = 10`) fails. The two
front ends agree on the measured pose: the scripted and the headless editor
drive runs both observe `(-0.255, 0.739, -6.0)`. The drive entry runs with
`--repeat 2` and the two runs agree (`repeatable: true`), so the
repeatability clause holds.

The whole kart lane is red today, `settle` and `editor_settle` included
(measured on this host on 2026-12-03): the kart settles at the analytic ride
height but drifts sideways, so `settle` observes `(-0.36, 0.74, -6)` and
misses the 0.05 m box at `(0, 0.7395, -6)`. The checkpoint is evaluated at
the end of the settle tick (the second and last step of the scenario), so it
pins the pose the kart rests in and not the pose the scene loads it in
(`(0, 0.74, -6)`); the follow-up wave tightens the height tolerance so the
check can tell a settled suspension from a kart that never dropped.

The native side carries the same defect as a committed test: the runtime
test `vehicle_cooked_authored_kart_four_wheels_drive_forward_and_settle`
(`crates/unitas-runtime/tests/runtime/physics_tests.rs`) fails with "the
driven kart lost its ground contact", and the two oracle tests
`kart_rests_at_ride_height_without_drift_through_the_player_loop` and
`kart_drives_forward_and_repeats_under_motor_torque_through_the_player_loop`
fail on the same root cause. The expected positions in the scenarios stay
the analytic values above until the follow-up wave re-tunes them against the
vehicle that actually drives.
