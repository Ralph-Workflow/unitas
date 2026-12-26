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

        /// <summary>The managed mesh of every native mesh handle a skinned mesh
        /// draws. The runtime holds the handle alone, so the managed side keeps
        /// the mesh it belongs to.</summary>
        private readonly Dictionary<ulong, Mesh> _sharedMeshes = new Dictionary<ulong, Mesh>();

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

            if (!_skinnedMeshEntities.Contains(entity))
            {
                if (RuntimeInterop.unitas_runtime_skinned_mesh_create(_runtimeHandle, entity) == 0UL)
                {
                    return 0UL;
                }

                _skinnedMeshEntities.Add(entity);
            }

            return entity;
        }

        /// <summary>The entity of a renderer that already holds a native skinned
        /// mesh, without creating one. A read of the native state never brings
        /// a mesh to life.</summary>
        private ulong GetSkinnedMeshEntity(SkinnedMeshRenderer renderer)
        {
            if (_isDisposed || _runtimeHandle == 0UL || renderer == null || renderer.IsDestroyed)
            {
                return 0UL;
            }

            GameObject? owner = renderer.OwnerOrNull;
            if (owner == null || owner.IsDestroyed)
            {
                return 0UL;
            }

            ulong entity = owner.NativeEntityId;
            if (entity == 0UL || !_skinnedMeshEntities.Contains(entity))
            {
                return 0UL;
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

            if (mesh == null)
            {
                RuntimeInterop.unitas_runtime_skinned_mesh_set_shared_mesh(_runtimeHandle, entity, 0UL);
                return;
            }

            ulong meshHandle = mesh.NativeMeshHandle;
            RuntimeInterop.unitas_runtime_skinned_mesh_set_shared_mesh(_runtimeHandle, entity, meshHandle);
            if (meshHandle != 0UL)
            {
                _sharedMeshes[meshHandle] = mesh;
            }
        }

        /// <inheritdoc />
        public ulong GetSharedMeshHandle(SkinnedMeshRenderer renderer)
        {
            ulong entity = GetSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return 0UL;
            }

            return RuntimeInterop.unitas_runtime_skinned_mesh_get_shared_mesh(_runtimeHandle, entity);
        }

        /// <inheritdoc />
        public Mesh? GetSharedMesh(SkinnedMeshRenderer renderer)
        {
            ulong meshHandle = GetSharedMeshHandle(renderer);
            if (meshHandle == 0UL)
            {
                return null;
            }

            if (!_sharedMeshes.TryGetValue(meshHandle, out Mesh? mesh))
            {
                return null;
            }

            return mesh;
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

            // The runtime reads a bone buffer from its path buffer, so the entity
            // ids travel through that buffer instead of a pinned managed array.
            byte[] payload = new byte[boneEntities.Length * sizeof(ulong)];
            Buffer.BlockCopy(boneEntities, 0, payload, 0, payload.Length);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)payload.Length);
            if (buffer == IntPtr.Zero)
            {
                return;
            }

            Marshal.Copy(payload, 0, buffer, payload.Length);
            RuntimeInterop.unitas_runtime_skinned_mesh_set_bones(_runtimeHandle, entity, (UIntPtr)buffer, boneEntities.Length);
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
            ulong entity = GetSkinnedMeshEntity(renderer);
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

        /// <inheritdoc />
        public ulong GetRootBoneEntity(SkinnedMeshRenderer renderer)
        {
            ulong entity = GetSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return 0UL;
            }

            return RuntimeInterop.unitas_runtime_skinned_mesh_get_root_bone(_runtimeHandle, entity);
        }

        /// <inheritdoc />
        public Transform? GetRootBone(SkinnedMeshRenderer renderer)
        {
            ulong rootEntity = GetRootBoneEntity(renderer);
            if (rootEntity == 0UL)
            {
                return null;
            }

            return ResolveTransform(rootEntity);
        }

        /// <inheritdoc />
        public int GetBoneCount(SkinnedMeshRenderer renderer)
        {
            ulong entity = GetSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return 0;
            }

            return RuntimeInterop.unitas_runtime_skinned_mesh_get_bone_count(_runtimeHandle, entity);
        }

        /// <inheritdoc />
        public ulong GetBoneEntity(SkinnedMeshRenderer renderer, int index)
        {
            ulong entity = GetSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return 0UL;
            }

            return RuntimeInterop.unitas_runtime_skinned_mesh_get_bone(_runtimeHandle, entity, index);
        }

        /// <inheritdoc />
        public Transform[] GetBones(SkinnedMeshRenderer renderer)
        {
            int count = GetBoneCount(renderer);
            if (count <= 0)
            {
                return Array.Empty<Transform>();
            }

            Transform[] bones = new Transform[count];
            for (int i = 0; i < count; i++)
            {
                bones[i] = ResolveTransform(GetBoneEntity(renderer, i))!;
            }

            return bones;
        }

        /// <inheritdoc />
        public bool GetUpdateWhenOffscreen(SkinnedMeshRenderer renderer)
        {
            ulong entity = GetSkinnedMeshEntity(renderer);
            if (entity == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_skinned_mesh_get_update_when_offscreen(_runtimeHandle, entity) != 0;
        }

        /// <inheritdoc />
        public void Destroy(SkinnedMeshRenderer renderer)
        {
            if (ReferenceEquals(renderer, null))
            {
                return;
            }

            GameObject? owner = renderer.OwnerOrNull;
            if (owner == null)
            {
                return;
            }

            ReleaseSkinnedMesh(owner.NativeEntityId);
        }

        /// <summary>Releases the native skinned mesh of an entity. A destroyed
        /// component or an unloaded scene takes the mesh with it.</summary>
        internal void ReleaseSkinnedMesh(ulong entity)
        {
            if (entity == 0UL || !_skinnedMeshEntities.Remove(entity))
            {
                return;
            }

            if (!_isDisposed && _runtimeHandle != 0UL)
            {
                RuntimeInterop.unitas_runtime_skinned_mesh_destroy(_runtimeHandle, entity);
            }
        }

        /// <summary>The managed transform of an entity, or null when the entity
        /// has no managed object.</summary>
        private Transform? ResolveTransform(ulong entity)
        {
            if (entity == 0UL || !_entityGameObjects.TryGetValue(entity, out GameObject? owner) || owner == null || owner.IsDestroyed)
            {
                return null;
            }

            return owner.transform;
        }

        /// <summary>Releases the skinned mesh state the host holds. The runtime
        /// is destroyed as a whole, so the native meshes need no teardown.</summary>
        internal void ClearSkinnedMeshState()
        {
            _skinnedMeshEntities.Clear();
            _sharedMeshes.Clear();
        }
    }
}
