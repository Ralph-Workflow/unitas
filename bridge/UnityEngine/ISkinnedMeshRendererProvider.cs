namespace UnityEngine
{
    /// <summary>
    /// Native host operations for <see cref="SkinnedMeshRenderer"/>. The setters
    /// push a value into the native skinned mesh, the getters read the state the
    /// native mesh holds.
    /// </summary>
    public interface ISkinnedMeshRendererProvider
    {
        void SetSharedMesh(SkinnedMeshRenderer renderer, Mesh? mesh);

        /// <summary>The handle of the mesh the native skinned mesh draws.</summary>
        ulong GetSharedMeshHandle(SkinnedMeshRenderer renderer);

        void SetRootBone(SkinnedMeshRenderer renderer, Transform? rootBone);

        /// <summary>The entity of the root bone the native skinned mesh holds.</summary>
        ulong GetRootBoneEntity(SkinnedMeshRenderer renderer);

        void SetBones(SkinnedMeshRenderer renderer, Transform[] bones);

        /// <summary>The number of bones the native skinned mesh holds.</summary>
        int GetBoneCount(SkinnedMeshRenderer renderer);

        /// <summary>The entity of the bone at the given index, or zero when the
        /// native skinned mesh holds no bone there.</summary>
        ulong GetBoneEntity(SkinnedMeshRenderer renderer, int index);

        void SetUpdateWhenOffscreen(SkinnedMeshRenderer renderer, bool updateWhenOffscreen);

        /// <summary>Whether the native skinned mesh updates while it is offscreen.</summary>
        bool GetUpdateWhenOffscreen(SkinnedMeshRenderer renderer);

        float GetBlendShapeWeight(SkinnedMeshRenderer renderer, int index);

        void SetBlendShapeWeight(SkinnedMeshRenderer renderer, int index, float value);
    }
}
