using System;
using System.Linq;
using System.Runtime.InteropServices;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The skinned mesh renderer surface: the managed wrapper drives the native
    /// skinned mesh, and the emitted declarations keep the pinned native widths.
    /// </summary>
    public static class SkinnedMeshRendererTests
    {
        public static void Run()
        {
            ManagedRendererDrivesTheNativeSkinning();
            NativeDeclarationsKeepThePinnedWidths();
        }

        private static void ManagedRendererDrivesTheNativeSkinning()
        {
            using (BridgeHost host = new BridgeHost())
            {
                if (!ReferenceEquals(SkinnedMeshRenderer.Provider, host))
                {
                    throw new InvalidOperationException("BridgeHost did not register as SkinnedMeshRenderer.Provider.");
                }

                ISkinnedMeshRendererProvider? provider = SkinnedMeshRenderer.Provider;
                if (provider == null)
                {
                    throw new InvalidOperationException("The skinned mesh renderer provider is missing.");
                }

                GameObject root = new GameObject("SkinnedRoot");
                GameObject boneA = new GameObject("BoneA");
                GameObject boneB = new GameObject("BoneB");
                try
                {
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

                    Check.That(
                        "The native keeps the shared mesh",
                        provider.GetSharedMeshHandle(renderer) == mesh.NativeMeshHandle);
                    Check.That(
                        "The native keeps the root bone",
                        provider.GetRootBoneEntity(renderer) == boneA.NativeEntityId);
                    Check.Equal(
                        "The native keeps the bone count",
                        2,
                        provider.GetBoneCount(renderer));
                    Check.That(
                        "The native keeps the first bone",
                        provider.GetBoneEntity(renderer, 0) == boneA.NativeEntityId);
                    Check.That(
                        "The native keeps the second bone",
                        provider.GetBoneEntity(renderer, 1) == boneB.NativeEntityId);
                    Check.Equal(
                        "The native keeps the offscreen flag",
                        true,
                        provider.GetUpdateWhenOffscreen(renderer));
                    Check.Equal(
                        "The native keeps the blend shape weight",
                        42.5f,
                        renderer.GetBlendShapeWeight(0));
                }
                finally
                {
                    UnityEngine.Object.Destroy(root);
                    UnityEngine.Object.Destroy(boneA);
                    UnityEngine.Object.Destroy(boneB);
                }
            }

            if (SkinnedMeshRenderer.Provider != null)
            {
                throw new InvalidOperationException("BridgeHost.Dispose did not clear SkinnedMeshRenderer.Provider.");
            }
        }

        private static void NativeDeclarationsKeepThePinnedWidths()
        {
            AssertDeclaration("unitas_runtime_skinned_mesh_create", typeof(ulong), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_skinned_mesh_destroy", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_skinned_mesh_get_shared_mesh", typeof(ulong), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_skinned_mesh_set_shared_mesh", typeof(int), typeof(ulong), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_skinned_mesh_get_root_bone", typeof(ulong), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_skinned_mesh_set_root_bone", typeof(int), typeof(ulong), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_skinned_mesh_get_bone_count", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_skinned_mesh_get_bone", typeof(ulong), typeof(ulong), typeof(ulong), typeof(int));
            AssertDeclaration("unitas_runtime_skinned_mesh_set_bones", typeof(int), typeof(ulong), typeof(ulong), typeof(UIntPtr), typeof(int));
            AssertDeclaration("unitas_runtime_skinned_mesh_get_update_when_offscreen", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_skinned_mesh_set_update_when_offscreen", typeof(int), typeof(ulong), typeof(ulong), typeof(int));
            AssertDeclaration("unitas_runtime_skinned_mesh_get_blend_shape_weight", typeof(float), typeof(ulong), typeof(ulong), typeof(int));
            AssertDeclaration("unitas_runtime_skinned_mesh_set_blend_shape_weight", typeof(int), typeof(ulong), typeof(ulong), typeof(int), typeof(float));
        }

        private static void AssertDeclaration(string name, Type returnType, params Type[] parameterTypes)
        {
            var method = typeof(RuntimeInterop).GetMethods().FirstOrDefault(candidate => candidate.Name == name);
            Check.That(name + " is declared", method != null);
            if (method == null)
            {
                return;
            }

            Check.That(name + " returns the pinned type", method.ReturnType == returnType);
            var parameters = method.GetParameters();
            Check.Equal(name + " takes the pinned parameter count", parameterTypes.Length, parameters.Length);
            for (int index = 0; index < parameterTypes.Length && index < parameters.Length; index++)
            {
                Check.That(name + " parameter " + index + " keeps the pinned width", parameters[index].ParameterType == parameterTypes[index]);
            }

            var import = (DllImportAttribute?)Attribute.GetCustomAttribute(method, typeof(DllImportAttribute));
            Check.That(name + " is a native import", import != null);
            if (import == null)
            {
                return;
            }

            Check.Equal(name + " imports the runtime library", "unitas_runtime", import.Value);
            Check.That(name + " uses the cdecl calling convention", import.CallingConvention == CallingConvention.Cdecl);
        }
    }
}
