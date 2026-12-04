using System;
using System.Collections.Generic;
using UnityEngine;

namespace Unity.Netcode
{
    public class NetworkObject : MonoBehaviour
    {
        private readonly List<NetworkBehaviour> _behaviours = new List<NetworkBehaviour>();
        private readonly List<NetworkVariableBase> _variables = new List<NetworkVariableBase>();

        public ulong NetworkObjectId { get; internal set; }

        public bool IsSpawned { get; internal set; }

        public ulong OwnerClientId { get; internal set; }

        public NetworkManager? Manager { get; internal set; }

        public bool IsOwner => Manager != null && OwnerClientId == Manager.LocalClientId;

        public IReadOnlyList<NetworkBehaviour> Behaviours => _behaviours;

        public bool Spawn(ulong prefabId)
        {
            NetworkManager? manager = Manager ?? NetworkManager.Singleton;
            if (manager == null)
            {
                return false;
            }

            NetworkObject? spawned = manager.SpawnObject(prefabId, manager.LocalClientId);
            if (spawned == null)
            {
                return false;
            }

            Manager = manager;
            NetworkObjectId = spawned.NetworkObjectId;
            OwnerClientId = spawned.OwnerClientId;
            IsSpawned = true;
            return true;
        }

        public bool Despawn()
        {
            NetworkManager? manager = Manager;
            if (manager == null)
            {
                return false;
            }

            return manager.DespawnObject(NetworkObjectId);
        }

        public bool ChangeOwnership(ulong clientId)
        {
            NetworkManager? manager = Manager;
            if (manager == null)
            {
                return false;
            }

            return manager.ChangeOwnership(NetworkObjectId, clientId);
        }

        public bool RemoveOwnership()
        {
            return ChangeOwnership(0UL);
        }

        public void Attach(NetworkBehaviour behaviour)
        {
            if (behaviour == null || _behaviours.Contains(behaviour))
            {
                return;
            }

            _behaviours.Add(behaviour);
            if (IsSpawned)
            {
                behaviour.OnNetworkSpawn();
            }
        }

        public void Detach(NetworkBehaviour behaviour)
        {
            _behaviours.Remove(behaviour);
        }

        public void Attach(NetworkVariableBase variable)
        {
            if (variable == null || _variables.Contains(variable))
            {
                return;
            }

            _variables.Add(variable);
            variable.Owner = this;
            if (variable.VariableId == 0U)
            {
                variable.VariableId = NextVariableId();
            }
        }

        public virtual void OnNetworkSpawn()
        {
            for (int index = 0; index < _behaviours.Count; index++)
            {
                _behaviours[index].OnNetworkSpawn();
            }
        }

        public virtual void OnNetworkDespawn()
        {
            for (int index = 0; index < _behaviours.Count; index++)
            {
                _behaviours[index].OnNetworkDespawn();
            }
        }

        public virtual void OnGainedOwnership()
        {
            for (int index = 0; index < _behaviours.Count; index++)
            {
                _behaviours[index].OnGainedOwnership();
            }
        }

        public virtual void OnLostOwnership()
        {
            for (int index = 0; index < _behaviours.Count; index++)
            {
                _behaviours[index].OnLostOwnership();
            }
        }

        internal NetworkBehaviour? FindRpcBehaviour(uint rpcId)
        {
            for (int index = 0; index < _behaviours.Count; index++)
            {
                if (_behaviours[index].OwnsRpc(rpcId))
                {
                    return _behaviours[index];
                }
            }

            return null;
        }

        private uint NextVariableId()
        {
            uint candidate = 1U;
            while (ContainsVariable(candidate))
            {
                candidate++;
            }

            return candidate;
        }

        private bool ContainsVariable(uint variableId)
        {
            for (int index = 0; index < _variables.Count; index++)
            {
                if (_variables[index].VariableId == variableId)
                {
                    return true;
                }
            }

            return false;
        }

        internal void ApplyVariableChanged(uint varId, byte[] value)
        {
            for (int index = 0; index < _variables.Count; index++)
            {
                NetworkVariableBase variable = _variables[index];
                if (variable.VariableId == varId)
                {
                    variable.ApplyValue(value);
                    return;
                }
            }
        }
    }
}
