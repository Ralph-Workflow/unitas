# Marble Rush — sample status

This file records the **demonstrated** state of the sample, as the product
specification for it (`docs/product-specification/sample-games/01-marble-rush.md`)
requires: every behavior the document asks for that is not demonstrated is
reported with its real state, never hidden.

## What the sample contains

- One title scene, `Assets/Scenes/Title.unity`, carrying the title-screen menu
  and settings canvas alongside `AttractGhost` (`MeshFilter`, `MeshRenderer`,
  `TrailRenderer`, and `GhostReplay` with `attractMode: 1`), which loops an
  attract-mode route across the title scene (`Scenarios/attract_ghost.json`).
- One gameplay scene, `Assets/Scenes/MarbleRush.unity`: the first arena (a 12 x 12
  unit floor with four walls), one marble (`PlayerBall`, radius 0.5,
  `m_CollisionDetection: 1`, with a `TrailRenderer` speed trail gated by
  `PlayerController` at `10 m/s`), a trigger boost pad (`BoostPad` with
  `Assets/Materials/BoostPad.mat`, accelerating the marble to `16.0 m/s`), a
  pickup sensor, a directional light and one camera (`Main Camera`). The
  pickups are partly authored as prefab instances
  (`Assets/Prefabs/Pickup.prefab`, `PickupGold.prefab`) under the `Pickups`
  root, next to four authored pickup objects, and the scene also carries an
  authored prop (`ArenaProp`), a collect burst, a landing dust effect and the
  collect chime.
- Two more arena scenes, `Assets/Scenes/Arena2.unity` (the Clockwork arena) and
  `Assets/Scenes/Arena3.unity` (the Sky Garden arena), each carrying
  `PlayerBall` with `m_CollisionDetection: 1`, kinematic moving blocks and
  sweepers (`m_IsKinematic: 1`), and the `ArenaController` script that lays
  that arena's twelve pickups on the arena's own layout and drives the Sky
  Garden's moving blocks with `Rigidbody.MovePosition` in `FixedUpdate`.
  `Assets/Scenes/Arena3.unity` also carries a nested prefab instance of
  `Assets/Prefabs/NestedPickupCluster.prefab` (which itself nests a
  `Pickup.prefab` instance and overrides its name and local Y position) with
  scene-level overrides (`NestedPickupCluster` at `(-4.5, 0, 4.5)` and inner
  child name `NestedPickupStar`). Their scenario `Scenarios/arenas_2_3.json`
  passes 11 of 11 checkpoints with `--repeat 2` and runs in the
  `make verify-samples` scenario list, alongside `Scenarios/arena_sweeper.json`
  and `Scenarios/nested_prefab.json`.
