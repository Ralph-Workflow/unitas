using System;
using UnityEngine;

namespace Unity.Netcode
{
    public abstract class NetworkTransport : MonoBehaviour
    {
        public ushort Port { get; set; } = 7777;

        public int MaxClients { get; set; } = 16;

        public bool IsRunning { get; protected set; }

        public virtual bool StartHost()
        {
            return false;
        }

        public virtual bool StartServer()
        {
            return false;
        }

        public virtual bool StartClient()
        {
            return false;
        }

        public virtual void Shutdown()
        {
            IsRunning = false;
        }
    }
}
