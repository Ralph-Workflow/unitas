namespace UnityEngine
{
    /// <summary>The native mesh body a MeshCollider creates for a runtime mesh.</summary>
    public interface IMeshColliderProvider
    {
        bool TryCreateMeshBody(ulong entity, ulong meshHandle, bool convex, bool isTrigger);
    }

    /// <summary>The native mesh body provider, supplied by the running host.</summary>
    public static class MeshColliderProvider
    {
        private static IMeshColliderProvider? _provider;

        public static IMeshColliderProvider? Provider
        {
            get => _provider ?? RuntimeObjectProvider.Current as IMeshColliderProvider;
            set => _provider = value;
        }
    }

    public class MeshCollider : Collider
    {
        private Mesh? _sharedMesh;
        private bool _convex;
        private Vector3 _center;

        public Mesh? sharedMesh
        {
            get => _sharedMesh;
            set
            {
                _sharedMesh = value;
                PushBody();
            }
        }

        public bool convex
        {
            get => _convex;
            set
            {
                _convex = value;
                PushBody();
            }
        }

        public Vector3 center
        {
            get => _center;
            set => _center = value;
        }

        /// <summary>The native mesh the collider shapes, or zero when it has none.</summary>
        internal ulong RuntimeMeshHandle => _sharedMesh == null ? 0UL : _sharedMesh.NativeMeshHandle;

        private void PushBody()
        {
            GameObject? owner = OwnerOrNull;
            IMeshColliderProvider? provider = MeshColliderProvider.Provider;
            ulong mesh = RuntimeMeshHandle;
            if (owner == null || provider == null || mesh == 0UL)
            {
                return;
            }

            provider.TryCreateMeshBody(owner.NativeEntityId, mesh, _convex, isTrigger);
        }
    }
}
