namespace UnityEngine
{
    /// <summary>Native host operations for <see cref="SkinnedMeshRenderer"/>.</summary>
    public interface ISkinnedMeshRendererProvider
    {
        void SetSharedMesh(SkinnedMeshRenderer renderer, Mesh? mesh);
        void SetRootBone(SkinnedMeshRenderer renderer, Transform? rootBone);
        void SetBones(SkinnedMeshRenderer renderer, Transform[] bones);
        void SetUpdateWhenOffscreen(SkinnedMeshRenderer renderer, bool updateWhenOffscreen);
        float GetBlendShapeWeight(SkinnedMeshRenderer renderer, int index);
        void SetBlendShapeWeight(SkinnedMeshRenderer renderer, int index, float value);
    }
}
