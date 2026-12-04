using Unity.Netcode;
using UnityEngine;

namespace Unitas.Samples.NetFixture
{
    public class NetSessionFixture : NetworkBehaviour
    {
        public string Role = "host";
        public int Port = 7777;
        public int PrefabId = 4242;
        public int VariableId = 1;
        public int VariableValue = 7;

        private NetworkVariable<int> _score = null!;

        public override void Start()
        {
            _score = new NetworkVariable<int>();
            _score.OnValueChanged += OnScoreChanged;
            var manager = NetworkManager.Singleton;
            if (manager == null)
            {
                // The fixture scene carries no NetworkManager component, so the
                // session owner creates one and drives it.
                var carrier = new GameObject("NetworkManager");
                manager = carrier.AddComponent<NetworkManager>();
                Debug.Log("net-fixture: the scene carried no NetworkManager, so the fixture created one");
            }
            if (Role == "host")
            {
                manager.StartHost();
                Debug.Log($"net-fixture: hosting on port {Port}");
                return;
            }
            if (Role == "server")
            {
                manager.StartServer();
                Debug.Log($"net-fixture: serving on port {Port}");
                return;
            }
            manager.StartClient();
            Debug.Log($"net-fixture: connecting to port {Port}");
        }

        public void Shutdown()
        {
            var manager = NetworkManager.Singleton;
            if (manager != null)
            {
                manager.Shutdown();
            }
        }

        public override void OnNetworkSpawn()
        {
            Debug.Log($"net-fixture: network object {NetworkObjectId} spawned");
            NetworkObject? owner = NetworkObject;
            if (owner != null)
            {
                // A detached variable skips the runtime, so the owner takes it.
                owner.Attach(_score);
            }
            if (Role != "host")
            {
                return;
            }
            _score.Value = VariableValue;
            Debug.Log($"net-fixture: host set variable {VariableId} to {VariableValue}");
        }

        public override void OnNetworkDespawn()
        {
            Debug.Log($"net-fixture: network object {NetworkObjectId} despawned");
        }

        public override void OnGainedOwnership()
        {
            Debug.Log($"net-fixture: network object {NetworkObjectId} gained ownership");
        }

        public override void OnLostOwnership()
        {
            Debug.Log($"net-fixture: network object {NetworkObjectId} lost ownership");
        }

        private void OnScoreChanged(int previous, int current)
        {
            Debug.Log($"net-fixture: variable {VariableId} changed from {previous} to {current}");
        }
    }
}
