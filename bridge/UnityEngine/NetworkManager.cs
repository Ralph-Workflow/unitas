using System;
using System.Collections.Generic;
using UnityEngine;

namespace Unity.Netcode
{
    public enum NetworkSessionRole
    {
        None = 0,
        Host = 1,
        Server = 2,
        Client = 3,
    }

    public enum NetworkEventKind
    {
        None = 0,
        ConnectionOutcome = 1,
        ObjectSpawned = 2,
        ObjectDespawned = 3,
        OwnershipChanged = 4,
        VariableChanged = 5,
        RpcReceived = 6,
        RpcRejected = 7,
        SimulatorAlteration = 8,
    }

    public enum NetworkConnectionOutcome
    {
        Connected = 0,
        Refused = 1,
        Unreachable = 2,
        Full = 3,
        AuthFailed = 4,
        VersionMismatch = 5,
        Timeout = 6,
        HostDeparture = 7,
        Left = 8,
    }

    public enum NetworkVariableReadPermission
    {
        Everyone = 0,
        Owner = 1,
    }

    public enum NetworkVariableWritePermission
    {
        Server = 0,
        Owner = 1,
    }

    public struct NetworkEventRecord
    {
        public NetworkEventRecord(NetworkEventKind kind, ulong a, ulong b, byte[] payload)
        {
            Kind = kind;
            A = a;
            B = b;
            Payload = payload;
        }

        public NetworkEventKind Kind { get; }

        public ulong A { get; }

        public ulong B { get; }

        public byte[] Payload { get; }
    }

    public struct NetworkConnectionOutcomeRecord
    {
        public NetworkConnectionOutcomeRecord(ulong clientId, NetworkConnectionOutcome outcome, string reason)
        {
            ClientId = clientId;
            Outcome = outcome;
            Reason = reason;
        }

        public ulong ClientId { get; }

        public NetworkConnectionOutcome Outcome { get; }

        public string Reason { get; }
    }

    public interface INetworkProvider
    {
        bool StartHost(int port, int maxClients);

        bool StartServer(int port, int maxClients);

        bool StartClient(int port);

        void Shutdown();

        NetworkSessionRole Role { get; }

        ulong LocalClientId { get; }

        ulong[] ConnectedClients { get; }

        bool Spawn(ulong prefabId, ulong ownerClientId, out ulong networkId);

        bool Despawn(ulong networkId);

        bool ChangeOwnership(ulong networkId, ulong ownerClientId);

        bool SetVariable(ulong networkId, uint varId, byte[] value);

        bool GetVariable(ulong networkId, uint varId, out byte[] value);

        bool SendRpc(ulong networkId, uint rpcId, long targetClientId, byte[] payload);

        bool PollEvent(out NetworkEventRecord record);

        bool IsDevelopmentBuild { get; }

        void SetSimProfile(ulong delayMs, ulong jitterMs, float lossRate, float duplicationRate);
    }

    public class NetworkManager : MonoBehaviour
    {
        private readonly Dictionary<ulong, NetworkObject> _objects = new Dictionary<ulong, NetworkObject>();
        private readonly List<NetworkEventRecord> _events = new List<NetworkEventRecord>();

        private readonly List<NetworkConnectionOutcomeRecord> _connectionOutcomes = new List<NetworkConnectionOutcomeRecord>();

        private readonly List<string> _simulatorAlterations = new List<string>();

        public static NetworkManager? Singleton { get; set; }

        public static INetworkProvider? DefaultProvider { get; set; }

        public INetworkProvider? Provider { get; set; }

        /// <summary>The received rpcs no script on this peer declared a method for.</summary>
        public int UnhandledRpcCount { get; private set; }

        /// <summary>Raised when the runtime reports the outcome of a connection.</summary>
        public event Action<NetworkConnectionOutcomeRecord>? ConnectionOutcome;

        /// <summary>Raised when the network simulator alters the traffic of the session.</summary>
        public event Action<string>? SimulatorAlteration;

        /// <summary>The connection outcomes the runtime reported, oldest first.</summary>
        public IReadOnlyList<NetworkConnectionOutcomeRecord> ConnectionOutcomes => _connectionOutcomes;

        /// <summary>The tags of the simulator alterations the runtime reported, oldest first.</summary>
        public IReadOnlyList<string> SimulatorAlterations => _simulatorAlterations;

        public ushort Port { get; set; } = 7777;

        public int MaxClients { get; set; } = 16;

        public NetworkManager()
        {
            Singleton = this;
        }

        public INetworkProvider? ActiveProvider => Provider ?? DefaultProvider;

        public NetworkSessionRole Role => ActiveProvider?.Role ?? NetworkSessionRole.None;

        public bool IsServer => Role == NetworkSessionRole.Server || Role == NetworkSessionRole.Host;

        public bool IsClient => Role == NetworkSessionRole.Client || Role == NetworkSessionRole.Host;

        public bool IsHost => Role == NetworkSessionRole.Host;

