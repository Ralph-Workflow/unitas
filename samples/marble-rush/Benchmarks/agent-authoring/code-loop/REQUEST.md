# Reference Change Request: Agent Code Loop Probe

Add a new MonoBehaviour to the marble-rush sample that an authoring agent writes,
breaks, diagnoses, fixes, attaches, tests and runs, without a manual refresh:

1. Creates `Assets/Scripts/CodeLoopProbe.cs` with a `MonoBehaviour` in the
   `Unitas.Samples.MarbleRush` namespace that exposes a serialized `probeValue`
   (default `7`), a `Doubled()` member and logs
   `[marble-rush] code loop probe ready value 7` when the component starts.
2. Reports the first compile of that script as a `CS0103` diagnostic that names
   the identifier, the file `Assets/Scripts/CodeLoopProbe.cs`, the line and the
   column, and keeps the last valid assembly running until the source is fixed.
3. Compiles the fixed source again and reports the new assembly as running.
4. Attaches the script to the `Pickup` GameObject of the existing prefab
   `Assets/Prefabs/Pickup.prefab` and finds the usage of `CodeLoopProbe` in that
   prefab.
5. Adds the project test `Assets/Tests/CodeLoopProbeTests.cs` in the
   `Assets/Tests/CodeLoopProbe.Tests.asmdef` assembly definition and runs the
   EditMode test suite green.
6. Runs the acceptance scenario in play mode and proves the new component logs
   its ready line, then enters play mode on the freshly compiled code and
   reports the script-compilation identity of the running session.
