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
            ReadOnlyGettersDoNotCreateNativeState();
            DestroyingTheRendererReleasesTheNativeHandle();
            CallsAgainstADisposedHostAreSafe();
            NativeDeclarationsKeepThePinnedWidths();
            PublicGettersAnswerTheLiveRenderer();
            NegativeBlendShapeIndexThrows();
            ClearingTheSkinningStateEmptiesTheGetters();
            ANullProviderAnswersTheDefaults();
            ANativelyCreatedMeshIsReadable();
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

        private static void ReadOnlyGettersDoNotCreateNativeState()
        {
            using (BridgeHost host = new BridgeHost())
            {
                ISkinnedMeshRendererProvider? provider = SkinnedMeshRenderer.Provider;
                if (provider == null)
                {
                    throw new InvalidOperationException("The skinned mesh renderer provider is missing.");
                }

                GameObject root = new GameObject("ReadOnlySkinRoot");
                try
                {
                    SkinnedMeshRenderer renderer = root.AddComponent<SkinnedMeshRenderer>();

                    Check.Equal("A fresh renderer has no blend shape weight", 0f, renderer.GetBlendShapeWeight(0));
                    Check.That("A fresh renderer draws no mesh", provider.GetSharedMeshHandle(renderer) == 0UL);
                    Check.Equal("A fresh renderer has no bones", 0, provider.GetBoneCount(renderer));
                    Check.That("A fresh renderer has no root bone", provider.GetRootBoneEntity(renderer) == 0UL);
                    Check.That("A fresh renderer has no managed root bone", provider.GetRootBone(renderer) == null);
                    Check.Equal("A fresh renderer has no managed bones", 0, provider.GetBones(renderer).Length);
                    Check.That("A fresh renderer has no managed mesh", provider.GetSharedMesh(renderer) == null);

                    // The mutator still brings the native skinned mesh to life.
                    renderer.SetBlendShapeWeight(0, 42.5f);
                    Check.Equal("The native keeps the blend shape weight", 42.5f, renderer.GetBlendShapeWeight(0));
                }
                finally
                {
                    UnityEngine.Object.Destroy(root);
                }
            }
        }

        private static void DestroyingTheRendererReleasesTheNativeHandle()
        {
            using (BridgeHost host = new BridgeHost())
            {
                ISkinnedMeshRendererProvider? provider = SkinnedMeshRenderer.Provider;
                if (provider == null)
                {
                    throw new InvalidOperationException("The skinned mesh renderer provider is missing.");
                }

                GameObject root = new GameObject("DestroyedSkinRoot");
                GameObject bone = new GameObject("DestroyedSkinBone");
                try
                {
                    SkinnedMeshRenderer renderer = root.AddComponent<SkinnedMeshRenderer>();
                    SkinnedMeshRenderer sibling = root.AddComponent<SkinnedMeshRenderer>();

                    Mesh mesh = new Mesh();
                    mesh.vertices = new[]
                    {
                        new Vector3(0f, 0f, 0f),
                        new Vector3(1f, 0f, 0f),
                        new Vector3(0f, 1f, 0f),
                    };
                    mesh.triangles = new[] { 0, 1, 2 };

                    renderer.sharedMesh = mesh;
                    renderer.rootBone = bone.transform;
                    renderer.bones = new[] { bone.transform };

                    Check.That("The native keeps the shared mesh", provider.GetSharedMeshHandle(renderer) == mesh.NativeMeshHandle);
                    Check.That(
                        "The managed getter answers the shared mesh",
                        mesh.NativeMeshHandle == 0UL || ReferenceEquals(provider.GetSharedMesh(renderer), mesh));
                    Check.That("The managed getter answers the root bone", ReferenceEquals(provider.GetRootBone(renderer), bone.transform));
                    Check.Equal("The managed getter answers the bone count", 1, provider.GetBones(renderer).Length);
                    Check.That("The managed getter answers the first bone", ReferenceEquals(provider.GetBones(renderer)[0], bone.transform));

                    // The sibling renderer shares the native skinned mesh of the entity, so
                    // it shows whether the native mesh is still alive.
                    Check.That("The sibling renderer shares the native mesh", provider.GetSharedMeshHandle(sibling) == mesh.NativeMeshHandle);

                    UnityEngine.Object.Destroy(renderer);
                    UnityEngine.Object.DestroyPendingDestroys();

                    Check.That("The destroyed renderer releases the native mesh", provider.GetSharedMeshHandle(sibling) == 0UL);

                    bool threw = false;
                    try
                    {
                        _ = renderer.sharedMesh;
                    }
                    catch (MissingReferenceException)
                    {
                        threw = true;
                    }

                    Check.That("The destroyed renderer throws on access", threw);

                    // Releasing a renderer twice must not throw.
                    provider.Destroy(renderer);
                }
                finally
                {
                    UnityEngine.Object.Destroy(root);
                    UnityEngine.Object.Destroy(bone);
                }
            }
        }

        private static void CallsAgainstADisposedHostAreSafe()
        {
            BridgeHost host = new BridgeHost();
            ISkinnedMeshRendererProvider? provider = SkinnedMeshRenderer.Provider;
            if (provider == null)
            {
                throw new InvalidOperationException("The skinned mesh renderer provider is missing.");
            }

            GameObject root = new GameObject("DisposedSkinRoot");
            SkinnedMeshRenderer renderer = root.AddComponent<SkinnedMeshRenderer>();
            renderer.sharedMesh = new Mesh();

            host.Dispose();

            Check.Equal("A disposed host answers the blend shape weight", 0f, provider.GetBlendShapeWeight(renderer, 0));
            Check.That("A disposed host draws no mesh", provider.GetSharedMeshHandle(renderer) == 0UL);
            Check.Equal("A disposed host has no bones", 0, provider.GetBoneCount(renderer));
            Check.That("A disposed host has no root bone", provider.GetRootBoneEntity(renderer) == 0UL);
            Check.That("A disposed host has no managed root bone", provider.GetRootBone(renderer) == null);
            Check.Equal("A disposed host has no managed bones", 0, provider.GetBones(renderer).Length);
            Check.That("A disposed host holds no managed mesh", provider.GetSharedMesh(renderer) == null);

            // The teardown of a component whose host is gone must not throw.
            provider.Destroy(renderer);

            UnityEngine.Object.Destroy(root);
        }

        private static void PublicGettersAnswerTheLiveRenderer()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject root = new GameObject("PublicGetterSkinRoot");
                GameObject boneA = new GameObject("PublicGetterBoneA");
                GameObject boneB = new GameObject("PublicGetterBoneB");
                try
                {
                    SkinnedMeshRenderer renderer = root.AddComponent<SkinnedMeshRenderer>();

                    Check.That("The skinned mesh renderer is a behaviour", renderer is Behaviour);

                    Mesh mesh = new Mesh();
                    mesh.vertices = new[]
                    {
                        new Vector3(0f, 0f, 0f),
                        new Vector3(1f, 0f, 0f),
                        new Vector3(0f, 1f, 0f),
                    };
                    mesh.normals = new[]
                    {
                        new Vector3(0f, 0f, 1f),
                        new Vector3(0f, 0f, 1f),
                        new Vector3(0f, 0f, 1f),
                    };
                    mesh.triangles = new[] { 0, 1, 2 };

                    renderer.sharedMesh = mesh;
                    renderer.rootBone = boneA.transform;
                    renderer.bones = new[] { boneA.transform, boneB.transform };
                    renderer.updateWhenOffscreen = true;
                    renderer.SetBlendShapeWeight(0, 42.5f);

                    Check.That("The public getter answers the shared mesh", ReferenceEquals(renderer.sharedMesh, mesh));
                    Check.That("The public getter answers the root bone", ReferenceEquals(renderer.rootBone, boneA.transform));
                    Check.Equal("The public getter answers the bone count", 2, renderer.bones.Length);
                    Check.That("The public getter answers the first bone", ReferenceEquals(renderer.bones[0], boneA.transform));
                    Check.That("The public getter answers the second bone", ReferenceEquals(renderer.bones[1], boneB.transform));
                    Check.Equal("The public getter answers the offscreen flag", true, renderer.updateWhenOffscreen);
                    Check.Equal("The public getter answers the blend shape weight", 42.5f, renderer.GetBlendShapeWeight(0));
                }
                finally
                {
                    UnityEngine.Object.Destroy(root);
                    UnityEngine.Object.Destroy(boneA);
                    UnityEngine.Object.Destroy(boneB);
                }
            }
        }

        private static void NegativeBlendShapeIndexThrows()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject root = new GameObject("NegativeIndexSkinRoot");
                try
                {
                    SkinnedMeshRenderer renderer = root.AddComponent<SkinnedMeshRenderer>();

                    bool readThrew = false;
                    try
                    {
                        renderer.GetBlendShapeWeight(-1);
                    }
                    catch (ArgumentOutOfRangeException)
                    {
                        readThrew = true;
                    }

                    Check.That("A negative blend shape index throws on read", readThrew);

                    bool writeThrew = false;
                    try
                    {
                        renderer.SetBlendShapeWeight(-1, 1f);
                    }
                    catch (ArgumentOutOfRangeException)
                    {
                        writeThrew = true;
                    }

                    Check.That("A negative blend shape index throws on write", writeThrew);
                }
                finally
                {
                    UnityEngine.Object.Destroy(root);
                }
            }
        }

        private static void ClearingTheSkinningStateEmptiesTheGetters()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject root = new GameObject("ClearedSkinRoot");
                GameObject bone = new GameObject("ClearedSkinBone");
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
                    mesh.normals = new[]
                    {
                        new Vector3(0f, 0f, 1f),
                        new Vector3(0f, 0f, 1f),
                        new Vector3(0f, 0f, 1f),
                    };
                    mesh.triangles = new[] { 0, 1, 2 };

                    renderer.sharedMesh = mesh;
                    renderer.rootBone = bone.transform;
                    renderer.bones = new[] { bone.transform };

                    renderer.sharedMesh = null;
                    renderer.rootBone = null;
                    renderer.bones = null!;

                    Check.That("The cleared renderer draws no mesh", renderer.sharedMesh == null);
                    Check.That("The cleared renderer has no root bone", renderer.rootBone == null);
                    Check.Equal("The cleared renderer has no bones", 0, renderer.bones.Length);
                }
                finally
                {
                    UnityEngine.Object.Destroy(root);
                    UnityEngine.Object.Destroy(bone);
                }
            }
        }

        private static void ANullProviderAnswersTheDefaults()
        {
            using (BridgeHost host = new BridgeHost())
            {
                ISkinnedMeshRendererProvider? provider = SkinnedMeshRenderer.Provider;
                if (provider == null)
                {
                    throw new InvalidOperationException("The skinned mesh renderer provider is missing.");
                }

                GameObject root = new GameObject("NullProviderSkinRoot");
                try
                {
                    SkinnedMeshRenderer renderer = root.AddComponent<SkinnedMeshRenderer>();

                    SkinnedMeshRenderer.Provider = null;
                    try
                    {
                        Check.That("A renderer without a provider draws no mesh", renderer.sharedMesh == null);
                        Check.That("A renderer without a provider has no root bone", renderer.rootBone == null);
                        Check.Equal("A renderer without a provider has no bones", 0, renderer.bones.Length);
                        Check.Equal("A renderer without a provider is not updated offscreen", false, renderer.updateWhenOffscreen);
                        Check.Equal("A renderer without a provider has no blend shape weight", 0f, renderer.GetBlendShapeWeight(0));
                    }
                    finally
                    {
                        SkinnedMeshRenderer.Provider = provider;
                    }
                }
                finally
                {
                    UnityEngine.Object.Destroy(root);
                }
            }
        }

        private static void ANativelyCreatedMeshIsReadable()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject root = new GameObject("NativeSkinRoot");
                GameObject bone = new GameObject("NativeSkinBone");
                try
                {
                    SkinnedMeshRenderer renderer = root.AddComponent<SkinnedMeshRenderer>();

                    ulong runtime = host.Handle;
                    ulong entity = root.NativeEntityId;

                    // The runtime holds the skinned mesh before any managed setter runs.
                    Check.That(
                        "The runtime creates the skinned mesh",
                        RuntimeInterop.unitas_runtime_skinned_mesh_create(runtime, entity) != 0UL);
                    Check.Equal(
                        "The runtime keeps the blend shape weight",
                        0,
                        RuntimeInterop.unitas_runtime_skinned_mesh_set_blend_shape_weight(runtime, entity, 0, 42.5f));
                    Check.Equal(
                        "The runtime keeps the offscreen flag",
                        0,
                        RuntimeInterop.unitas_runtime_skinned_mesh_set_update_when_offscreen(runtime, entity, 1));
                    Check.Equal(
                        "The runtime keeps the root bone",
                        0,
                        RuntimeInterop.unitas_runtime_skinned_mesh_set_root_bone(runtime, entity, bone.NativeEntityId));

                    Check.Equal("The public getter reads the native blend shape weight", 42.5f, renderer.GetBlendShapeWeight(0));
                    Check.Equal("The public getter reads the native offscreen flag", true, renderer.updateWhenOffscreen);
                    Check.That("The public getter reads the native root bone", ReferenceEquals(renderer.rootBone, bone.transform));
                }
                finally
                {
                    UnityEngine.Object.Destroy(root);
                    UnityEngine.Object.Destroy(bone);
                }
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