- One physics-probe scene, `Assets/Scenes/PhysicsLab.unity`, used by the
  physics scenarios; it is not an arena and carries no game scripts. It now
  also carries the bodies the S11 scenarios need: the `EdgeMarble` (a 2 kg
  sphere with `m_Drag: 0.5`, `m_Interpolate: 1` and `m_CollisionDetection: 2`),
  the `EdgeWall` corner (`EdgeWall`, `EdgeWall_Side` and `EdgeWall_End`), the
  `ArenaBumper` sphere with
  `Assets/Materials/ArenaBumper.physicMaterial` (`m_Bounciness: 1.4`,
  `m_BounceCombine: 2`, Unity's Maximum rule), the `TriggerPairA` and
  `TriggerPairB` trigger spheres that carry no Rigidbody, and the dynamic
  `PushedMarble` next to the kinematic `Pusher`. It also carries the two
  objects the mesh-and-compound scenario needs: a GameObject whose
  `MeshCollider` names the concave frame mesh under `Assets/Models/`, and a
  GameObject that carries a `BoxCollider` and an offset `SphereCollider`.
- Fourteen scripts under `Assets/Scripts/`: `ArenaController`,
  `GameFlowController`, `GhostReplay`, `GoldPickupMarker`, `HudController`,
  `PhysicsLabProbe`, `Pickup`, `PlayerController`, `RecordsStore`,
  `ReducedMotion`, `Rotator`, `SavedState`, `ScoreManager`,
  `SettingsController`.
  Every script file has its `.meta` file, `RecordsStore.cs.meta` included
  (GUID `6f708192a3b4c5d6e7f8091a2b3c4d5e`), so the GUID hygiene gap is
  closed.
- The gameplay scripts use the Unity-canonical message style: the magic methods
  are `private` and non-virtual (`private new void Awake()`, `private new void
  Update()`, `private new void OnTriggerEnter(Collider other)`) and the engine
  reaches them through the generated glue handler. The `new` keyword is
  required because the engine's `MonoBehaviour` declares the same methods as
  `public virtual`; without it the compiler reports CS0114.
- Project settings for the Built-in render pipeline, Unity 2022.3.62f1.

## Browser target — observed status

**Browser scripting status: input-driven gameplay is wired in the browser — the managed clock, the `Input` provider, the `Physics` 3D and 2D and `CharacterController` providers, runtime-created objects, a materialized `Rigidbody` seeded from the simulated body, and per-frame coroutine and `Invoke` pumps — with the remaining provider surfaces still limited.** The `make verify-web` lane packages this sample's gameplay scene
(`Assets/Scenes/MarbleRush.unity`) into the .NET WebAssembly player host,
boots that packaged app in a real browser, and proves that the scene renders
(the lane's frame-count floor and its canvas-pixel oracle), that browser input
reaches the engine (a trusted key flip moves `keyState` 0 to 1 to 0), that the
native profiler clock advances, and that the audio path emits a tone. For
managed scripting, the browser host loads this sample's packaged
`Assembly-CSharp.dll` and its generated `Unitas.Generated.dll` glue into a
collectible load context before the cooked scene loads, then installs the
engine's script callbacks on the native runtime
(`RuntimeInterop.unitas_runtime_set_script_callback` in
`bridge/Unitas.PlayerHost.Web/Host.cs`). The native runtime binds this scene's
script entities to managed scripts through `ScriptLifecycleHost.CreateScript`
(`bridge/Unitas.Bridge/ScriptLifecycle.cs`), which attaches each script to the
native entity it belongs to (`SceneAttachment.AttachScriptToEntity`), and the
native runtime then drives `Awake()`, `OnEnable()`, and `Start()` over those
scripts with per-script exception containment. The browser host forwards the
engine's per-frame and contact slots the same way: `FixedUpdate`, `Update`,
`LateUpdate`, `OnDisable`, `Destroy`, `Collision`, and `Trigger` run the
packaged scripts' own callback bodies, with the same exception containment at
the unmanaged boundary. `unitas-scene-facts` publishes
`scriptSceneBoundCount`, the number of packaged scripts the scene bound to a
native scene entity, `scriptInitializedCount`, the number whose lifecycle
callback actually ran script code, `scriptUpdateCount`, the number of `Update`
callbacks the engine dispatched to the packaged scripts, and
`scriptLifecycleFaultCount` for scripts whose callback raised, with
`scriptLoadFailureReason` when the payload itself cannot be loaded; the lane
rejects a payload that carries no script fact, a zero initialized count, an
initialized script that is not bound to a scene entity, a zero `Update` count,
a faulting lifecycle callback, or a load failure. The browser host now runs
the desktop-ordered managed frame sequence as well. It advances the managed
clock with `Time.Advance(delta)` before the native tick, so `Time.deltaTime`,
`Time.time`, and `Time.frameCount` move once per rendered frame. It installs
the `Input` provider (`WebInputProvider`, over the `unitas_runtime_input_*`
exports), so `Input.GetKey`, `GetKeyDown`, `GetKeyUp`, and the mouse and axis
reads answer from the browser's input state with per-frame transition edges.
It installs the `Physics` 3D and 2D and `CharacterController` providers
(`WebPhysicsProviders`) and the runtime-object provider, so a script's
`new GameObject` and `AddComponent<Rigidbody>` create a real native entity
and body. A scene-bound script whose entity holds a simulated body gets a
materialized `Rigidbody` seeded from that body's position, and the simulated
position re-seeds the script's transform every frame. Coroutines, `Invoke`,
and sync-context continuations pump every frame with the same per-script
exception containment the desktop host uses. The lane's `web-input-gameplay`
oracle covers that path end to end: the driver holds the movement key `d` for
sixty animation frames, then dispatches the trusted `Space` that dashes, and
the lane fails unless the `bodyMotionFrames` fact advanced across that hold
and the packaged scripts' own `Dash fired` marker appeared. The browser host
holds no managed scene mirror, so the counterpart of a contact carries the
fallback game object the desktop host materializes for an entity it has no
parsed name for. What is still limited in the browser is explicit:
collider-component materialization (a script that reads a `Collider` component
on a scene object still finds none), the audio, UI, scene-manager, and
application provider surfaces, `OnApplicationFocus` and `OnApplicationPause`
delivery, gamepad and touch JavaScript wiring (the native ABI exists; the
browser glue does not), and the keyboard focus and capture UX for real users.

## Acceptance scenarios of the specification, and their real state

| Scenario | State | Evidence |
|---|---|---|
| S2 collect every pickup | demonstrated | `Scenarios/collect_all.json` passes in the lane's scripting step and in the headless editor-host step (see the lane state below) |
| S4 retry without leftover state | demonstrated | `Scenarios/restart_recovery.scenario.json` presses `R` in the middle of a run and asserts that the ball is back at its spawn point afterwards, that the pickups can be collected again and that the run reaches `All 12 pickups collected` after the retry; six further checkpoints pin the reset state the specification's S4 asks for — `retry-score-reset`, `retry-pickups-restored` (all twelve pickups exist), `retry-multiplier-reset` (x1), `retry-gold-removed` (no gold pickup exists), `retry-timer-reset` (the timer reads 0) and `gold-spawned-again` — and the sample's retry now resets the run timer and logs the **actual** reset state (`Retry complete score 0 pickups 12 multiplier x1 timer 0.000`) instead of a hardcoded line, so those pins fail when a reset regresses; the scenario passes 16 of 16 checkpoints with `--repeat 2` in the lane's scripting step, and passes all 16 in the headless editor host, which runs the scenario once. The specification's "no object from the previous attempt remains" rests on the sample destroying its own pickups and resetting the marble; the engine destroys a replaced scene's objects on a single-mode load and creates the reloaded scene's objects before the load returns, so a lookup after a reload resolves the new attempt's objects and never the replaced attempt's — `Scenarios/ghost_replay.scenario.json` pins that over the registry (`next_attempt_scene_reloaded`) |
| S12 combo multiplier, S13 gold pickup window, S15 dash and cooldown | demonstrated | `Scenarios/combo_multiplier.json`, `Scenarios/gold_window.json`, `Scenarios/gold_collect.json`, `Scenarios/dash_cooldown.json` — all four pass |
| S6 settings and persistence | demonstrated | the persistence-of-records pair is green on the current tree: `Scenarios/persist_write.json` passes `records_persisted` and `Scenarios/persist_read.json` passes `records_restored` against the re-derived pins (`Records saved medals arena1=gold bestTime 3.400 bestScore 50 arenas arena1,arena2 quality high`; re-derived 2026-12-04, one shared `UNITAS_PERSISTENT_DATA_PATH` per write/read group). The pins were re-derived again on 2026-12-04 because the pin used to end in the committed `PlayerPrefs.CurrentCommittedByteSize`, the size of the whole committed store: that size moves with every other key the sample's settings write into the shared store, so the pin now stops at the records content it actually proves (medals arena1=gold, bestTime 3.400, bestScore 50, arenas arena1,arena2, quality high). The pins were re-derived on 2026-11-28 because the drift is **intended behaviour, not a regression**: commit `0841c90` ("feat: add input rebinding and lower frame overhead", 2026-11-28 04:09) replaced the per-script phase callbacks with one batched crossing per phase, so the managed frame scheduler is pumped **once** per tick instead of twice. At `6d818df` (2026-11-27 20:39, the last byte-exact pin run) the native runtime invoked the per-script `late_update` callback for every native script (`crates/unitas-runtime/src/runtime.rs` at `6d818df`, `invoke_script_delta_callback` looping over `all_script_handles()`), and the bridge pumped the scheduler from its only two sites: `bridge/Unitas.Bridge/BridgeHost.cs:1057` (`OnLateUpdate`, the phase-completion pump) and `bridge/Unitas.Bridge/BridgeHost.cs:404` (the tick's post-late-update block). `BridgeHost.OnCreateScript` (`bridge/Unitas.Bridge/BridgeHost.cs:948`) registers a managed script only when `ScriptGlueRegistry.TryCreate` succeeds, and 23 of the 30 script instances in `Assets/Scenes/MarbleRush.unity` are of four script types that have no managed counterpart anywhere in the repository, so the managed `_scripts` count (the scene's 7 managed-glue instances) stayed below the native handle count (the scene's 30): the phase-completion pump could fire while the native still had callbacks to make, those extra callbacks re-populated `_lateUpdatePhaseHandles`, and the tick's post-late-update block pumped a second time. Two `CoroutineScheduler.PumpFrame()` calls per tick meant two `Time.deltaTime` decrements per frame for `WaitForSeconds` (`bridge/UnityEngine/CoroutineScheduler.cs:498`). Since `0841c90` the native calls the phase once (`crates/unitas-runtime/src/runtime.rs:1759`) and `bridge/Unitas.Bridge/BridgeHost.Batch.cs:96` (`DispatchScriptBatch`) pumps exactly once, while `_lateUpdatePhaseHandles` stays empty so the tick's post-late-update block (`bridge/Unitas.Bridge/BridgeHost.cs:425-429`) does not pump again. One decrement per frame is the Unity-correct semantics, and the repo's own test pins it: `bridge/Unitas.Bridge.Tests/TimeDiagnosticsTests.cs:230` ("WaitForSeconds completes after ten scaled frames at timeScale one" — `WaitForSeconds(0.2)` at 0.02 s per tick) and `:234` ("twenty scaled frames at timeScale half"), the same two pins at `6d818df`; a double pump would have completed that wait at five frames. The sample's three `WaitForSeconds(1)` countdown steps (`Assets/Scripts/ScoreManager.cs:396-403`) now consume exactly 60 frames each: the run logs `Countdown 3` at frame 60, `Countdown 2` at 120, `Countdown 1` and `Run started` at 180, the twelve pickups fall at frames 10, 66, 114, 138, 162, 195, 219, 243, 292, 316, 340 and 384, and the win, the records and the ghost all land on frame 384 — so the run window is 384 - 180 = 204 frames = 3.400 s and the ghost's 170 fixed steps are 3.4 s / 0.02 s. The old pins decode the double pump exactly: `bestTime 4.900` is a 294-frame run window and `steps 245` is 4.9 s / 0.02 s, so that run started 90 frames (1.5 s) earlier — the same three waits in 30 frames each, twice the Unity-correct 60. The title scene's settings panel (`Assets/Scenes/Title.unity`, `Assets/Scripts/SettingsController.cs`) writes and applies the master, music and effects volume, fullscreen, resolution, vertical sync, quality, ghost, camera-shake and `reduced_motion` preferences — `Scenarios/settings_rows.json` flips the volume, fullscreen, resolution, vsync, quality, ghost, camera-shake and reduced-motion rows, asserts their immediate runtime application, and proves persistence across scene reloads (`--repeat 2`, re-run 2026-11-28: 10 of 10 checkpoints, exit 0), alongside `Scenarios/reduced_motion.json` (re-run 2026-11-28: 2 of 2 checkpoints, exit 0) |
| S7 input modes | partly demonstrated | `Scenarios/frame_independence.json` injects keyboard input (`W`, `A`) and sweeps 30/60/144/240 fps, and `Scenarios/gamepad_drive.scenario.json` injects the gamepad axes. `Scenarios/pointer_ui.scenario.json` drives the pointer (`inject_pointer` to the Play button at the 800x600 reference-resolution centre, then `inject_mouse_button`) and is in the `make verify-samples` scenario list: the native runtime detects the button hit and queues the clicked object id, the bridge binds the scene's uGUI buttons to their managed `UnityEngine.UI.Button` counterparts and pumps that queue every frame, so the click reaches `Button.onClick`, `HudController` logs `Title play clicked`, and the scenario's log checkpoint passes |
| S8 visual checkpoints | partly demonstrated — see below | `Scenarios/s8_*.scenario.json`, `References/*.bmp` — all seven pass (`s8_title_checkpoint`, `s8_arena_countdown`, `s8_arena2_countdown`, `s8_arena3_countdown`, `s8_arena_x5_checkpoint`, `s8_results_gold_checkpoint`, `s8_quality_sweep`), their `render_capture` checkpoints included (`expected_non_background_pixels: 1000`, `tolerance: 0.005`), covering Arena 1, Arena 2 (`Assets/Scenes/Arena2.unity`), and Arena 3 (`Assets/Scenes/Arena3.unity`) at countdown plus quality levels Low/Medium/High. The two extra arenas' gameplay is also covered by `Scenarios/arenas_2_3.json` (11 of 11 checkpoints, in the lane). The URP 14.x Forward variant now exists as `samples/roll-a-ball-urp/` (URP asset + Universal Renderer data, URP Lit materials, quality levels pointing at the URP asset) and passes the s1 open-and-inspect scenario headless; the URP variant runs its own capture sweep against its own approved references in `samples/roll-a-ball-urp/References/`, and that sweep (`urp_s8_quality_sweep`) passes in the lane |
| S10 package | partly demonstrated | the lane packages macOS, Windows, and Linux players with a build report (`build_identifier`, `target`, `included_scenes`, `assets`, `total_size_bytes`, `major_contributors`, `compatibility_findings`, `licensing`) for each target under `target/samples-lane/packaged/{macos,windows,linux}/`, launches the macOS player on this host, and replays input in it (`packaged-player-proof` passes); every packaged layout carries the runtime library beside its bundle manifest (`libunitas_runtime.dylib` in the macOS `Contents/Resources` directory and in the Windows and Linux `data` directories), which the lane asserts per target; Windows and Linux artifacts are cross-packaged with `package.not_launched` recorded on this macOS host |
| S9 edit and restore | partly demonstrated — see below | `Scenarios/play_mode_edit_restore.json` proves that a play session's runtime edit is restored when the session ends; `Scenarios/scene_edit_restore.json` passes in the headless editor host (re-run 2026-11-30, exit 0, status passed) — create, save, destroy via `$create.fileId`, byte-identical restore, property edit, undo, and the runtime position check all succeed; the person-facing editor half is not demonstrated |
| S11 collision edge | demonstrated | `Scenarios/collision_edge.json` proves the collision edge, and `Scenarios/trigger_without_rigidbody.json` and `Scenarios/collision_payload.json` prove the trigger rule and the collision payload it rides on (see the S11 section below) |
| S5 focus loss and recovery | partly demonstrated | the windowed player clears every held key, mouse button and axis on `WindowEvent::Focused(false)` and freezes the simulation (`time_scale` 0), and restores the time scale and clean input on focus return (`FocusPause` in `crates/unitas-runtime/src/input.rs`, wired in `crates/unitas-runtime/src/window.rs`); `Assets/Scenes/MarbleRush.unity` carries the `PausePanel` overlay (`PauseTitle`, `PauseStatus`, `ResumeButton`) driven by `Assets/Scripts/HudController.cs`. `Scenarios/pause_resume.json` proves the pause half: pausing shows the overlay, freezes simulation (`Time.timeScale == 0`), silences gameplay audio while menu sounds continue, and ignores non-Resume input while paused. The resume half is **demonstrated** (re-run 2026-11-30, `scenario . Scenarios/pause_resume.json --repeat 2`, exit 0 in the lane): the injected Resume click now reaches the resume button instead of the quit handler, so `pause_resume_clicked`, `pause_overlay_hidden`, `game_resumed` and `play_continues_after_resume` all find their matching log message, and that the game resumes only after an explicit Resume click is demonstrated |
| S12 combo timing sweep | demonstrated | `Scenarios/combo_timing_sweep.json` drives the marble around the pickup ring with the same travel per leg and sweeps only the gap between consecutive pickups: 1.400 s (below the 1.5 s combo window) raises the multiplier to x4, the window then expires 1.5167 s later (`Combo expired`), the next gap of 1.600 s (above the window) resets the multiplier to x1 and awards a single point, and a further 1.400 s gap re-arms it to x2; 17 of 17 checkpoints pass with `--repeat 2` |
| S14 medals/records/ghost | demonstrated | green on the re-derived pins (re-run 2026-11-28, exit 0): `Scenarios/persist_state_write.json` exits 0 with 3 of 3 checkpoints — the run awards the gold medal, unlocks Arena 2 and writes the ghost file (`Records saved medals arena1=gold bestTime 3.400 bestScore 50 arenas arena1,arena2 quality high`, `Ghost written version 2 steps 170 bytes 1396 first -3.150 0.500 -4.500 last 2.250 0.500 3.300`); `Scenarios/persist_state_read.json` exits 0 with 2 of 2 restoring both (`Records loaded medals arena1=gold bestTime 3.400 bestScore 50 arenas arena1,arena2 quality high`, `Ghost restored version 2 steps 170 bytes 1396 first -3.150 0.500 -4.500 last 2.250 0.500 3.300`); `Scenarios/ghost_replay.scenario.json --repeat 2` exits 0 with 10 of 10 checkpoints and `repeatable: true`, and every replay-determinism pin passes (`Ghost replay max deviation 0.000 m over 170 steps`, `Ghost replay within 0.01 m`, `Ghost attempt replay max deviation 0.000 m over 170 steps`, `Ghost attempt replay within 0.01 m`, the frames pin 796 = 796, `next_attempt_origin`, `next_attempt_scene_reloaded`). The pins were re-derived on 2026-11-28 after the drift was diagnosed as intended behaviour introduced by `0841c90` ("feat: add input rebinding and lower frame overhead", 2026-11-28 04:09): the script-phase batching replaced the per-script phase callbacks, so the managed frame scheduler is pumped once per tick instead of twice, `WaitForSeconds` consumes one `Time.deltaTime` per frame — the Unity-correct 60 frames per `WaitForSeconds(1)` that the repo pins in `bridge/Unitas.Bridge.Tests/TimeDiagnosticsTests.cs:230-235` — the countdown ends at frame 180 instead of frame 90, the run window is 204 frames (`bestTime 3.400`), and the ghost records the route from the marble's opening position (`first -3.150 0.500 -4.500`) instead of the mid-route corner the double pump cut off (`first -3.150 0.500 3.300`, `steps 245 bytes 1996`, `bestTime 4.900`). The full mechanism and its file-and-line evidence are in the S6 row. All three scenarios run in the `make verify-samples` lane, so the lane is green here on the current tree. The ghost is not pinned by a render capture: the 2026-11-27 U5 measurement found `GhostBall` is a bare `GameObject` with no MeshFilter/MeshRenderer and no translucent ghost material exists in the sample assets (see `References/README.md`) |
| S16 reduced motion | demonstrated | `Assets/Scripts/ReducedMotion.cs` owns the `reduced_motion` and `camera_shake` PlayerPrefs preferences and `PlayerController` stops both the speed trail (`Reduced motion active trail off`) and dash camera shake (`Camera shake suppressed dash reduced_motion`) when reduced motion is active, or when the camera-shake setting itself is switched off (`Camera shake suppressed dash camera_shake_off`), with identical run outcome (`Scenarios/camera_shake.json` and `Scenarios/reduced_motion.json`, both with `--repeat 2`). `camera_shake.json` owns its precondition: an idempotent Title-scene ReducedMotionOff prelude establishes `reduced_motion=0` (`Settings reduced_motion 0`) before the first dash, so the scenario still passes when a prior `reduced_motion.json` run left `reduced_motion=1` in a shared `UNITAS_PERSISTENT_DATA_PATH` |

## Engine behavior the game depends on — scenario coverage

The specification's "Engine Behavior This Game Depends On" section lists the
engine capabilities this game needs. Every bullet in its "Project and
content" and "Simulation" sections is exercised in the tree and backed by the
sample's own content and scenarios (with remaining runtime gaps noted in the
table below).

