using System;
using System.Collections.Generic;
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

    public struct ClientRpcParams
    {
        public ulong[]? TargetClientIds { get; set; }
    }

    public struct ServerRpcParams
    {
        public ulong SenderClientId { get; set; }
    }

    public class NetworkBehaviour : MonoBehaviour
    {
        private static readonly Dictionary<ulong, string> RpcNames = new Dictionary<ulong, string>();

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

        public void SendServerRpc(string rpcName, uint rpcId, byte[] payload)
        {
            RegisterRpcName(rpcId, rpcName);
            NetworkObject? owner = _networkObject;
            if (owner == null || owner.Manager == null)
            {
                throw new InvalidOperationException("The network behaviour does not belong to a spawned network object.");
            }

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

            ulong[]? targets = target.TargetClientIds;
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
    }
}
