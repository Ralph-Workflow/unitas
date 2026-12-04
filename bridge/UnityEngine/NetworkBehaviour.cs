using System;
using System.Collections.Generic;
using System.Reflection;
using UnityEngine;

namespace Unity.Netcode
{
    [AttributeUsage(AttributeTargets.Method, AllowMultiple = false)]
    public sealed class ServerRpcAttribute : Attribute
    {
        public bool RequireOwnership { get; set; } = true;
    }

    [AttributeUsage(AttributeTargets.Method, AllowMultiple = false)]
    public sealed class ClientRpcAttribute : Attribute
    {
        public bool RequireOwnership { get; set; }
    }

    public struct ClientRpcSendParams
    {
        public ulong[]? TargetClientIds { get; set; }
    }

    public struct ClientRpcParams
    {
        public ClientRpcSendParams Send { get; set; }
    }

    public struct ServerRpcParams
    {
        public ulong SenderClientId { get; set; }
    }

    public class NetworkBehaviour : MonoBehaviour
    {
        private static readonly Dictionary<ulong, string> RpcNames = new Dictionary<ulong, string>();

        private readonly Dictionary<uint, RpcRegistration> _rpcs = new Dictionary<uint, RpcRegistration>();

        private NetworkObject? _networkObject;

        public NetworkObject? NetworkObject
        {
            get => _networkObject;
            set
            {
                if (_networkObject == value)
                {
                    return;
                }

                _networkObject?.Detach(this);
                _networkObject = value;
                _networkObject?.Attach(this);
            }
        }

        public bool IsSpawned => _networkObject != null && _networkObject.IsSpawned;

        public ulong NetworkObjectId => _networkObject?.NetworkObjectId ?? 0UL;

        public bool IsOwner => _networkObject != null && _networkObject.IsOwner;

        public ulong OwnerClientId => _networkObject?.OwnerClientId ?? 0UL;

        public static void RegisterRpcName(uint rpcId, string rpcName)
        {
            RpcNames[rpcId] = rpcName;
        }

        public static string RpcName(uint rpcId)
        {
            return RpcNames.TryGetValue(rpcId, out string? name)
                ? name
                : "rpc " + rpcId.ToString(System.Globalization.CultureInfo.InvariantCulture);
        }

        /// <summary>
        /// Declares the rpc the script answers for <paramref name="rpcId"/>. Both peers
        /// register the same rpc, so a received rpc reaches the script's own method.
        /// </summary>
        public void RegisterRpc(uint rpcId, string methodName)
        {
            RegisterRpcName(rpcId, methodName);
            MethodInfo? method = FindRpcMethod(methodName);
            ServerRpcAttribute? serverRpc = method?.GetCustomAttribute<ServerRpcAttribute>();
            ClientRpcAttribute? clientRpc = method?.GetCustomAttribute<ClientRpcAttribute>();
            bool requireOwnership = serverRpc != null
                ? serverRpc.RequireOwnership
                : clientRpc != null && clientRpc.RequireOwnership;
            _rpcs[rpcId] = new RpcRegistration(method, requireOwnership);
        }

        public void SendServerRpc(string rpcName, uint rpcId, byte[] payload)
        {
            RegisterRpcName(rpcId, rpcName);
            NetworkObject? owner = _networkObject;
            if (owner == null || owner.Manager == null)
            {
                throw new InvalidOperationException("The network behaviour does not belong to a spawned network object.");
            }

            RequireOwnership(rpcId, owner);
            owner.Manager.SendRpc(owner.NetworkObjectId, rpcId, -1L, payload);
        }

        public void SendClientRpc(string rpcName, uint rpcId, byte[] payload, ClientRpcParams target)
        {
            RegisterRpcName(rpcId, rpcName);
            NetworkObject? owner = _networkObject;
            if (owner == null || owner.Manager == null)
            {
                throw new InvalidOperationException("The network behaviour does not belong to a spawned network object.");
            }

            ulong[]? targets = target.Send.TargetClientIds;
            if (targets == null || targets.Length == 0)
            {
                owner.Manager.SendRpc(owner.NetworkObjectId, rpcId, -1L, payload);
                return;
            }

            for (int index = 0; index < targets.Length; index++)
            {
                owner.Manager.SendRpc(owner.NetworkObjectId, rpcId, (long)targets[index], payload);
            }
        }

        public virtual void OnNetworkSpawn()
        {
        }

        public virtual void OnNetworkDespawn()
        {
        }

        public virtual void OnGainedOwnership()
        {
        }

        public virtual void OnLostOwnership()
        {
        }

        internal bool OwnsRpc(uint rpcId)
        {
            return _rpcs.ContainsKey(rpcId);
        }

        internal bool InvokeRpc(uint rpcId, byte[] payload)
        {
            if (!_rpcs.TryGetValue(rpcId, out RpcRegistration? registration))
            {
                return false;
            }

            MethodInfo? method = registration.Method;
            if (method == null)
            {
                return false;
            }

            try
            {
                ParameterInfo[] parameters = method.GetParameters();
                object?[] arguments = NetworkRpcCodec.DecodeAll(
                    Array.ConvertAll(parameters, parameter => parameter.ParameterType),
                    payload);
                method.Invoke(this, arguments);
            }
            catch (TargetInvocationException ex)
            {
                Debug.LogException(ex.InnerException ?? ex, this);
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                Debug.LogException(ex, this);
            }

            return true;
        }

