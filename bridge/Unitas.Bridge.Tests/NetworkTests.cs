using System;
using System.Globalization;
using System.Threading;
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

    public class NetworkRpcScript : NetworkSpawnScript
    {
        [ServerRpc]
        public void SubmitScore(int score)
        {
            SubmittedScore = score;
        }

        [ClientRpc]
        public void ReceiveScore(int score)
        {
            ReceivedScore = score;
        }

        public int SubmittedScore { get; private set; }

        public int ReceivedScore { get; private set; }
    }

    public static class NetworkTests
    {
        private const int ClientPort = 7793;

        public static void Run()
        {
            TheServerSpawnsAndTheScriptSeesTheSpawn();
            TheNetworkVariableReportsThePreviousAndTheNewValue();
            TheClientSeesTheSpawnTheVariableAndTheRefusedRpc();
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

        private static void TheClientSeesTheSpawnTheVariableAndTheRefusedRpc()
        {
            using (BridgeHost serverHost = new BridgeHost())
            using (BridgeHost clientHost = new BridgeHost())
            {
                NetworkManager server = new NetworkManager();
                server.Provider = serverHost.NetworkProvider;
                server.Port = ClientPort;

                NetworkManager client = new NetworkManager();
                client.Provider = clientHost.NetworkProvider;
                client.Port = ClientPort;

                Check.That("The server starts", server.StartServer());
                Check.That("The client starts", client.StartClient());

                NetSession session = new NetSession(server, client);
                Check.That("The client joins the session", session.WaitFor(() => client.LocalClientId != 0UL));

                NetworkObject? spawned = server.SpawnObject(31UL, 0UL);
                Check.That("The server spawns the network object", spawned != null);
                if (spawned == null)
                {
                    server.Shutdown();
                    client.Shutdown();
                    return;
                }

                NetworkRpcScript serverScript = new NetworkRpcScript();
                serverScript.NetworkObject = spawned;
                Check.Equal("The server script sees the spawn", 1, serverScript.SpawnCount);

                NetworkObject? clientObject = null;
                Check.That(
                    "The client sees the spawn",
                    session.WaitFor(() =>
                    {
                        clientObject = client.FindObject(spawned.NetworkObjectId);
                        return clientObject != null;
                    }));

                if (clientObject == null)
                {
                    server.Shutdown();
                    client.Shutdown();
                    return;
                }

                NetworkRpcScript clientScript = new NetworkRpcScript();
                clientScript.NetworkObject = clientObject;
                Check.Equal("The client script sees the spawn", 1, clientScript.SpawnCount);
                clientScript.RegisterRpc(2U, "SubmitScore");
                clientScript.RegisterRpc(3U, "ReceiveScore");

                NetworkVariable<int> serverVariable = new NetworkVariable<int>(0);
                serverVariable.VariableId = 1U;
                spawned.Attach(serverVariable);

                NetworkVariable<int> clientVariable = new NetworkVariable<int>(0);
                clientObject.Attach(clientVariable);
                Check.Equal("The client variable takes the first free variable id", 1, (int)clientVariable.VariableId);

                int previous = -1;
                int current = -1;
                clientVariable.OnValueChanged = (oldValue, newValue) =>
                {
                    previous = oldValue;
                    current = newValue;
                };

                serverVariable.Value = 42;
                session.WaitFor(() => current == 42);
                Check.Equal("The client variable reports the previous value", 0, previous);
                Check.Equal("The client variable reports the new value", 42, current);

                bool refused = false;
                string refusal = string.Empty;
                try
                {
                    clientScript.SendServerRpc("SubmitScore", 2U, NetworkRpcCodec.Encode(7));
                }
                catch (NetworkRpcRejectedException ex)
                {
                    refused = true;
                    refusal = ex.Message;
                }

                Check.That("The non-owner client cannot send the server rpc", refused);
                Check.That("The refusal names the rpc", refusal.Contains("SubmitScore", StringComparison.Ordinal));
                Check.That(
                    "The refusal names the caller",
                    refusal.Contains("participant " + client.LocalClientId.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal));

                serverScript.SendClientRpc("ReceiveScore", 3U, NetworkRpcCodec.Encode(42), new ClientRpcParams());
                session.WaitFor(() => clientScript.ReceivedScore == 42);
                Check.Equal("The client script runs the received rpc method", 42, clientScript.ReceivedScore);

                serverScript.SendClientRpc("Undeclared", 8U, NetworkRpcCodec.Encode(1), new ClientRpcParams());
                Check.That(
                    "The client survives an rpc no script declared",
                    session.WaitFor(() => client.UnhandledRpcCount > 0));
                Check.Equal("The client records the unhandled rpc", 1, client.UnhandledRpcCount);

                clientScript.SendServerRpc("Undeclared", 9U, NetworkRpcCodec.Encode(7));
                Check.That("The native server refuses the non-owner rpc", session.WaitFor(() => session.ClientRejection != null));
                string nativeRefusal = session.ClientRejection?.Message ?? string.Empty;
                Check.That("The native refusal names the rpc", nativeRefusal.Contains("Undeclared", StringComparison.Ordinal));
                Check.That(
                    "The native refusal names the caller",
                    nativeRefusal.Contains("participant " + client.LocalClientId.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal));

                server.Shutdown();
                client.Shutdown();
            }
        }

        private sealed class NetSession
        {
            public NetSession(NetworkManager server, NetworkManager client)
            {
                Server = server;
                Client = client;
            }

            public NetworkManager Server { get; }

            public NetworkManager Client { get; }

            public NetworkRpcRejectedException? ClientRejection { get; private set; }

            public bool WaitFor(Func<bool> condition)
            {
                for (int round = 0; round < 2000; round++)
                {
                    Advance();
                    if (condition())
                    {
                        return true;
                    }

                    Thread.Sleep(1);
                }

                return condition();
            }

            private void Advance()
            {
                _now += 0.01;
                Server.Tick(_now);
                Client.Tick(_now);
                try
                {
                    Server.PollEvents();
                }
                catch (NetworkRpcRejectedException)
                {
                    // The server refuses the offending call and reports it to itself too.
                }

                try
                {
                    Client.PollEvents();
                }
                catch (NetworkRpcRejectedException ex)
                {
                    ClientRejection = ex;
                }
            }

            private double _now;
        }
    }
}
