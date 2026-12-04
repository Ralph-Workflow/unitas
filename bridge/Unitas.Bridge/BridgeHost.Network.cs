using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Unity.Netcode;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost : INetworkProvider
    {
        private const int NetworkRecordKindOffset = 0;
        private const int NetworkRecordLengthOffset = 4;
        private const int NetworkRecordFirstOffset = 8;
        private const int NetworkRecordSecondOffset = 16;
        private const int NetworkRecordPayloadOffset = 24;
        private const int NetworkRecordPayloadBytes = 65536;
        private const int NetworkBufferBytes = NetworkRecordPayloadOffset + NetworkRecordPayloadBytes;

        private readonly List<ulong> _networkClients = new List<ulong>();
        private NetworkSessionRole _networkRole = NetworkSessionRole.None;

        public INetworkProvider NetworkProvider => this;

        bool INetworkProvider.StartHost(int port, int maxClients)
        {
            int result = RuntimeInterop.unitas_runtime_net_start_host(_runtimeHandle, (uint)port, (uint)maxClients);
            _networkRole = result == 0 ? NetworkSessionRole.Host : NetworkSessionRole.None;
            _networkClients.Clear();
            return result == 0;
        }

        bool INetworkProvider.StartServer(int port, int maxClients)
        {
            int result = RuntimeInterop.unitas_runtime_net_start_server(_runtimeHandle, (uint)port, (uint)maxClients);
            _networkRole = result == 0 ? NetworkSessionRole.Server : NetworkSessionRole.None;
            _networkClients.Clear();
            return result == 0;
        }

        bool INetworkProvider.StartClient(int port)
        {
            int result = RuntimeInterop.unitas_runtime_net_start_client(_runtimeHandle, (uint)port);
            _networkRole = result == 0 ? NetworkSessionRole.Client : NetworkSessionRole.None;
            _networkClients.Clear();
            return result == 0;
        }

        void INetworkProvider.Shutdown()
        {
            RuntimeInterop.unitas_runtime_net_shutdown(_runtimeHandle);
            _networkRole = NetworkSessionRole.None;
        }

        NetworkSessionRole INetworkProvider.Role => _networkRole;

        ulong INetworkProvider.LocalClientId => RuntimeInterop.unitas_runtime_net_local_client_id(_runtimeHandle);

        ulong[] INetworkProvider.ConnectedClients => _networkClients.ToArray();

        bool INetworkProvider.Spawn(ulong prefabId, ulong ownerClientId, out ulong networkId)
        {
            long spawned = RuntimeInterop.unitas_runtime_net_spawn(_runtimeHandle, prefabId, ownerClientId);
            networkId = spawned > 0 ? (ulong)spawned : 0UL;
            return spawned > 0;
        }

        bool INetworkProvider.Despawn(ulong networkId)
        {
            return RuntimeInterop.unitas_runtime_net_despawn(_runtimeHandle, networkId) == 0;
        }

        bool INetworkProvider.ChangeOwnership(ulong networkId, ulong ownerClientId)
        {
            return RuntimeInterop.unitas_runtime_net_set_ownership(_runtimeHandle, networkId, ownerClientId) == 0;
        }

        bool INetworkProvider.SetVariable(ulong networkId, uint varId, byte[] value)
        {
            if (value == null || value.Length == 0)
            {
                return false;
            }

            IntPtr buffer = AcquireNetworkBuffer(value.Length);
            Marshal.Copy(value, 0, buffer, value.Length);
            int result = RuntimeInterop.unitas_runtime_net_set_variable(
                _runtimeHandle,
                networkId,
                varId,
                (ulong)buffer.ToInt64(),
                (uint)value.Length);
            return result == 0;
        }

        bool INetworkProvider.GetVariable(ulong networkId, uint varId, out byte[] value)
        {
            IntPtr buffer = AcquireNetworkBuffer(NetworkBufferBytes);
            long address = buffer.ToInt64();
            int result = RuntimeInterop.unitas_runtime_net_get_variable(
                _runtimeHandle,
                networkId,
                varId,
                (ulong)(address + NetworkRecordPayloadOffset),
                (ulong)(address + NetworkRecordLengthOffset));
            if (result != 0)
            {
                value = Array.Empty<byte>();
                return false;
            }

            int length = Marshal.ReadInt32(buffer, NetworkRecordLengthOffset);
            if (length <= 0)
            {
                value = Array.Empty<byte>();
                return true;
            }

            value = new byte[length];
            Marshal.Copy(new IntPtr(address + NetworkRecordPayloadOffset), value, 0, length);
            return true;
        }

        bool INetworkProvider.SendRpc(ulong networkId, uint rpcId, long targetClientId, byte[] payload)
        {
            if (payload == null || payload.Length == 0)
            {
                return false;
            }

            IntPtr buffer = AcquireNetworkBuffer(payload.Length);
            Marshal.Copy(payload, 0, buffer, payload.Length);
            int result = RuntimeInterop.unitas_runtime_net_send_rpc(
                _runtimeHandle,
                networkId,
                rpcId,
                targetClientId,
                (ulong)buffer.ToInt64(),
                (uint)payload.Length);
            return result == 0;
        }

        bool INetworkProvider.PollEvent(out NetworkEventRecord record)
        {
            IntPtr buffer = AcquireNetworkBuffer(NetworkBufferBytes);
            long address = buffer.ToInt64();
            int result = RuntimeInterop.unitas_runtime_net_poll_event(
                _runtimeHandle,
                (ulong)(address + NetworkRecordKindOffset),
                (ulong)(address + NetworkRecordFirstOffset),
                (ulong)(address + NetworkRecordSecondOffset),
                (ulong)(address + NetworkRecordPayloadOffset),
                (ulong)(address + NetworkRecordLengthOffset));
            if (result != 1)
            {
                record = default;
                return false;
            }

            int kind = Marshal.ReadInt32(buffer, NetworkRecordKindOffset);
            int length = Marshal.ReadInt32(buffer, NetworkRecordLengthOffset);
            long first = Marshal.ReadInt64(buffer, NetworkRecordFirstOffset);
            long second = Marshal.ReadInt64(buffer, NetworkRecordSecondOffset);
            byte[] payload = Array.Empty<byte>();
            if (length > 0)
            {
                payload = new byte[length];
                Marshal.Copy(new IntPtr(address + NetworkRecordPayloadOffset), payload, 0, length);
            }

            record = new NetworkEventRecord((NetworkEventKind)kind, (ulong)first, (ulong)second, payload);
            TrackConnectedClient(record);
            return true;
        }

        bool INetworkProvider.IsDevelopmentBuild => RuntimeInterop.unitas_runtime_net_development_build(_runtimeHandle) == 1;

        void INetworkProvider.SetSimProfile(ulong delayMs, ulong jitterMs, float lossRate, float duplicationRate)
        {
            int status = RuntimeInterop.unitas_runtime_net_set_sim_profile(_runtimeHandle, delayMs, jitterMs, lossRate, duplicationRate);
            if (status == 0)
            {
                return;
            }

            string reason = GetErrorMessage() ?? "the runtime refused the simulator profile";
            throw new InvalidOperationException(
                "The network simulator is a development-only capability and this build carries none: " + reason);
        }

        private IntPtr AcquireNetworkBuffer(int size)
        {
            int capacity = size > NetworkBufferBytes ? size : NetworkBufferBytes;
            return RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)capacity);
        }

        /// <summary>
        /// The roster holds the participants of the running session. A participant
        /// joins on a connected outcome and leaves on a terminal one.
        /// </summary>
        private void TrackConnectedClient(NetworkEventRecord record)
        {
            if (!NetworkManager.TryReadConnectionOutcome(record, out NetworkConnectionOutcomeRecord outcome))
            {
                return;
            }

            if (outcome.Outcome == NetworkConnectionOutcome.Connected)
            {
                if (!_networkClients.Contains(outcome.ClientId))
                {
                    _networkClients.Add(outcome.ClientId);
                }

                return;
            }

            if (outcome.Outcome != NetworkConnectionOutcome.Connected)
            {
                _networkClients.Remove(outcome.ClientId);
            }
        }
    }
}
