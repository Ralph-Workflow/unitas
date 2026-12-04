using UnityEngine;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost : IMeshColliderProvider
    {
        public bool TryCreateMeshBody(ulong entity, ulong meshHandle, bool convex, bool isTrigger)
        {
            if (_isDisposed || _runtimeHandle == 0 || entity == 0 || meshHandle == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_object_create_mesh_body(
                _runtimeHandle,
                entity,
                meshHandle,
                convex ? 1U : 0U,
                isTrigger ? 1U : 0U) == 0;
        }
    }
}
