using System;
using Unity.Netcode;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public class NetworkSpawnScript : NetworkBehaviour
    {
        public int SpawnCount { get; private set; }

        public int DespawnCount { get; private set; }

        public override void OnNetworkSpawn()
        {
            SpawnCount++;
        }

        public override void OnNetworkDespawn()
        {
            DespawnCount++;
        }
    }

    public static class NetworkTests
    {
        public static void Run()
        {
            TheServerSpawnsAndTheScriptSeesTheSpawn();
            TheNetworkVariableReportsThePreviousAndTheNewValue();
        }

        private static void TheServerSpawnsAndTheScriptSeesTheSpawn()
        {
            using (BridgeHost host = new BridgeHost())
            {
                NetworkManager manager = new NetworkManager();
                manager.Provider = host.NetworkProvider;
                manager.Port = 7791;
                Check.That("The server starts", manager.StartServer());
                Check.That("The manager reports the server role", manager.IsServer);
                Check.That("The manager is not a client", !manager.IsClient);

                NetworkObject? spawned = manager.SpawnObject(11UL, 0UL);
                Check.That("The server spawns a network object", spawned != null);
                if (spawned == null)
                {
                    return;
                }

                Check.That("The spawned object carries a network id", spawned.NetworkObjectId != 0UL);
                NetworkSpawnScript script = new NetworkSpawnScript();
                script.NetworkObject = spawned;
                Check.Equal("The script sees the spawn", 1, script.SpawnCount);
                Check.That("The spawned object is spawned", spawned.IsSpawned);
                manager.Shutdown();
            }
        }

        private static void TheNetworkVariableReportsThePreviousAndTheNewValue()
        {
            using (BridgeHost host = new BridgeHost())
            {
                NetworkManager manager = new NetworkManager();
                manager.Provider = host.NetworkProvider;
                manager.Port = 7792;
                Check.That("The server starts", manager.StartServer());

                NetworkObject? spawned = manager.SpawnObject(12UL, 0UL);
                Check.That("The server spawns a network object", spawned != null);
                if (spawned == null)
                {
                    return;
                }

                NetworkVariable<int> variable = new NetworkVariable<int>(0);
                variable.VariableId = 1U;
                variable.Owner = spawned;
                spawned.Attach(variable);

                int previous = -1;
                int current = -1;
                variable.OnValueChanged = (oldValue, newValue) =>
                {
                    previous = oldValue;
                    current = newValue;
                };

                variable.Value = 42;
                Check.Equal("The variable reports the previous value", 0, previous);
                Check.Equal("The variable reports the new value", 42, current);
                Check.That("The server may write the variable", manager.GetVariable(spawned.NetworkObjectId, 1U, out byte[] stored));
                Check.That("The stored value carries the new value", stored.Length == 4 && stored[0] == 42);
                manager.Shutdown();
            }
        }
    }
}
