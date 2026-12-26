using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Unitas.Bridge
{
    /// <summary>
    /// Native runtime provider for <see cref="SkinnedMeshRenderer"/>.
    /// </summary>
    public sealed partial class BridgeHost : ISkinnedMeshRendererProvider
    {
        private readonly HashSet<ulong> _skinnedMeshEntities = new HashSet<ulong>();

        private ulong EnsureSkinnedMeshEntity(SkinnedMeshRenderer renderer)
        {
            if (_isDisposed || _runtimeHandle == 0UL || renderer == null || renderer.gameObject == null)
            {
                return 0UL;
            }

            ulong entity = renderer.gameObject.NativeEntityId;
            if (entity == 0UL)
            {
                return 0UL;
            }

            if (_skinnedMeshEntities.Add(entity))
            {
                RuntimeInterop.unitas_runtime_skinned_mesh_create(_runtimeHandle, entity);
            }

            return entity;
        }

        /// <inheritdoc />
        public void SetSharedMesh(SkinnedMeshRenderer renderer, Mesh? mesh)
        {
            ulong entity = EnsureSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return;
            }

            ulong meshHandle = mesh != null ? mesh.NativeMeshHandle : 0UL;
            RuntimeInterop.unitas_runtime_skinned_mesh_set_shared_mesh(_runtimeHandle, entity, meshHandle);
        }

        /// <inheritdoc />
        public void SetRootBone(SkinnedMeshRenderer renderer, Transform? rootBone)
        {
            ulong entity = EnsureSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return;
            }

            ulong rootEntity = rootBone != null && rootBone.gameObject != null ? rootBone.gameObject.NativeEntityId : 0UL;
            RuntimeInterop.unitas_runtime_skinned_mesh_set_root_bone(_runtimeHandle, entity, rootEntity);
        }

        /// <inheritdoc />
        public void SetBones(SkinnedMeshRenderer renderer, Transform[] bones)
        {
            ulong entity = EnsureSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return;
            }

            if (bones == null || bones.Length == 0)
            {
                RuntimeInterop.unitas_runtime_skinned_mesh_set_bones(_runtimeHandle, entity, UIntPtr.Zero, 0);
                return;
            }

            ulong[] boneEntities = new ulong[bones.Length];
            for (int i = 0; i < bones.Length; i++)
            {
                Transform? bone = bones[i];
                boneEntities[i] = bone != null && bone.gameObject != null ? bone.gameObject.NativeEntityId : 0UL;
            }

            GCHandle handle = GCHandle.Alloc(boneEntities, GCHandleType.Pinned);
            try
            {
                UIntPtr address = checked((UIntPtr)(ulong)handle.AddrOfPinnedObject().ToInt64());
                RuntimeInterop.unitas_runtime_skinned_mesh_set_bones(_runtimeHandle, entity, address, boneEntities.Length);
            }
            finally
            {
                handle.Free();
            }
        }

        /// <inheritdoc />
        public void SetUpdateWhenOffscreen(SkinnedMeshRenderer renderer, bool updateWhenOffscreen)
        {
            ulong entity = EnsureSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return;
            }

            RuntimeInterop.unitas_runtime_skinned_mesh_set_update_when_offscreen(
                _runtimeHandle,
                entity,
                updateWhenOffscreen ? 1 : 0);
        }

        /// <inheritdoc />
        public float GetBlendShapeWeight(SkinnedMeshRenderer renderer, int index)
        {
            ulong entity = EnsureSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return 0f;
            }

            return RuntimeInterop.unitas_runtime_skinned_mesh_get_blend_shape_weight(_runtimeHandle, entity, index);
        }

        /// <inheritdoc />
        public void SetBlendShapeWeight(SkinnedMeshRenderer renderer, int index, float value)
        {
            ulong entity = EnsureSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return;
            }

            RuntimeInterop.unitas_runtime_skinned_mesh_set_blend_shape_weight(_runtimeHandle, entity, index, value);
        }
    }
}
