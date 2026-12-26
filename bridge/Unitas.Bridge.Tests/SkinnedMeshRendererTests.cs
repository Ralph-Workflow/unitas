using System;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class SkinnedMeshRendererTests
    {
        public static void Run()
        {
            using (BridgeHost host = new BridgeHost())
            {
                if (!ReferenceEquals(SkinnedMeshRenderer.Provider, host))
                {
                    throw new InvalidOperationException("BridgeHost did not register as SkinnedMeshRenderer.Provider.");
                }

                GameObject root = new GameObject("SkinnedRoot");
                GameObject boneA = new GameObject("BoneA");
                GameObject boneB = new GameObject("BoneB");
                SkinnedMeshRenderer renderer = root.AddComponent<SkinnedMeshRenderer>();

                Mesh mesh = new Mesh();
                mesh.vertices = new[]
                {
                    new Vector3(0f, 0f, 0f),
                    new Vector3(1f, 0f, 0f),
                    new Vector3(0f, 1f, 0f),
                };
                mesh.triangles = new[] { 0, 1, 2 };

                renderer.sharedMesh = mesh;
                renderer.rootBone = boneA.transform;
                renderer.bones = new[] { boneA.transform, boneB.transform };
                renderer.updateWhenOffscreen = true;
                renderer.SetBlendShapeWeight(0, 42.5f);

                float weight = renderer.GetBlendShapeWeight(0);
                if (Math.Abs(weight - 42.5f) > 1e-4f)
                {
                    throw new InvalidOperationException($"Expected blend shape weight 42.5, got {weight}.");
                }
            }

            if (SkinnedMeshRenderer.Provider != null)
            {
                throw new InvalidOperationException("BridgeHost.Dispose did not clear SkinnedMeshRenderer.Provider.");
            }
        }
    }
}
