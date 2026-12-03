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
    kart crosses the lap line, ending near `z = 36 m` after 180 throttle
    frames (3.6 s) and 30 coast frames (0.6 s); the entry runs with
    `--repeat 2`, which is the PHY-004 repeatability clause: the same run must
    produce the same end state twice.
  - `steer.json` — the grip holds the turn line: the kart drives straight,
    steers right and ends on the turn line within 2.5 m.
  - `brake.json` — the kart accelerates to ~11.9 m/s over 120 frames (2.4 s),
    then brakes for 150 frames (3.0 s) at ~0.5g asymptote friction
    (`d = v^2 / (2 * a) ≈ 11.9^2 / (2 * 4.905) ≈ 14.4 m`), coming to a full
    stop near `z = 29 m` and reporting `Kart brake stop distance ... over 6.0 m
    bound`.
  - `sample-proof.json` — the proof manifest: the five scripted entries
    (`settle`, `drive`, `steer`, `brake` and the packaged replay
    `drive_packaged`) and the four headless editor entries
    (`editor_settle`, `editor_drive`, `editor_steer`, `editor_brake`). `drive`
    carries `--repeat 2`, so the lane also proves that two runs of the same
    scenario give the same result. `drive_packaged` replays `Scenarios/drive.json`
    against the packaged player and asserts that the kart reached its target
    speed and completed lap 1.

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

The proof manifest registers every authored scenario in both front ends:
`settle`, `drive`, `steer` and `brake` in the scripted front end, and
`editor_settle`, `editor_drive`, `editor_steer` and `editor_brake` in the
headless editor front end. `drive` runs with `--repeat 2`, so the lane also
proves that two runs of the same scenario give the same result (PHY-004).

All eight scenario entries (`settle`, `drive`, `steer`, `brake`,
`editor_settle`, `editor_drive`, `editor_steer`, `editor_brake`) and
`native-scripted-launch:kart-racer` pass in `python3 -m tools.verify_samples --project kart-racer`.
`settle` and `editor_settle` evaluate `kart_rests_at_the_ride_height` after the
120-frame settle tick (`after_step: 2`), proving the kart rests at the analytic
ride height `(0, 0.7395, -6)` under gravity and suspension.
