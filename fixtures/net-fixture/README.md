# net-fixture

The fixture project the `make verify-net` lane runs. It carries the networked
session the lane proves:

- `Assets/Scripts/NetSessionFixture.cs` is the `NetworkBehaviour` fixture. It
  drives the session through the C# network surface only: `NetworkManager`
  (`StartHost`, `StartServer`, `StartClient`, `Shutdown`), `NetworkObject`,
  `NetworkVariable<T>` and the script-lifecycle net callbacks
  (`OnNetworkSpawn`, `OnNetworkDespawn`, `OnGainedOwnership`,
  `OnLostOwnership`, `OnValueChanged`).
- `Assets/Scenes/NetHost.unity` and `Assets/Scenes/NetClient.unity` are the two
  participants. The host scene starts the session and spawns the networked
  object; the client scene joins the same loopback session.
- `Scenarios/net-session.json` is the session the lane runs: the prefab id, the
  variable ids and values, the timings, and the Poor simulator profile with the
  delay, duplication and loss phases.

The lane starts one engine instance per participant, each loading the engine
runtime library and joining the same loopback session through the frozen net
ABI (`unitas_runtime_net_*`) that the C# network surface binds. Both
participants observe the same network object id and the same variable value,
and the lane records every simulator alteration as tagged data in
`target/net-lane/report.json`.