        public ulong LocalClientId => ActiveProvider?.LocalClientId ?? 0UL;

        public IReadOnlyList<ulong> ConnectedClients
        {
            get
            {
                INetworkProvider? provider = ActiveProvider;
                if (provider == null)
                {
                    return Array.Empty<ulong>();
                }

                return provider.ConnectedClients;
            }
        }

        public IReadOnlyList<NetworkObject> Objects
        {
            get
            {
                List<NetworkObject> objects = new List<NetworkObject>(_objects.Count);
                foreach (KeyValuePair<ulong, NetworkObject> entry in _objects)
                {
                    objects.Add(entry.Value);
                }

                return objects;
            }
        }

        public bool StartHost()
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return false;
            }

            return provider.StartHost(Port, MaxClients);
        }

        public bool StartServer()
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return false;
            }

            return provider.StartServer(Port, MaxClients);
        }

        public bool StartClient()
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return false;
            }

            return provider.StartClient(Port);
        }

        public void Shutdown()
        {
            INetworkProvider? provider = ActiveProvider;
            provider?.Shutdown();
            _objects.Clear();

            // The runtime reports the outcome of every participant that left; the
            // scripts see the outcome before the session is gone.
            PollEvents();
        }

        public NetworkObject? SpawnObject(ulong prefabId, ulong ownerClientId)
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return null;
            }

            if (!provider.Spawn(prefabId, ownerClientId, out ulong networkId))
            {
                return null;
            }

            NetworkObject spawned = new NetworkObject();
            spawned.Manager = this;
            spawned.NetworkObjectId = networkId;
            spawned.OwnerClientId = ownerClientId;
            spawned.IsSpawned = true;
            _objects[networkId] = spawned;
            spawned.OnNetworkSpawn();
            return spawned;
        }

        public NetworkObject? FindObject(ulong networkId)
        {
            return _objects.TryGetValue(networkId, out NetworkObject? found) ? found : null;
        }

        public bool DespawnObject(ulong networkId)
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return false;
            }

            if (!provider.Despawn(networkId))
            {
                return false;
            }

            if (_objects.TryGetValue(networkId, out NetworkObject? found))
            {
                found.IsSpawned = false;
                found.OnNetworkDespawn();
                _objects.Remove(networkId);
            }

            return true;
        }

        public bool ChangeOwnership(ulong networkId, ulong ownerClientId)
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return false;
            }

            return provider.ChangeOwnership(networkId, ownerClientId);
        }

        public bool SetVariable(ulong networkId, uint varId, byte[] value)
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return false;
            }

            return provider.SetVariable(networkId, varId, value);
        }

        public bool GetVariable(ulong networkId, uint varId, out byte[] value)
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                value = Array.Empty<byte>();
                return false;
            }

            return provider.GetVariable(networkId, varId, out value);
        }

        public bool SendRpc(ulong networkId, uint rpcId, long targetClientId, byte[] payload)
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return false;
            }

            return provider.SendRpc(networkId, rpcId, targetClientId, payload);
        }

        public void SetSimProfile(ulong delayMs, ulong jitterMs, float lossRate, float duplicationRate)
        {
            ActiveProvider?.SetSimProfile(delayMs, jitterMs, lossRate, duplicationRate);
        }

        public override void Update()
        {
            base.Update();
            PollEvents();
        }

        public void PollEvents()
        {
            INetworkProvider? provider = ActiveProvider;
            if (provider == null)
            {
                return;
            }

            _events.Clear();
            while (provider.PollEvent(out NetworkEventRecord record))
            {
                _events.Add(record);
            }

            for (int index = 0; index < _events.Count; index++)
            {
                Dispatch(_events[index]);
            }
        }

        private void Dispatch(NetworkEventRecord record)
        {
            switch (record.Kind)
            {
                case NetworkEventKind.ObjectSpawned:
                    DispatchSpawned(record);
                    break;
                case NetworkEventKind.ObjectDespawned:
                    DispatchDespawned(record);
                    break;
                case NetworkEventKind.OwnershipChanged:
                    DispatchOwnershipChanged(record);
                    break;
                case NetworkEventKind.VariableChanged:
                    DispatchVariableChanged(record);
                    break;
                case NetworkEventKind.RpcReceived:
                    DispatchRpcReceived(record);
                    break;
                case NetworkEventKind.RpcRejected:
                    DispatchRpcRejected(record);
                    break;
                case NetworkEventKind.ConnectionOutcome:
                    DispatchConnectionOutcome(record);
                    break;
                case NetworkEventKind.SimulatorAlteration:
                    DispatchSimulatorAlteration(record);
                    break;
            }
        }

        /// <summary>
        /// Reads the outcome of a connection from the record the runtime delivered.
        /// The bridge host and this manager read the outcome the same way.
        /// </summary>
        public static bool TryReadConnectionOutcome(NetworkEventRecord record, out NetworkConnectionOutcomeRecord outcome)
        {
            outcome = default;
            if (record.Kind != NetworkEventKind.ConnectionOutcome || record.B > (ulong)NetworkConnectionOutcome.Left)
            {
                return false;
            }

            outcome = new NetworkConnectionOutcomeRecord(
                record.A,
                (NetworkConnectionOutcome)record.B,
                System.Text.Encoding.UTF8.GetString(record.Payload));
            return true;
        }

        private void DispatchConnectionOutcome(NetworkEventRecord record)
        {
            if (!TryReadConnectionOutcome(record, out NetworkConnectionOutcomeRecord outcome))
            {
                return;
            }

            _connectionOutcomes.Add(outcome);
            ConnectionOutcome?.Invoke(outcome);
        }

        private void DispatchSimulatorAlteration(NetworkEventRecord record)
        {
            string tag = System.Text.Encoding.UTF8.GetString(record.Payload);
            _simulatorAlterations.Add(tag);
            SimulatorAlteration?.Invoke(tag);
        }

        private void DispatchSpawned(NetworkEventRecord record)
        {
            if (_objects.ContainsKey(record.A))
            {
                return;
            }

            // A spawn the server replicated arrives as an event; the receiving participant
            // creates the same handle the server created and runs the spawn callback.
            NetworkObject spawned = new NetworkObject();
            spawned.Manager = this;
            spawned.NetworkObjectId = record.A;
            spawned.OwnerClientId = record.B;
            spawned.IsSpawned = true;
            _objects[record.A] = spawned;
            spawned.OnNetworkSpawn();
        }

        private void DispatchDespawned(NetworkEventRecord record)
        {
            if (!_objects.TryGetValue(record.A, out NetworkObject? found))
            {
                return;
            }

            found.IsSpawned = false;
            found.OnNetworkDespawn();
            _objects.Remove(record.A);
        }

        private void DispatchOwnershipChanged(NetworkEventRecord record)
        {
            if (!_objects.TryGetValue(record.A, out NetworkObject? found))
            {
                return;
            }

            ulong previous = found.OwnerClientId;
            found.OwnerClientId = record.B;
            if (previous == LocalClientId && record.B != LocalClientId)
            {
                found.OnLostOwnership();
            }
            else if (previous != LocalClientId && record.B == LocalClientId)
            {
                found.OnGainedOwnership();
            }
        }

        private void DispatchVariableChanged(NetworkEventRecord record)
        {
            if (!_objects.TryGetValue(record.A, out NetworkObject? found))
            {
                return;
            }

            found.ApplyVariableChanged((uint)record.B, record.Payload);
        }

        private void DispatchRpcReceived(NetworkEventRecord record)
        {
            if (!_objects.TryGetValue(record.A, out NetworkObject? found))
            {
                return;
            }

            uint rpcId = (uint)record.B;
            NetworkBehaviour? behaviour = found.FindRpcBehaviour(rpcId);
            if (behaviour != null && behaviour.InvokeRpc(rpcId, RpcBody(record.Payload)))
            {
                return;
            }

            // The receiving peer declares no method for the rpc; the frame continues.
            UnhandledRpcCount++;
            Debug.LogWarning(
                "No script answered the network rpc " + NetworkBehaviour.RpcName(rpcId)
                + " on network object " + record.A.ToString(System.Globalization.CultureInfo.InvariantCulture) + ".");
        }

        private void DispatchRpcRejected(NetworkEventRecord record)
        {
            ulong sender = 0UL;
            string reason = string.Empty;
            if (record.Payload.Length >= 8)
            {
                sender = ReadUInt64(record.Payload, 0);
                reason = System.Text.Encoding.UTF8.GetString(record.Payload, 8, record.Payload.Length - 8);
            }

            throw new NetworkRpcRejectedException(
                RpcRejectionMessage((uint)record.B, record.A, sender, reason));
        }

        internal static string RpcRejectionMessage(uint rpcId, ulong networkId, ulong participantId, string reason)
        {
            return "Network RPC " + NetworkBehaviour.RpcName(rpcId)
                + " on network object " + networkId.ToString(System.Globalization.CultureInfo.InvariantCulture)
                + " was rejected for participant " + participantId.ToString(System.Globalization.CultureInfo.InvariantCulture)
                + ": " + reason;
        }

        private static byte[] RpcBody(byte[] payload)
        {
            const int HeaderBytes = 16;
            if (payload.Length <= HeaderBytes)
            {
                return Array.Empty<byte>();
            }

            byte[] body = new byte[payload.Length - HeaderBytes];
            Array.Copy(payload, HeaderBytes, body, 0, body.Length);
            return body;
        }

        internal static ulong ReadUInt64(byte[] bytes, int offset)
        {
            ulong value = 0UL;
            for (int index = 7; index >= 0; index--)
            {
                value = (value << 8) | bytes[offset + index];
            }

            return value;
        }
    }

    public class NetworkRpcRejectedException : Exception
    {
        public NetworkRpcRejectedException(string message)
            : base(message)
        {
        }
    }
}
