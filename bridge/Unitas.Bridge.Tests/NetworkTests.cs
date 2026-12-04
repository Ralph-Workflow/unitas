using System;
using System.Collections.Generic;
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
        private const int TransformPort = 7794;
        private const int OutcomePort = 7795;
        private const int RpcPort = 7796;
        private const int RefusedPort = 7797;

        public static void Run()
        {
            TheServerSpawnsAndTheScriptSeesTheSpawn();
            TheNetworkVariableReportsThePreviousAndTheNewValue();
            TheClientSeesTheSpawnTheVariableAndTheRefusedRpc();
            TheServerReplicatesTheTransformPositionToTheClient();
            TheConnectionOutcomeReachesTheScript();
            TheClientThatLeftIsNoLongerConnected();
            TheRefusedClientIsNotInTheRoster();
            TheNetworkVariableCarriesItsPermissions();
            TheClientRpcReachesOnlyTheTargetClient();
            TheRefusedTransformWriteIsRefused();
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
                NetSession session = new NetSession((serverHost, server), (clientHost, client));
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
                Check.That("The native server refuses the non-owner rpc", session.WaitFor(() => session.Rejection(1) != null));
                string nativeRefusal = session.Rejection(1)?.Message ?? string.Empty;
                Check.That("The native refusal names the rpc", nativeRefusal.Contains("Undeclared", StringComparison.Ordinal));
                Check.That(
                    "The native refusal names the caller",
                    nativeRefusal.Contains("participant " + client.LocalClientId.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal));
                server.Shutdown();
                client.Shutdown();
            }
        }

        private static void TheServerReplicatesTheTransformPositionToTheClient()
        {
            using (BridgeHost serverHost = new BridgeHost())
            using (BridgeHost clientHost = new BridgeHost())
            {
                NetworkManager server = new NetworkManager();
                server.Provider = serverHost.NetworkProvider;
                server.Port = TransformPort;
                NetworkManager client = new NetworkManager();
                client.Provider = clientHost.NetworkProvider;
                client.Port = TransformPort;
                Check.That("The server starts", server.StartServer());
                Check.That("The client starts", client.StartClient());
                NetSession session = new NetSession((serverHost, server), (clientHost, client));
                Check.That("The client joins the session", session.WaitFor(() => client.LocalClientId != 0UL));
                NetworkObject? spawned = server.SpawnObject(41UL, 0UL);
                Check.That("The server spawns the network object", spawned != null);
                if (spawned == null)
                {
                    server.Shutdown();
                    client.Shutdown();
                    return;
                }

                NetworkTransform serverTransform = new NetworkTransform();
                serverTransform.NetworkObject = spawned;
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

                NetworkTransform clientTransform = new NetworkTransform();
                clientTransform.Interpolate = false;
                clientTransform.NetworkObject = clientObject;
                Vector3 authoritative = new Vector3(3f, -2f, 7f);
                serverTransform.SetAuthoritativePosition(authoritative);
                Check.That(
                    "The client receives the replicated position",
                    session.WaitFor(() => clientTransform.AuthoritativePosition.x == authoritative.x));
                Check.Equal("The client observes the authoritative position", 3f, clientTransform.AuthoritativePosition.x);
                Check.Equal("The client observes the authoritative height", -2f, clientTransform.AuthoritativePosition.y);
                Check.Equal("The client observes the authoritative depth", 7f, clientTransform.AuthoritativePosition.z);
                clientTransform.Update();
                Check.Equal("The client observes the interpolated position", 3f, clientTransform.Position.x);
                server.Shutdown();
                client.Shutdown();
            }
        }

        private static void TheConnectionOutcomeReachesTheScript()
        {
            using (BridgeHost serverHost = new BridgeHost())
            using (BridgeHost clientHost = new BridgeHost())
            {
                NetworkManager server = new NetworkManager();
                server.Provider = serverHost.NetworkProvider;
                server.Port = OutcomePort;
                NetworkManager client = new NetworkManager();
                client.Provider = clientHost.NetworkProvider;
                client.Port = OutcomePort;
                List<NetworkConnectionOutcomeRecord> outcomes = new List<NetworkConnectionOutcomeRecord>();
                client.ConnectionOutcome += record => outcomes.Add(record);
                Check.That("The server starts", server.StartServer());
                Check.That("The client starts", client.StartClient());
                NetSession session = new NetSession((serverHost, server), (clientHost, client));
                Check.That("The client joins the session", session.WaitFor(() => client.LocalClientId != 0UL));
                Check.That("The script sees the connection outcome", session.WaitFor(() => outcomes.Count > 0));
                Check.Equal("The outcome names the connected client", (int)client.LocalClientId, (int)outcomes[0].ClientId);
                Check.Equal("The outcome is the connected one", (int)NetworkConnectionOutcome.Connected, (int)outcomes[0].Outcome);
                Check.That("The outcome carries the reason of the runtime", outcomes[0].Reason.Length > 0);
                Check.Equal("The manager keeps the outcome in its history", outcomes.Count, client.ConnectionOutcomes.Count);
                Check.Equal("The history names the connected client", (int)client.LocalClientId, (int)client.ConnectionOutcomes[0].ClientId);
                server.Shutdown();
                client.Shutdown();
            }
        }

        private static void TheClientThatLeftIsNoLongerConnected()
        {
            using (BridgeHost serverHost = new BridgeHost())
            using (BridgeHost clientHost = new BridgeHost())
            {
                NetworkManager server = new NetworkManager();
                server.Provider = serverHost.NetworkProvider;
                server.Port = OutcomePort + 10;
                NetworkManager client = new NetworkManager();
                client.Provider = clientHost.NetworkProvider;
                client.Port = OutcomePort + 10;
                List<NetworkConnectionOutcomeRecord> outcomes = new List<NetworkConnectionOutcomeRecord>();
                client.ConnectionOutcome += record => outcomes.Add(record);
                Check.That("The server starts", server.StartServer());
                Check.That("The client starts", client.StartClient());
                NetSession session = new NetSession((serverHost, server), (clientHost, client));
                Check.That("The client joins the session", session.WaitFor(() => client.LocalClientId != 0UL));
                INetworkProvider clientProvider = clientHost.NetworkProvider;
                ulong clientId = client.LocalClientId;
                Check.That(
                    "The joined client is in the roster",
                    Contains(clientProvider.ConnectedClients, clientId));
                client.Shutdown();
                Check.That(
                    "The client that left is no longer in the roster",
                    !Contains(clientProvider.ConnectedClients, clientId));
                Check.That("The script sees the departure", outcomes.Count > 0);
                Check.Equal("The departure is the left outcome", (int)NetworkConnectionOutcome.Left, (int)outcomes[outcomes.Count - 1].Outcome);
                server.Shutdown();
            }
        }

        private static void TheRefusedClientIsNotInTheRoster()
        {
            using (BridgeHost serverHost = new BridgeHost())
            using (BridgeHost joinedHost = new BridgeHost())
            using (BridgeHost refusedHost = new BridgeHost())
            {
                NetworkManager server = new NetworkManager();
                server.Provider = serverHost.NetworkProvider;
                server.Port = RefusedPort;
                server.MaxClients = 1;
                NetworkManager joined = new NetworkManager();
                joined.Provider = joinedHost.NetworkProvider;
                joined.Port = RefusedPort;
                NetworkManager refused = new NetworkManager();
                refused.Provider = refusedHost.NetworkProvider;
                refused.Port = RefusedPort;
                Check.That("The server starts", server.StartServer());
                Check.That("The first client starts", joined.StartClient());
                Check.That("The second client starts", refused.StartClient());
                NetSession session = new NetSession((serverHost, server), (joinedHost, joined), (refusedHost, refused));
                Check.That("The first client joins the session", session.WaitFor(() => joined.LocalClientId != 0UL));
                Check.That("The second client is refused", session.WaitFor(() => refused.ConnectionOutcomes.Count > 0));
                Check.Equal(
                    "The refusal names the full outcome",
                    (int)NetworkConnectionOutcome.Full,
                    (int)refused.ConnectionOutcomes[0].Outcome);
                Check.That("The refused client is not in the roster", refused.ConnectedClients.Count == 0);
                Check.That(
                    "The server holds the joined client",
                    Contains(server.ConnectedClients, joined.LocalClientId));
                Check.Equal("The server holds one client", 1, server.ConnectedClients.Count);
                server.Shutdown();
                joined.Shutdown();
                refused.Shutdown();
            }
        }

        private static void TheNetworkVariableCarriesItsPermissions()
        {
            NetworkVariable<int> variable = new NetworkVariable<int>(
                7,
                NetworkVariableReadPermission.Owner,
                NetworkVariableWritePermission.Owner);
            Check.Equal("The variable takes the value", 7, variable.Value);
            Check.Equal(
                "The variable takes the read permission",
                (int)NetworkVariableReadPermission.Owner,
                (int)variable.ReadPermission);
            Check.Equal(
                "The variable takes the write permission",
                (int)NetworkVariableWritePermission.Owner,
                (int)variable.WritePermission);
            NetworkVariable<int> plain = new NetworkVariable<int>(3);
            Check.Equal("The single argument constructor still works", 3, plain.Value);
        }

        private static void TheClientRpcReachesOnlyTheTargetClient()
        {
            using (BridgeHost serverHost = new BridgeHost())
            using (BridgeHost targetHost = new BridgeHost())
            using (BridgeHost otherHost = new BridgeHost())
            {
                NetworkManager server = new NetworkManager();
                server.Provider = serverHost.NetworkProvider;
                server.Port = RpcPort;
                NetworkManager target = new NetworkManager();
                target.Provider = targetHost.NetworkProvider;
                target.Port = RpcPort;
                NetworkManager other = new NetworkManager();
                other.Provider = otherHost.NetworkProvider;
                other.Port = RpcPort;
                Check.That("The server starts", server.StartServer());
                Check.That("The target client starts", target.StartClient());
                Check.That("The other client starts", other.StartClient());
                NetSession session = new NetSession((serverHost, server), (targetHost, target), (otherHost, other));
                Check.That("The target client joins the session", session.WaitFor(() => target.LocalClientId != 0UL));
                Check.That("The other client joins the session", session.WaitFor(() => other.LocalClientId != 0UL));
                NetworkObject? spawned = server.SpawnObject(51UL, 0UL);
                Check.That("The server spawns the network object", spawned != null);
                if (spawned == null)
                {
                    server.Shutdown();
                    target.Shutdown();
                    other.Shutdown();
                    return;
                }

                NetworkRpcScript serverScript = new NetworkRpcScript();
                serverScript.NetworkObject = spawned;
                NetworkObject? targetObject = null;
                NetworkObject? otherObject = null;
                Check.That(
                    "The clients see the spawn",
                    session.WaitFor(() =>
                    {
                        targetObject = target.FindObject(spawned.NetworkObjectId);
                        otherObject = other.FindObject(spawned.NetworkObjectId);
                        return targetObject != null && otherObject != null;
                    }));
                if (targetObject == null || otherObject == null)
                {
                    server.Shutdown();
                    target.Shutdown();
                    other.Shutdown();
                    return;
                }

                NetworkRpcScript targetScript = new NetworkRpcScript();
                targetScript.NetworkObject = targetObject;
                targetScript.RegisterRpc(3U, "ReceiveScore");
                NetworkRpcScript otherScript = new NetworkRpcScript();
                otherScript.NetworkObject = otherObject;
                otherScript.RegisterRpc(3U, "ReceiveScore");
                ClientRpcParams targetParams = new ClientRpcParams
                {
                    Send = new ClientRpcSendParams { TargetClientIds = new[] { target.LocalClientId } },
                };
                serverScript.SendClientRpc("ReceiveScore", 3U, NetworkRpcCodec.Encode(42), targetParams);
                Check.That("The targeted client runs the rpc", session.WaitFor(() => targetScript.ReceivedScore == 42));
                Check.Equal("The targeted client received the score", 42, targetScript.ReceivedScore);
                Check.Equal("The other client did not run the rpc", 0, otherScript.ReceivedScore);
                server.Shutdown();
                target.Shutdown();
                other.Shutdown();
            }
        }

        private static void TheRefusedTransformWriteIsRefused()
        {
            using (BridgeHost serverHost = new BridgeHost())
            using (BridgeHost clientHost = new BridgeHost())
            {
                NetworkManager server = new NetworkManager();
                server.Provider = serverHost.NetworkProvider;
                server.Port = RefusedPort + 10;
                NetworkManager client = new NetworkManager();
                client.Provider = clientHost.NetworkProvider;
                client.Port = RefusedPort + 10;
                Check.That("The server starts", server.StartServer());
                Check.That("The client starts", client.StartClient());
                NetSession session = new NetSession((serverHost, server), (clientHost, client));
                Check.That("The client joins the session", session.WaitFor(() => client.LocalClientId != 0UL));
                NetworkObject? spawned = server.SpawnObject(61UL, 0UL);
                Check.That("The server spawns the network object", spawned != null);
                if (spawned == null)
                {
                    server.Shutdown();
                    client.Shutdown();
                    return;
                }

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

                NetworkTransform clientTransform = new NetworkTransform();
                clientTransform.NetworkObject = clientObject;
                Check.That("The client does not hold the authority", !clientTransform.HasAuthority);
                int reportedBefore = CountRefusalWarnings();
                clientTransform.SetAuthoritativePosition(new Vector3(9f, 9f, 9f));
                Check.Equal("The refused write leaves the authoritative position", 0f, clientTransform.AuthoritativePosition.x);
                int reported = CountRefusalWarnings() - reportedBefore;
                Check.Equal(
                    "The refusal is reported in a development build",
                    clientHost.NetworkProvider.IsDevelopmentBuild ? 1 : 0,
                    reported);
                server.Shutdown();
                client.Shutdown();
            }
        }

        private static int CountRefusalWarnings()
        {
            IReadOnlyList<LogEntry> warnings = LogRecorder.OfSeverity(LogSeverity.Warning);
            int count = 0;
            for (int index = 0; index < warnings.Count; index++)
            {
                if (warnings[index].Message.Contains("refused the position write", StringComparison.Ordinal))
                {
                    count++;
                }
            }

            return count;
        }

        private static bool Contains(IReadOnlyList<ulong> clients, ulong clientId)
        {
            for (int index = 0; index < clients.Count; index++)
            {
                if (clients[index] == clientId)
                {
                    return true;
                }
            }

            return false;
        }

        private sealed class NetSession
        {
            private readonly List<BridgeHost> _hosts = new List<BridgeHost>();
            private readonly List<NetworkManager> _managers = new List<NetworkManager>();
            private readonly List<NetworkRpcRejectedException?> _rejections = new List<NetworkRpcRejectedException?>();

            public NetSession(params (BridgeHost Host, NetworkManager Manager)[] peers)
            {
                for (int index = 0; index < peers.Length; index++)
                {
                    _hosts.Add(peers[index].Host);
                    _managers.Add(peers[index].Manager);
                    _rejections.Add(null);
                }
            }

            public NetworkRpcRejectedException? Rejection(int peer) => _rejections[peer];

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
                // The runtime frame advances the network; the manager only reads the events.
                for (int index = 0; index < _hosts.Count; index++)
                {
                    _hosts[index].Tick(0.01);
                }

                for (int index = 0; index < _managers.Count; index++)
                {
                    try
                    {
                        _managers[index].PollEvents();
                    }
                    catch (NetworkRpcRejectedException ex)
                    {
                        // The server refuses the offending call and reports it to itself too.
                        _rejections[index] = ex;
                    }
                }
            }
        }
    }
}