| Engine behavior | State | Evidence |
|---|---|---|
| The project opens without a converted copy, and reopening an unchanged project produces the same identities | demonstrated | `Scenarios/s1_open_and_inspect.scenario.json` loads `Assets/Scenes/MarbleRush.unity` twice and pins `Pickup_1` at the same serialized spot after both opens, and `crates/unitas-asset/tests/serialization_roundtrip_tests.rs` round-trips the same files byte-exactly |
| The prefab variant applies its overrides to every instance of it | demonstrated | `Assets/Prefabs/PickupGold.prefab` is a prefab variant whose overrides (`m_Name`, `scoreValue`, the material and the local position) reach the instance, and `Scenarios/s1_open_and_inspect.scenario.json` pins that applied override in `the_open_resolves_the_prefab_variant_through_its_guid`; the sample carries one gold instance |
| Nested prefab instances keep their overrides | demonstrated | `crates/unitas-asset/tests/prefab_load_overrides_tests.rs` resolves a nested instance's override at load in the native asset assembly, and the sample carries `Assets/Prefabs/NestedPickupCluster.prefab` (nesting `Assets/Prefabs/Pickup.prefab` with overrides `m_Name: NestedPickupMember` and `m_LocalPosition.y: 0.75`) instantiated in `Assets/Scenes/Arena3.unity` with scene-level overrides (`NestedPickupCluster` at `(-4.5, 0, 4.5)` and nested child `m_Name: NestedPickupStar`); `Scenarios/nested_prefab.json` passes 3 of 3 checkpoints (`--repeat 2`), pinning `nested_cluster_instance_exists` at `(-4.5, 0, 4.5)` and `nested_child_override_applied` on `NestedPickupStar` at `(-4.5, 0.75, 4.5)` |
| The marble's `AddForce` motion, dash impulses, rolling, friction and bounce follow the project's physics settings and physic materials, and bumper restitution is greater than 1 and produces a larger outgoing speed | demonstrated | `PlayerController` dashes with `Rigidbody.AddForce(..., ForceMode.Impulse)` and drives the rolling motion through the body's velocity, `Assets/Materials/Bumper.physicMaterial` carries `m_Bounciness: 1.5` and `Assets/Materials/Frictionless.physicMaterial` zero friction, `Scenarios/bumper_restitution.json` pins `restitution gained`, `Scenarios/collision_edge.json` pins the same at the arena bumper, and `Scenarios/dash_cooldown.json` pins the dash and its cooldown |
| Kinematic platforms and sweepers move the marble through contact, and a rotating platform carries the marble around with it | demonstrated | the probe scene proves both halves (`Scenarios/collision_payload.json` pins the kinematic `Pusher`'s non-zero contact impulse on `PushedMarble`, and `Scenarios/bumper_restitution.json` pins `PlatformMarble platform carried` on the kinematic `RotatingPlatform`), and the arenas (`Assets/Scenes/Arena2.unity`, `Assets/Scenes/Arena3.unity`) author their moving blocks and sweepers as kinematic bodies (`m_IsKinematic: 1`) driven via `Rigidbody.MovePosition` in `ArenaController.FixedUpdate`, with `PlayerController` reporting `PlayerBall moved by kinematic sweeper <name>` on contact (`Scenarios/arena_sweeper.json` passes 3 of 3 checkpoints with `--repeat 2`, pinning `marble_positioned_in_sweeper_lane`, `kinematic_sweeper_contact_logged` for `MovingBlock_1`, and `marble_displaced_by_kinematic_sweeper`) |
| Continuous collision detection keeps the marble inside the arenas at 30, 60, 144 and 240 frames per second, with a fixed time step of 0.02 s or 0.01 s, and at boost speed | demonstrated | the probe scene's `CorridorMarble` runs at `m_CollisionDetection: 1` (continuous, `crates/unitas-asset/src/scene_physics.rs:216`) and 30 m/s (`Scenarios/ccd_containment.json` pins `containment held` at 0.02 s and 0.01 s fixed steps), `Scenarios/frame_independence.json` sweeps 30, 60, 144 and 240 fps, and all three arenas (`MarbleRush.unity`, `Arena2.unity`, `Arena3.unity`) now set `m_CollisionDetection: 1` on `PlayerBall`. `Assets/Scenes/MarbleRush.unity` carries the `BoostPad` trigger (`Assets/Materials/BoostPad.mat`), `PlayerController.OnTriggerEnter` accelerates the marble to `16.0 m/s`, and `Scenarios/boost_pad.json` passes 5 of 5 checkpoints (`--repeat 2`), pinning `Boost pad triggered speed 16.0 m/s` and `PlayerBall boost containment held` at both the coarse (0.02 s) and fine (0.01 s) fixed steps |
| Physics with fixed time steps is deterministic for the same inputs, and replaying a recorded input sequence reproduces the run's pickup order and time | demonstrated | `Scenarios/frame_independence.json` pins the same pickup order at all four frame rates (re-run 2026-11-28: `sweep: pass`, exit 0, 13 of 13 checkpoints, `repeatable: true`, `final_time 7.033333` at 30, 60 and 240 fps and `7.034722` at 144 fps), and `Scenarios/ghost_replay.scenario.json --repeat 2` replays the recorded route on the ghost object within 1 cm at every fixed step and finishes Arena 1 in 796 frames (re-run 2026-11-28: exit 0, 10 of 10 checkpoints, `repeatable: true`, `Ghost replay max deviation 0.000 m over 170 steps`, `Ghost attempt replay max deviation 0.000 m over 170 steps`); the recorded run itself changed with commit `0841c90`'s Unity-correct `WaitForSeconds` scheduling (one frame-delta decrement per frame instead of the pre-batching double pump), which is re-derived with its file-and-line evidence in the S6 and S14 rows, not a determinism regression; `crates/unitas-physics/tests/replay_equivalence_tests.rs` pins bit-identical body states for identical replay inputs |

## S8 visual checkpoints — what is demonstrated and what is not

**Demonstrated.** The playtest framework can compare a rendered capture
against an approved reference image at a declared tolerance: the
`render_capture` checkpoint takes a `reference` (a reference BMP) and a
`tolerance` (the maximum allowed fraction of differing pixels), and the
comparison reports the differing-pixel count and the allowed tolerance. A
missing reference file, an unreadable reference, a reference whose size does
not match the capture, or a difference above the tolerance fails the
checkpoint; it is never reported as an unevaluable checkpoint. Four marble-rush
scenarios (`Scenarios/s8_title_checkpoint.scenario.json`,
`s8_arena_countdown.scenario.json`, `s8_arena_x5_checkpoint.scenario.json`,
`s8_results_gold_checkpoint.scenario.json`) drive the sample to the countdown,
the x5 combo and the gold pickup, capture the arena at each of those moments,
and run in the `make verify-samples` lane. Their log checkpoints pass, and
their `render_capture` checkpoints now compare against approved reference
images under `References/` (see the gap below for what the references can and
cannot show).

**Not demonstrated — the exact gap.**

- The specification asks for a capture of **every** visual checkpoint on
  **both** pipelines at **every** quality level. The sample has one pipeline
  (Built-in), so a pipeline sweep is still impossible; the **quality** sweep is
  possible now: `Scenarios/s8_quality_sweep.scenario.json` drives the three
  levels its `QualitySettings.asset` declares (Low, Medium, High) through the
  new `set_quality` scenario step and captures the arena at each of them
  (`References/s8_quality_low.bmp`, `s8_quality_medium.bmp`,
  `s8_quality_high.bmp`), and the lane runs it beside the other four. The three
  captures differ from each other: the Low level draws the arena with the
  shadow map off, the Medium level with the hard shadow map, and the High level
  with the soft shadow map. The headless capture path applies the requested
  level since 2026-11-27 (`Runtime::render_frame` takes the shadow settings
  from the runtime's quality level, which the `set_quality` step now changes);
  before that, the three approved files were byte identical to each other and
  to `s8_title_checkpoint.bmp`, which is why `References/README.md` records a
  separate re-approval for them.
- The specification's checkpoints are a title screen with an attract ghost,
  every arena at its countdown, Arena 1 at x5 with its speed trail, and a
  results panel with the gold medal. The sample now ships the dedicated title
  scene `Assets/Scenes/Title.unity` with `AttractGhost` (`MeshFilter`,
  `MeshRenderer`, `TrailRenderer`, and `Assets/Scripts/GhostReplay.cs` with
  `attractMode: 1`, verified by `Scenarios/attract_ghost.json` passing 4 of 4
  checkpoints with `--repeat 2`), the speed trail on `PlayerBall` gated by
  `PlayerController` above `10 m/s` (verified by `Scenarios/speed_trail.json`
  passing 5 of 5 checkpoints with `--repeat 2`), and the `ResultsPanel` in
  `Assets/Scenes/MarbleRush.unity`. Since 2026-11-30
  `Scenarios/s8_title_checkpoint.scenario.json` loads
  `Assets/Scenes/Title.unity` — not `Assets/Scenes/MarbleRush.unity` — and
  ticks it with `attract_ghost.json`'s pattern (2 + 24 + 80 frames), so its
  approved reference image `References/s8_title_checkpoint.bmp` records the
  title scene itself instead of Arena 1 with the title panel overlay
  (`29805/65536` (`45.48 %`) differing pixels against the prior approval, and
  `0/65536` across three consecutive runs, which the lane entry now proves
  itself with `--repeat 2`). The title scene's `Main Camera` frames the title
  and settings panel rather than the ghost's route, so the attract ghost stays
  pinned by `Scenarios/attract_ghost.json` and the speed trail by
  `Scenarios/speed_trail.json` rather than by S8 `render_capture`
  checkpoints.
- The sample now **carries on-screen text in the scene and shows it in the
  captures**. `Assets/Scenes/MarbleRush.unity` carries a legacy uGUI `Canvas`
  (`HudCanvas`) with a `CanvasScaler` at an 800x600 reference resolution,
  three HUD labels (`ScoreLabel`, `ComboLabel`, `TimerLabel`), a title panel
  (`TitlePanel`, `TitleText`, `PlayButton`, `QuitButton`) and a results panel
  (`ResultsPanel`, `ResultsTitle`, `ResultsTime`, `ResultsScore`,
  `RetryButton`, `ArenaSelectButton`), and `Assets/Scripts/HudController.cs`
  drives them. The engine side parses that hierarchy
  (`UiBinding`), resolves the canvas rects and the label text, and the runtime
  exposes `unitas_runtime_ui_text_set`, `unitas_runtime_ui_text_style` and
  `unitas_runtime_ui_pointer_over` for the managed side. The runtime
  composites the canvas draw items onto the rendered frame
  (`Runtime::composite_canvas_onto_frame` in
  `crates/unitas-runtime/src/runtime.rs`), so the `render_capture` checkpoints
  show the HUD labels and the panels over the arena. The four approved
  references were re-approved on 2026-11-26 with the HUD in the picture; see
  `References/README.md` for what that re-approval changed. The machine
  dependence the earlier references gave up is closed: the canvas text is
  rasterized from the **engine-bundled** Noto Sans face
  (`crates/unitas-render/assets/NotoSans-Regular.ttf`, OFL-1.1, byte-identical
  to the sample's licensed copy), which `FontLibrary::load_bundled_font`
  loads before the system fonts; the system fonts stay the fallback for the
  glyphs the bundled face lacks, so the HUD letterforms are the same on every
  machine.
- The managed side of the interface is bound now: the bridge installs the
  `UnityEngine.UI.IUiProvider`, binds the scene's uGUI `Text` and `Button`
  components to their managed `UnityEngine.UI.Text` and
  `UnityEngine.UI.Button` counterparts, and pumps the native click queue every
  frame, so a managed `Text.text` write reaches the canvas and a native click
  reaches `Button.onClick`. The HUD therefore shows the text `HudController`
  writes, and the pointer scenario's click assertion passes.
- The windowed player **now shows the canvas**: the windowed and capture
  paths feed one ordered canvas sequence into the same `wgpu` render graph,
  which composites the canvas on the GPU across offscreen, surface,
  postprocessed, and identity-capture routes, so draw order also determines
  UI IDs, bounds, and capture-object records
  (`GpuFramePresenter::render_window_frame` and `present_window_frame` in
  `crates/unitas-runtime/src/presenter.rs`, with the ordered GPU canvas
  conversion in `crates/unitas-runtime/src/canvas_gpu.rs` and the renderer's
  canvas passes in `crates/unitas-render/src/gpu.rs`).
  There is still no second canvas renderer: the capture and the window share
  one composition.
- The sample now carries three arenas — Courtyard (`Assets/Scenes/MarbleRush.unity`),
  Clockwork (`Assets/Scenes/Arena2.unity`) and Sky Garden
  (`Assets/Scenes/Arena3.unity`) — and the two extra arenas' content is now
  covered: `Scenarios/arenas_2_3.json` passes 11 of 11 checkpoints with
  `--repeat 2` in the lane. Both arena scenes load, the arena controller's own
  log is captured (`[marble-rush] arena Arena2 pickups 12` and `[marble-rush]
  arena Arena3 pickups 12`), the twelve pickups sit on the arena's own layout
  instead of the positions the scene authors gave them (the clockwork ring at
  `(0, 0.75, 3.75)`, the sky garden path at `(0, 0.75, 2)`), the marble starts
  and stays inside the arena and collects pickups, and the sky garden spawns
  its gold pickup.
- The two extra arenas now have their own countdown **visual** checkpoints:
  `Scenarios/s8_arena2_countdown.scenario.json` and
  `Scenarios/s8_arena3_countdown.scenario.json` capture `Assets/Scenes/Arena2.unity`
  and `Assets/Scenes/Arena3.unity` at countdown and compare against
  `References/s8_arena2_countdown.bmp` and `References/s8_arena3_countdown.bmp`
  at `expected_non_background_pixels: 1000` and `tolerance: 0.005`.
- **The nine approved references were re-approved again on 2026-12-03, against
  the current renderer.** The per-camera post-processing composite draws with
  a shared fullscreen triangle that used to cover only the lower-right half of
  the frame, so the references approved earlier the same day (`fdcbee6`)
  carried a flat upper-left half; `f35ed2f` fixed that triangle and the
  composite now copies the whole camera frame. Fresh captures from every
  scenario's own run differ from the prior files by `13800/65536` to
  `33252/65536` differing pixels, 95-100 % of them inside the triangle the
  old triangle never wrote, and the approved files are those fresh captures:
  the lane compares every `render_capture` checkpoint at `0/65536` differing
  pixels with `tolerance: 0.005` unchanged. The measurement, the capture
  command and the capture conditions are in `References/README.md`.
- **The four captures render the arena and are reproducible, and approved
  reference images now exist for them.** Each 256 x 256 capture shows
  the arena floor, its four walls, the four bumper boxes, the gold pickups and
  the player ball: 33 408 non-background pixels of 65 536 against the declared
  `expected_non_background_pixels: 1000`, so all four `render_capture`
  checkpoints pass. The capture used to be **not deterministic** — consecutive
  runs of the same scenario drew different images, because the arena floor and
  the bumper boxes swapped their materials between runs (measured over four
  runs of `s8_title_checkpoint`: 3.1 %-31.9 % differing pixels). The cause was
  the native renderer ordering its draw list by `HashMap` iteration order,
  which is seeded per process, so two runs could disagree on which of two
  coincident surfaces won the depth test.
  `crates/unitas-runtime/src/runtime.rs` now sorts the renderer handles
  before it builds the instance list; three consecutive runs of every scenario
  produce byte-identical BMPs, and the four approved references under
  `References/` are compared at `tolerance: 0.005` (0 differing pixels on the
  machine that produced them; the tolerance only absorbs rasterizer
  floating-point differences between processors and stays far below the 3.1 %
  the old draw order produced). What the four Arena 1 references still do not
  show is `Assets/Scenes/Title.unity`'s `AttractGhost` (which is verified by
  `Scenarios/attract_ghost.json` in `Title.unity` while
  `s8_title_checkpoint.scenario.json` captures `MarbleRush.unity` at startup)
  or a dedicated gold-medal icon on the results panel.

- **The captures now show the arena's authored materials, through the real
  scene path.** The material contract carries the whole material: the asset
  crate parses `_BumpMap`, `_EmissionMap`, `_Metallic`, `_Glossiness` and
  `_EmissionColor` beside `_Color` and `_MainTex`
  (`crates/unitas-asset/src/material.rs`), the scene assembly resolves the
  texture guids to paths (`crates/unitas-asset/src/scene.rs`), the runtime
  decodes them into the renderer's material maps and keeps the meshes' UVs and
  tangents (`crates/unitas-runtime/src/runtime.rs`), and the presenter draws
  the scene through the render crate's material path with cached mesh buffers
  and cached material bind groups (`crates/unitas-render/src/gpu.rs`,
  `crates/unitas-runtime/src/presenter.rs`) — the windowed and the headless
  capture paths share it. The sample's own content exercises it: `Pickup.mat`
  carries its albedo and normal map and now an emission map with an emission
  colour, and `Marble.mat` and `Floor.mat` carry a normal-mapped marble and a
  tiled floor over four procedurally generated, original PNGs in
  `Assets/Textures/`. The captures are the evidence that the materials reach
  the pixels.

The specification text is not weakened by this note. The gap above is what
remains before S8 can be claimed complete.

## S9 edit and restore — what is demonstrated and what is not

**Demonstrated.** The editor owns the scene content as a document, and the
document is edited through the editor's own commands, not by writing files
behind the editor's back. `Scenarios/scene_edit_restore.json` proves it in
the headless editor host (re-run 2026-11-30, exit 0, status passed) against
the real `Assets/Scenes/MarbleRush.unity`: it records the scene file's digest
and opens the scene (`scene.open`). It then creates a GameObject
(`scene.create_object`), saves the scene (`scene.save`) and asserts that the
file on disk really changed; it destroys that GameObject again
(`scene.destroy_object` with `$create.fileId` from the create step), saves,
and asserts that the file is **byte identical** to the digest recorded before
the edit, so the create-and-destroy round trip is exact. Next it moves a
pickup with `scene.set_property` on the pickup's `Transform`, saves, and
asserts that the file changed again. It then undoes the edit (`editor.undo`),
saves again, and asserts that the file is **byte identical** to the digest
recorded before the edit. The scenario finishes by loading the restored scene
in the runtime and checking the pickup's position, so the restored file is
proved to be the playable scene it was, not just a matching byte sequence.

The edit is reachable by an agent through the same registry every other
command uses: the scene commands (`scene.open`, `scene.hierarchy`,
`scene.set_property`, `scene.create_object`, `scene.destroy_object`,
`scene.save`, `editor.undo`, `editor.redo`) are MCP tools with scopes, and a
scene edit is recorded as a change set that a person can review.

**Demonstrated (play-mode edit state).**
`Scenarios/play_mode_edit_restore.json` runs in the headless editor and drives
a real play session: it moves the pickup at edit time (`scene.set_property`),
saves the scene and records the digest of the saved file; it then enters play
(`play.enter`), changes the same property in the running session
(`play.set_runtime_property`) and leaves play again (`play.exit`). The editor
reports that it captured the edit state when play was entered and restored it
when play was left, and the scenario saves and asserts that the file on disk
is still **byte identical** to the digest taken before the play session, so
the runtime edit never reached the scene file. It then undoes the edit-time
change (`editor.undo`), saves, and asserts that the file is **byte identical**
to the digest recorded before any edit, and finishes by loading the restored
scene in the runtime and checking the pickup's position.

**Not demonstrated.**

- The **person-facing half** of the editor now has its milestone-1 workspace
  shell (`unitas-editor --shell <projectPath>`), which opens a windowed unitas
  project on the engine's canvas/UI stack, shows the live scene hierarchy
  (`scene.hierarchy`) and selected object inspector (`scene.inspect_object`),
  and enters/exits play mode (`play.enter`/`play.exit`), while scene-view
  viewport gizmos, direct property editing widgets, and undo/redo UI controls
  remain for later visual-editor milestones.
- Multi-object selection, prefab variants and component templates are
  implemented in the command surface but are not covered by this scenario.

The specification text is not weakened by this note. The gap above is what
remains before S9 can be claimed complete.

## S11 collision edge — what is demonstrated and what is not

**Demonstrated.** The specification asks for a marble dashed from a boost pad
into a wall corner and then into a bumper, with no tunneling, with bounces that
follow each physic material, and with the bumper's outgoing speed above its
incoming speed
(`docs/product-specification/sample-games/01-marble-rush.md:387-391`). Three
scenarios over the sample's physics-probe scene now cover that, and all three
run in the `make verify-samples` lane with `--repeat 2`, so the lane also proves
that two runs of the same scenario give the same result:

- `Scenarios/collision_edge.json` loads `Assets/Scenes/PhysicsLab.unity` twice
  and ticks it twice over the same 2.4 seconds of simulated time, 120 frames at
  0.02 s and 240 frames at 0.01 s. It asserts that the `EdgeMarble` starts at
  its authored position, that it ends at the same corner position
  `[-20, 0.5, -15.25]` after the coarse step and after the fine step within
  0.25, that the bumper contact is reported (`EdgeMarble bumper outgoing`),
  that the outgoing speed is above the incoming speed (`restitution gained`),
  and that the contact carried a non-zero impulse
  (`EdgeMarble contact ArenaBumper non-zero impulse`).
- `Scenarios/trigger_without_rigidbody.json` asserts the literal absence of a
  trigger message for the `TriggerPairA`/`TriggerPairB` pair, two overlapping
  trigger spheres that carry no Rigidbody, and that the kinematic `Pusher`
  reports a collision against the dynamic `PushedMarble`.
- `Scenarios/collision_payload.json` asserts that the probe's contact line is
  printed and that it carries the contact count (`contacts 1`).

**Not demonstrated.**

- The scenarios run in `Assets/Scenes/PhysicsLab.unity`, the physics-probe
  scene, and not in the gameplay arena `Assets/Scenes/MarbleRush.unity`. The
  specification's dash from a boost pad is not exercised: the probe launches the
  marble, and no boost pad, dash or `PlayerController` is involved.
- "The bounces follow each physic material" is shown for one material pair per
  run. The `ArenaBumper` carries
  `Assets/Materials/ArenaBumper.physicMaterial` (`m_Bounciness: 1.4`, the
  restitution the specification asks for at
  `docs/product-specification/sample-games/01-marble-rush.md:78`, and
  `m_BounceCombine: 2`, Unity's Maximum rule). No scenario puts two materials
  with different combine rules against each other, so the per-material rule is
  proven for the maximum rule alone.
- The payload is proven through the probe's log line, which carries the contact
  count, the impulse, the relative speed, the contact point and the normal. The
  checkpoints match parts of that line (`non-zero impulse`, `contacts 1`), so
  they do not pin the relative velocity, the contact point or the normal to a
  value. No scenario runs `OnCollisionEnter` in the gameplay arena.
- The lane proves that two runs of each scenario agree. It does not prove that
  the arena's own bumper and wall geometry behaves the same way, because the
  arena content the specification names (`BoostPad.prefab`, `Bumper.prefab`,
  `Wall.prefab` and the three arena scenes) does not exist in this sample yet.

The specification text is not weakened by this note. The gap above is what
remains before S11 is claimed complete in the arena.

## Mesh and compound colliders — what is demonstrated and what is not

**Demonstrated.** The engine simulates a mesh collider as the mesh it names
and not as the box around it, and a GameObject contributes every collider it
carries, so one body can carry more than one shape. The sample's
physics-probe scene carries the two objects that only behave correctly with
those two behaviours, and `Scenarios/mesh_and_compound_colliders.json` drives
them in the `make verify-samples` lane with `--repeat 2`, so the lane also
proves that two runs of the same scenario give the same result:

- the mesh object: a GameObject whose `MeshCollider` names the concave frame
  mesh under `Assets/Models/` (a square frame with an opening). The scenario
  fires the marble at the frame's opening and asserts that it passes through
  with no contact reported. A bounding-box approximation blocks the marble at
  the box around the frame, so that assertion fails for it.
- the compound object: a GameObject that carries a `BoxCollider` and an offset
  `SphereCollider`. The scenario fires the marble at the offset collider and
  asserts that the contact is reported, so the body carries both shapes and
  not only the first collider of the GameObject.

**Not demonstrated.**

- The proof runs in `Assets/Scenes/PhysicsLab.unity`, the physics-probe scene,
  and not in the gameplay arena `Assets/Scenes/MarbleRush.unity`, which still
  carries no mesh collider and no compound collider.
- The sample's mesh collider sits on a static body. A non-convex mesh collider
  on a dynamic body is refused, as Unity's rule requires, and that refusal is
  proven by the engine's own tests, not by a sample scenario.
- The step is newer than the last full-lane run, so the lane's own run of the
  merged tree is what proves it. A red run of this step is a red lane, and
  this note is not a pass on its own.

The specification text is not weakened by this note. The gap above is what
remains before the sample's arena carries a mesh collider or a compound
collider of its own.

## Gameplay audio — what is demonstrated and what is not

- **The collect chime plays on a pickup, through the real path.**
  `Assets/Audio/PickupChime.wav` is an original clip generated for this
  sample, and `Assets/Scripts/ScoreManager.cs` plays it on the `CollectChime`
  `AudioSource` of `Assets/Scenes/MarbleRush.unity` in the frame the pickup is
  collected. `Scenarios/collect_chime.json` asserts both: the pickup log
  (`Pickup collected score 1`) and the chime log
  (`[marble-rush] collect chime played pickup_frame=8 chime_frame=8
  state=Playing silent=None`) — the same frame, with the source playing and
  not silenced. The step runs in the `make verify-samples` lane.
- The path is the product path: the managed `AudioSource` → the bridge →
  the `AudioWorld` mixer → the cpal device, pumped every frame by
  `mix_and_push_audio` in `crates/unitas-runtime/src/presenter.rs`.
- **Mixer-group volume and pause-silences-gameplay are covered by tests.**
  `crates/unitas-audio/src/lib.rs` proves that a source on the `Sfx` bus is
  scaled by its group volume, that a muted group silences its sources, and
  that `set_gameplay_paused(true)` silences the gameplay source while a menu
  source keeps playing.
- **The collect chime is audible on the device, through the real path.** The
  device lane captures the samples the windowed player's own device stream accepted to
  `target/device-lane/device_audio.wav` and asserts the chime energy in the
  window around the pickup frame the game's own log reports
  (`tools/verify_device.py`), so the capture proves the sample's own chime
  clip reaching the device stream in the windowed run, not a synthetic tone
  or a headless injection.
- **The windowed player's own audio is captured.** The device lane captures
  the samples the windowed player's own device stream accepted to
  `target/device-lane/device_audio.wav`; the capture is silent until the
  frame the game's own log reports the pickup and carries chime energy in the
  window around that logged frame (`tools/verify_device.py`), so a synthetic
  tone or headless injection can no longer satisfy it. The lane also proves
  the device output is not starved: the producer's buffered audio starts the
  device and the window session stops it, so the device synthesizes 0 silent
  frames (the lane's `audio-underflow` check is 0, against 7 616 before the
  producer owned the device's start).
- The scene's own `m_audioClip` reference **is** bound to the managed
  `AudioSource`: the runtime resolves the serialized clip guid to the
  imported `Assets/Audio/CollectChime.wav` and the managed source carries
  that native clip id, proven by `Scenarios/scene_audio_clip_binding.json`
  and `crates/unitas-runtime/tests/scene_audio_clip_binding.rs`. The managed
  `AudioSource` no longer identifies its native source by a positional
  entity-id guess: the runtime allocates a dedicated source entity
  (`CreateSource(0)`), so the source identity and the GameObject identity no
  longer collide.
- **Music (gapless loop).** `Assets/Audio/MusicLoop.wav` is an original
  two-second loop (synthesized pad + arpeggio, 44.1 kHz stereo). A
  `MusicLoop` GameObject with an AudioSource (`PlayOnAwake`, `Loop`, 2D)
  lives in the Title and Arena scenes and starts with the scene; because the
  object name begins with "Music", the settings music-volume row scales it
  (default full). Looping is sample-accurate: `crates/unitas-audio` ships a
  boundary test that mixes the shipped clip through an AudioSource on the
  Music group across the loop seam in arbitrary mixer-buffer sizes and
  asserts per-frame equality with the clip, plus a device-capture test on
  the stream the audio device accepts. The `music_loop` scenario binds the
  clip in both scenes and exercises the music-volume row. The clip's importer
  now declares the `Streaming` load type (`loadType: 2` in
  `Assets/Audio/MusicLoop.wav.meta`), so the bridge binds the source through
  the music ABI (`unitas_runtime_audio_load_music` +
  `unitas_runtime_audio_set_music`) instead of the resident clip path, and
  the native runtime streams it from the staged cooked-audio artifact on
  disk through the bounded-residency music stream (the music ring plus a
  small refill window, independent of the track's length). The loop seam
  stays proven by the `crates/unitas-audio` boundary tests, and the
  specification's asset-table row ("Streaming decodes from storage during
  playback") is satisfied by the sample's own music. The `music_loop`
  scenario pins that streamed routing in both scenes
  (`clip=MusicLoop binding=music load=streaming native_stream_id=`).
- **3D spatialization is demonstrated, through the real path.** The
  `PositionalChime` `AudioSource` of `Assets/Scenes/PhysicsLab.unity` is
  fully spatial (`m_SpatialBlend: 1`, min distance 1, max distance 60) and
  plays the imported `Assets/Audio/CollectChime.wav` on awake, so the lab
  scene now has an audible positional emitter.
  `Scenarios/spatial_audio_physics_lab.json` proves the source is
  materialised through the product path (the `[scene-audio] …
  binding=scene` log), and
  `crates/unitas-runtime/tests/scene_audio_clip_binding.rs` proves through
  the headless mix ABI (`unitas_runtime_audio_mix`) that the mix pans toward
  the ear on the source's side and attenuates with distance.

## Non-default lane

`make verify-samples` runs this sample's scenarios and is the lane that owns
this file. Its metadata (owner, trigger, lane, evidence, review condition) is
declared in `tools/verify_samples.py` and in the `Makefile`.

The lane also runs a **native scripted launch** for each sample: the lane
stages that sample's own bundle with `unitas-player --project <project>
--stage <bundle-dir>` and then launches that exact bundle with
`unitas-player <bundle-dir> --frames 120`. The native player boots the
project's own managed C# in
process through the CoreCLR host and reports `script_host=coreclr` and
`frames_stepped=120`. That path is green.

**Current lane state (honest).** The lane runs 91 run steps: the 64
scripted scenario runs and the 23 headless editor runs the three samples'
`Scenarios/sample-proof.json` manifests declare (marble-rush alone
contributes 49 scripted runs and 16 headless editor runs, including
`frame_independence`, `pointer_ui`,
`restart_recovery`, `combo_timing_sweep`, `pause_resume`, `settings_rows`,
`camera_shake`, the arena scenario `arenas_2_3`,
the two performance scenarios `agent_authoring_perf` (headless editor front
end only) and `agent_authoring_perf_scripted` (scripted front end only),
the seven `s8_*` visual checkpoints,
the audio scenarios `music_loop` and `spatial_audio_physics_lab`,
the platformer render checkpoint `rootway_render`,
the four persistence scenarios `persist_write`, `persist_read`,
`persist_state_write` and `persist_state_read`, the ghost-replay scenario
`ghost_replay` and the four physics scenarios `collision_edge`,
`trigger_without_rigidbody`, `collision_payload` and
`mesh_and_compound_colliders`), the one packaged replay, and the three
native scripted launches. That number counts the lane's run steps only; before them
the lane runs its three build steps — the runtime, the bridge and the player
build. The headless editor step now runs the same gameplay scenarios the
scripting step runs, so a scenario's outcome is the same whether a person or
an agent drives it; the lane's own run of the current tree is what proves
every step, and a red run of any step is a red lane and this note is not a
pass on its own.

- `editor-scenario-collect_all`, `editor-scenario-retry_clean`: these were
  red until the headless editor host learned to load the generated glue
  assembly when it registers project scripts (`LoadGeneratedGlue` in
  `editor/Unitas.Editor/Play/ScenarioTools.cs`). Before that fix the editor
  host produced no log message at all because the sample's private,
  Unity-canonical magic methods were never dispatched; with the glue loaded
  the log checkpoints pass and both steps are green.

The steps this note owns are recorded here rather than left implicit:

- `agent_authoring_perf`: the lane runs this scenario in the headless editor
  front end only (manifest entry `editor_agent_authoring_perf`), because its
  authoring half uses the editor's own `editor_tool` steps, which the
  scripted player host does not understand. The workload is a real bounded
  authoring workload, not gameplay traversal: the host opens
  `Assets/Scenes/MarbleRush.unity`, creates a `BonusPickup` object under the
  scene's `Pickups` root (the fixture the sample's reference change request
  asks for), edits that created object's name to `BonusPickup_1` through
  `$create.fileId`, saves the scene and proves the committed file changed.
  It then edits the `Pickup_1` fixture's transform, saves, proves the file
  changed again, undoes the edit, saves and proves the committed scene is
  byte for byte the file the scenario started from, so the lane leaves the
  sample unchanged. The play phase then loads that restored scene and ticks
  60 measured frames: the `transform_position` checkpoints assert the
  authored result (`Pickup_1` back at its authored spot `(3, 0.75, 3)` and
  the `Pickups` root still at the origin).
  The authoring round trip is measured in its own right, as editor-command
  wall time: every editor step of the authoring phase reports the
  milliseconds it took, and the `op_time_assert` checkpoint
  `authoring-command-budget` covers every measured editor command of that
  phase (it names no single command), so the run fails when the slowest
  authoring command exceeds `max_op_ms`. That ceiling is pinned from
  thirty-eight runs of this scenario through the lane's own runner on this
  host, not guessed: the slowest authoring command measured was `scene.open`
  at 295.13 ms, so `max_op_ms` is 590.27, twice that measurement. The
  editor host's own timings on this host are dominated by host load — the
  same command measured 11.85 ms to 295.13 ms across those runs — so this
  ceiling catches a regression in the authoring path rather than the
  machine, and the run report always names the command and the milliseconds
  it actually took.
  The play phase keeps its own frame ceiling, under the `perf_assert`
  checkpoint `post-authoring-play-frame-budget`, which measures the 60
  frames the play phase ticks after the authoring round trip and says
  nothing about the duration of the authoring commands themselves. The
  `perf_assert` checkpoint fails the run when a measured frame exceeds the
  ceiling. The ceiling is pinned from fifteen runs of this scenario on this
  host, not guessed: the slowest single frame measured 1870.17 ms (the cold
  first frame of a fresh editor host, which on a loaded machine costs far
  more than on an idle one), so `max_frame_ms` is 3740.34 — twice that
  measurement — and the sustained average over the last 20 measured frames
  must stay under 126.36 ms, twice the worst 20-frame average observed
  (63.18 ms). Twenty-seven runs of this scenario measured a
  slowest frame of 388.16 ms and a worst 20-frame average of 73.33 ms, so
  the pinned frame ceilings still hold and were left unchanged. The
  headless editor host's frame times on this host are dominated by host
  load (the slowest single frame ranged from 28.21 ms to 1870.17 ms over
  those runs), so the per-frame ceiling is the guard that keeps a loaded
  machine from reddening the lane, and the sustained average is the guard
  that catches a real per-frame slowdown. The `load_scene` step's own
  `frame_ms` (338 ms to 16.6 s over the same runs) is the step's wall time
  rather than a frame, so it is reported but not compared against the frame
  ceiling. The document's `absent_logs` list the
  error signatures the workload must not produce, and the lane enforces that
  list on every step that runs a scenario: the headless editor step captures
  the editor host's own report into
  `target/samples-lane/editor-scenario-<project>:<entry>.log` and fails the
  step when one of those lines is in it, so this document's list is judged in
  the editor front end as well, not only on the scripted path.
- `agent_authoring_perf_scripted`: the lane runs this scenario in the
  scripted front end (manifest entry `agent_authoring_perf_scripted`), which
  is the player host's own route, because the authoring half of
  `agent_authoring_perf` needs the editor's `editor_tool` steps and the
  scripted player host does not understand them. The workload is a real
  traversal of the sample's pickup fixtures in the shared `load_scene` /
  `tick` / `inject_key` vocabulary: the scenario loads
  `Assets/Scenes/MarbleRush.unity`, drives the marble north, west and south
  through the fixture field and collects five pickups, and those collections
  edit the sample's score and multiplier state, which the log checkpoints
  assert (`Pickup collected score 1`, `Pickup collected score 2` and
  `Pickup collected score 5`,
  `Combo multiplier x2` and `Combo multiplier x5`, `Score +2 total 3` and
  `Score +5 total 15`); the `workload-frame-count` checkpoint pins the
  distance at 190 frames. The `perf_assert` checkpoint fails the run when a
  measured frame exceeds its ceiling, and the document's `absent_logs` are
  enforced by the same lane check the headless editor step now runs. The
  ceiling is pinned from thirteen runs of this workload through the lane's own
  runner against the staged marble-rush bundle on this host, not guessed: the
  slowest single frame measured 1009.53 ms (a host stall on the first tick
  after the scene load; that run's scene load took 1447 ms against the usual
  225 ms), so `max_frame_ms` is 2019.06 - twice that measurement - and the
  sustained average over the last 20 measured frames must stay under 10.3 ms,
  twice the worst 20-frame average observed (5.15 ms); the other runs
  measured single frames of 25.55 ms to 46.20 ms and 20-frame averages of
  3.84 ms to 4.73 ms. As in the headless editor entry, the per-frame ceiling
  is the guard that keeps a loaded machine from reddening the lane and the
  sustained average is the guard that catches a real per-frame slowdown.
- `frame_independence`: every frame rate sweeps green
  (`sweep rate 30/60/144/240: pass`) and the sweep verdict passes
  (`sweep: pass`), so the gameplay message order is frame-rate independent.
  The earlier `sweep: log order differs between rate 30 and rate 60` verdict
  was fixed upstream in commit `ad3ae72` and this paragraph was stale until
  now.
- `restart_recovery`: the lane runs it with `--repeat 2`, so the retry has to
  be reproducible as well as correct. The scenario presses `R` in the middle
  of a run and asserts that the ball is back at its spawn point afterwards
  (`restarted-position`), that the pickups can be collected again
  (`pickup-1-again` through `pickup-4`), and that the run reaches `All 12
  pickups collected` after the retry (`win-log`); it also pins the frame count
  at the retry (`restarted-frames`, 240) and at the end of the run
  (`total-frames`, 785), and the six reset checkpoints the specification's S4
  asks for (`retry-score-reset`, `retry-pickups-restored`,
  `retry-multiplier-reset`, `retry-gold-removed`, `retry-timer-reset`,
  `gold-spawned-again`). The scenario passes 16 of 16 checkpoints with
  `--repeat 2` in the lane's scripting step, and passes all 16 in the headless
  editor step, which runs the scenario once.
- `combo_timing_sweep`: the lane runs it with `--repeat 2` and the headless
  editor step runs the same file. The sweep varies only the gap between
  pickups, so the multiplier's behaviour at the combo window boundary is the
  thing under test.
- `ghost_replay`: the lane runs it with `--repeat 2` against a persistence
  root of its own, because the shared root already holds the completed run
  the four persistence scenarios leave behind and the scenario would restore
  that leftover ghost (`outcome AlreadyCurrent`) instead of proving its own
  write-and-restore cycle. It pins the ghost file, the route comparison, the
  replay within 0.01 m, and - over the engine's object registry - that the
  reloaded scene's marble is the new attempt's marble
  (`next_attempt_scene_reloaded`). All ten checkpoints pass against the
  live run (re-run 2026-11-28 after the lawful re-pin, exit 0, `repeatable:
  true`): the write logs `Ghost written version 2 steps 170 bytes 1396 first
  -3.150 0.500 -4.500 last 2.250 0.500 3.300` — now the pinned line, re-derived
  after commit `0841c90`'s script-phase batching made `WaitForSeconds` consume
  one frame delta per frame (Unity-correct) instead of the pre-batching
  dispatcher's two, so the sample's countdown ends at 3.0 s of `Time.time`, the
  run spans 204 frames and the route starts at the marble's opening position —
  the file round trip logs `Ghost replay max deviation 0.000 m over 170 steps`
  and `Ghost replay within 0.01 m`, and the next attempt's replay logs `Ghost
  attempt replay max deviation 0.000 m over 170 steps` and `Ghost attempt
  replay within 0.01 m`. The lane's
  `--repeat 2` comparison of the two runs needed the sample to hold the scene
  composition steady: the second repeat restores the ghost file the first
  repeat wrote, so it used to run with one more scene object, and the marble's
  settled height then differed by 7 um (`next_attempt_origin` read `0.499948` m
  in the first repeat and `0.499955` m in the second). The sample now creates
  the ghost replay object in every attempt, recorded route or not, so the
  attempt's scene composition does not depend on whether a previous attempt
  wrote a route; both repeats then observe the same marble position and the
  lane's comparison passes.
- The kinematic push is reported on the staying contact: the engine's contact
  between the kinematic `Pusher` and the dynamic `PushedMarble` starts one
  frame before the solver applies the push impulse, so the sample's probe
  reports the sustained push from `OnCollisionStay` as well as from
  `OnCollisionEnter`.
- `s8_title_checkpoint`, `s8_arena_countdown`, `s8_arena_x5_checkpoint`,
  `s8_results_gold_checkpoint`: the captures are wired into the lane and run,
  and each `render_capture` checkpoint passes its
  `expected_non_background_pixels: 1000` check with 33 408 observed
  non-background pixels of 65 536. Each of them now also compares against the
  approved reference image under `References/` at `tolerance: 0.005`, and the
  lane fails the step when a capture drifts past that tolerance; the
  reference-approval record is `References/README.md` and the determinism
  fix that made the approval honest is recorded above.

## Peripheral gaps found during discovery — tracked, now closed

Two gaps outside the sample's own scenarios were recorded here, so that this
file's green lane was not read as a claim that they were closed. Both are now
closed; each note below states exactly what is proven.

- **CLOSED: no standalone runtime-log read tool for agents.** The editor's
  MCP registry now registers `logs.read`
  (`editor/Unitas.Editor/Play/LogsTools.cs:14`), wired into the default
  registry by `BuiltinDefaults.RegisterAll`
  (`editor/Unitas.Editor/Registry/BuiltinDefaults.cs:347`): an agent can read
  the runtime log lines the bridge's `UnityEngine.LogRecorder` records for the
  active play session, with optional `severity`, `afterFrame` and `limit`
  arguments. What is proven: the worker's `logs` command parses
  (`crates/unitas-build/src/control.rs:686`) and dispatches, with the
  no-script-host case answering an empty entry list
  (`logs_without_a_script_host_returns_an_empty_entry_list`,
  `crates/unitas-build/src/control.rs:717`); the tool itself answers
  `no-active-play-session` instead of erroring when no play session runs.
- **CLOSED: the capture-to-disk path is proven for the editor MCP tool.** The
  `capture` tool (`editor/Unitas.Editor/Play/CaptureTool.cs:14`) gained an
  optional `outputPath` argument: when present, the frame the tool already
  returns in memory is additionally encoded as a 24-bit BMP in the same layout
  as the runtime's BMP writer (`crates/unitas-render/src/image.rs:130`) and
  written to that path, with the written path noted in the payload; when
  absent, the payload is unchanged. What is proven: the live-worker suite
  `PlayLiveCaptureTests`
  (`editor/Unitas.Editor.Tests/Play/PlayAndCaptureTests.cs:372`) runs both
  modes against a real play worker — the capture without `outputPath` carries
  no `outputPath` field, the capture with `outputPath` returns the identical
  in-memory image payload, and the written file parses back through the
  bridge's `BmpImage.Load` with the requested dimensions and non-black pixels.
  What remains unclaimed: the GPU device lane —
  the player's `--capture-reference` flag
  (`crates/unitas-build/src/bin/unitas-player.rs:766`) captures a frame from
  the supplied bundle (`capture_bundle_frame`,
  `crates/unitas-build/src/bin/unitas-player.rs:745`) behind the `device`
  feature — is still not exercised by the default gate or the benchmark lane
  (`make verify-benchmark`), and the benchmark plan and acceptance scenario
  still take no capture to disk.

Both gaps are closed as recorded above, and no other claim in this file
changes because of them.
