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
  - `sample-proof.json` — the proof manifest: the four scripted entries and
    the two headless editor entries (`editor_settle`, `editor_drive`). The
    `packaged_replay` front end is honestly omitted: the packaged proof comes
    with the build slice that follows.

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

- `settle` and `editor_settle` are enabled and green: the kart rests on its
  suspension at the analytic ride height in the scripted front end and in the
  headless editor front end.
- `drive`, `steer` and `brake` are authored (`Scenarios/drive.json`,
  `Scenarios/steer.json`, `Scenarios/brake.json`) but are **not** listed in
  the manifest yet. The player host does not materialize the managed
  `WheelCollider` components for a staged scene — the bridge only builds them
  from the editor's cooked scene JSON — so `KartDrive.cs` finds no wheel
  component, never commands the motor torque, and the kart cannot be driven
  from a script in a packaged run. The scripted front end still runs the
  scenario files, so they are ready to enable as soon as the bridge
  materializes the wheels for a staged scene.

The expected positions in the scenarios are the analytic values above.