        private void RequireOwnership(uint rpcId, NetworkObject owner)
        {
            NetworkManager? manager = owner.Manager;
            if (manager == null || manager.IsServer || owner.IsOwner)
            {
                return;
            }

            if (!_rpcs.TryGetValue(rpcId, out RpcRegistration? registration) || !registration.RequireOwnership)
            {
                return;
            }

            throw new NetworkRpcRejectedException(
                NetworkManager.RpcRejectionMessage(
                    rpcId,
                    owner.NetworkObjectId,
                    manager.LocalClientId,
                    "the participant does not own the object"));
        }

        private MethodInfo? FindRpcMethod(string methodName)
        {
            MethodInfo[] methods = GetType().GetMethods(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            for (int index = 0; index < methods.Length; index++)
            {
                if (methods[index].Name == methodName)
                {
                    return methods[index];
                }
            }

            return null;
        }

        private sealed class RpcRegistration
        {
            public RpcRegistration(MethodInfo? method, bool requireOwnership)
            {
                Method = method;
                RequireOwnership = requireOwnership;
            }

            public MethodInfo? Method { get; }

            public bool RequireOwnership { get; }
        }
    }

    /// <summary>
    /// Encodes and decodes the arguments a network rpc carries.
    /// </summary>
    public static class NetworkRpcCodec
    {
        public static byte[] Encode(params object?[] arguments)
        {
            List<byte> bytes = new List<byte>();
            for (int index = 0; index < arguments.Length; index++)
            {
                object? argument = arguments[index];
                switch (argument)
                {
                    case bool value:
                        bytes.Add(value ? (byte)1 : (byte)0);
                        break;
                    case byte value:
                        bytes.Add(value);
                        break;
                    case int value:
                        bytes.AddRange(BitConverter.GetBytes(value));
                        break;
                    case uint value:
                        bytes.AddRange(BitConverter.GetBytes(value));
                        break;
                    case long value:
                        bytes.AddRange(BitConverter.GetBytes(value));
                        break;
                    case ulong value:
                        bytes.AddRange(BitConverter.GetBytes(value));
                        break;
                    case float value:
                        bytes.AddRange(BitConverter.GetBytes(value));
                        break;
                    case double value:
                        bytes.AddRange(BitConverter.GetBytes(value));
                        break;
                    case string value:
                        WriteBytes(bytes, System.Text.Encoding.UTF8.GetBytes(value));
                        break;
                    case byte[] value:
                        WriteBytes(bytes, value);
                        break;
                    default:
                        throw new NotSupportedException(
                            "Network rpcs do not carry the type "
                            + (argument == null ? "null" : argument.GetType().Name) + ".");
                }
            }

            return bytes.ToArray();
        }

        public static object?[] DecodeAll(Type[] types, byte[] payload)
        {
            object?[] values = new object?[types.Length];
            int offset = 0;
            for (int index = 0; index < types.Length; index++)
            {
                values[index] = DecodeValue(types[index], payload, ref offset);
            }

            return values;
        }

        private static object? DecodeValue(Type type, byte[] payload, ref int offset)
        {
            if (type == typeof(bool))
            {
                bool value = offset < payload.Length && payload[offset] != 0;
                offset += 1;
                return value;
            }

            if (type == typeof(byte))
            {
                byte value = offset < payload.Length ? payload[offset] : (byte)0;
                offset += 1;
                return value;
            }

            if (type == typeof(int))
            {
                int value = BitConverter.ToInt32(payload, offset);
                offset += 4;
                return value;
            }

            if (type == typeof(uint))
            {
                uint value = BitConverter.ToUInt32(payload, offset);
                offset += 4;
                return value;
            }

            if (type == typeof(long))
            {
                long value = BitConverter.ToInt64(payload, offset);
                offset += 8;
                return value;
            }

            if (type == typeof(ulong))
            {
                ulong value = BitConverter.ToUInt64(payload, offset);
                offset += 8;
                return value;
            }

            if (type == typeof(float))
            {
                float value = BitConverter.ToSingle(payload, offset);
                offset += 4;
                return value;
            }

            if (type == typeof(double))
            {
                double value = BitConverter.ToDouble(payload, offset);
                offset += 8;
                return value;
            }

            if (type == typeof(string))
            {
                byte[] data = ReadBytes(payload, ref offset);
                return System.Text.Encoding.UTF8.GetString(data);
            }

            if (type == typeof(byte[]))
            {
                return ReadBytes(payload, ref offset);
            }

            throw new NotSupportedException("Network rpcs do not carry the type " + type.Name + ".");
        }

        private static void WriteBytes(List<byte> bytes, byte[] data)
        {
            bytes.AddRange(BitConverter.GetBytes(data.Length));
            bytes.AddRange(data);
        }

        private static byte[] ReadBytes(byte[] payload, ref int offset)
        {
            if (offset + 4 > payload.Length)
            {
                offset = payload.Length;
                return Array.Empty<byte>();
            }

            int length = BitConverter.ToInt32(payload, offset);
            offset += 4;
            if (length < 0 || offset + length > payload.Length)
            {
                offset = payload.Length;
                return Array.Empty<byte>();
            }

            byte[] data = new byte[length];
            Array.Copy(payload, offset, data, 0, length);
            offset += length;
            return data;
        }
    }
}
