using System;
using System.Collections.Generic;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class MeshColliderTests
    {
        public static void Run()
        {
            TestAssigningARuntimeMeshCreatesTheBody();
            TestReassigningTheMeshReplacesTheBody();
            TestInstantiatingAMeshColliderCreatesTheBodyOfTheClone();
        }

        private static void TestAssigningARuntimeMeshCreatesTheBody()
        {
            FakeRenderProvider render = new FakeRenderProvider();
            FakeRuntimeObjectProvider runtime = new FakeRuntimeObjectProvider();
            FakeMeshColliderProvider mesh = new FakeMeshColliderProvider();
            IRenderProvider? savedRender = Mesh.Provider;
            IRuntimeObjectProvider? savedRuntime = RuntimeObjectProvider.Current;
            IMeshColliderProvider? savedMesh = MeshColliderProvider.Provider;
            Mesh.Provider = render;
            RuntimeObjectProvider.Current = runtime;
            MeshColliderProvider.Provider = mesh;
            try
            {
                GameObject wall = new GameObject("MeshWall");
                MeshCollider collider = wall.AddComponent<MeshCollider>();
                Check.That("a mesh collider without a mesh creates no body", mesh.Calls.Count == 0);

                Mesh quad = CreateQuad();
                collider.sharedMesh = quad;

                Check.Equal("assigning a runtime mesh creates one mesh body", 1, mesh.Calls.Count);
                Check.That(
                    "the mesh body carries the entity of its owner",
                    mesh.Calls[0].Entity == wall.NativeEntityId);
                Check.That(
                    "the mesh body carries the runtime mesh handle",
                    mesh.Calls[0].Mesh == quad.NativeMeshHandle);
                Check.That("the mesh body is not convex by default", !mesh.Calls[0].Convex);
                Check.That("the mesh body is not a trigger by default", !mesh.Calls[0].IsTrigger);

                collider.convex = true;

                Check.Equal("changing the convexity replaces the body", 2, mesh.Calls.Count);
                Check.That("the replaced body is convex", mesh.Calls[1].Convex);
                Check.That(
                    "the replaced body carries the same runtime mesh handle",
                    mesh.Calls[1].Mesh == quad.NativeMeshHandle);
            }
            finally
            {
                Mesh.Provider = savedRender;
                RuntimeObjectProvider.Current = savedRuntime;
                MeshColliderProvider.Provider = savedMesh;
            }
        }

        private static void TestReassigningTheMeshReplacesTheBody()
        {
            FakeRenderProvider render = new FakeRenderProvider();
            FakeRuntimeObjectProvider runtime = new FakeRuntimeObjectProvider();
            FakeMeshColliderProvider mesh = new FakeMeshColliderProvider();
            IRenderProvider? savedRender = Mesh.Provider;
            IRuntimeObjectProvider? savedRuntime = RuntimeObjectProvider.Current;
            IMeshColliderProvider? savedMesh = MeshColliderProvider.Provider;
            Mesh.Provider = render;
            RuntimeObjectProvider.Current = runtime;
            MeshColliderProvider.Provider = mesh;
            try
            {
                GameObject wall = new GameObject("MeshWall");
                MeshCollider collider = wall.AddComponent<MeshCollider>();
                Mesh first = CreateQuad();
                collider.sharedMesh = first;
                ulong firstHandle = first.NativeMeshHandle;

                Mesh second = CreateQuad();
                collider.sharedMesh = second;
                ulong secondHandle = second.NativeMeshHandle;

                Check.Equal("reassigning the mesh creates the body again", 2, mesh.Calls.Count);
                Check.That(
                    "the first body carries the first runtime mesh handle",
                    mesh.Calls[0].Mesh == firstHandle);
                Check.That(
                    "the second body carries the second runtime mesh handle",
                    mesh.Calls[1].Mesh == secondHandle);
                Check.That(
                    "the reassigned body keeps the entity of its owner",
                    mesh.Calls[1].Entity == wall.NativeEntityId);
            }
            finally
            {
                Mesh.Provider = savedRender;
                RuntimeObjectProvider.Current = savedRuntime;
                MeshColliderProvider.Provider = savedMesh;
            }
        }

        private static void TestInstantiatingAMeshColliderCreatesTheBodyOfTheClone()
        {
            FakeRenderProvider render = new FakeRenderProvider();
            FakeRuntimeObjectProvider runtime = new FakeRuntimeObjectProvider();
            FakeMeshColliderProvider mesh = new FakeMeshColliderProvider();
            IRenderProvider? savedRender = Mesh.Provider;
            IRuntimeObjectProvider? savedRuntime = RuntimeObjectProvider.Current;
            IMeshColliderProvider? savedMesh = MeshColliderProvider.Provider;
            Mesh.Provider = render;
            RuntimeObjectProvider.Current = runtime;
            MeshColliderProvider.Provider = mesh;
            try
            {
                GameObject original = new GameObject("MeshWall");
                MeshCollider originalCollider = original.AddComponent<MeshCollider>();
                Mesh quad = CreateQuad();
                originalCollider.sharedMesh = quad;

                GameObject clone = UnityEngine.Object.Instantiate(original);

                Check.Equal(
                    "instantiating a mesh collider creates the body of the clone",
                    2,
                    mesh.Calls.Count);
                Check.That(
                    "the cloned body carries the entity of the clone",
                    mesh.Calls[1].Entity == clone.NativeEntityId);
                Check.That(
                    "the cloned body carries the runtime mesh handle of the original",
                    mesh.Calls[1].Mesh == quad.NativeMeshHandle);
            }
            finally
            {
                Mesh.Provider = savedRender;
                RuntimeObjectProvider.Current = savedRuntime;
                MeshColliderProvider.Provider = savedMesh;
            }
        }

        private static Mesh CreateQuad()
        {
            Mesh mesh = new Mesh();
            mesh.SetVertices(new Vector3[]
            {
                new Vector3(-1f, 0f, -1f),
                new Vector3(1f, 0f, -1f),
                new Vector3(1f, 0f, 1f),
                new Vector3(-1f, 0f, 1f),
            });
            mesh.SetNormals(new Vector3[]
            {
                Vector3.up,
                Vector3.up,
                Vector3.up,
                Vector3.up,
            });
            mesh.SetTriangles(new[] { 0, 2, 1, 0, 3, 2 });
            return mesh;
        }

        private sealed class FakeMeshColliderProvider : IMeshColliderProvider
        {
            public List<MeshBodyCall> Calls { get; } = new List<MeshBodyCall>();

            public bool TryCreateMeshBody(ulong entity, ulong meshHandle, bool convex, bool isTrigger)
            {
                Calls.Add(new MeshBodyCall(entity, meshHandle, convex, isTrigger));
                return true;
            }
        }

        private sealed class MeshBodyCall
        {
            public MeshBodyCall(ulong entity, ulong mesh, bool convex, bool isTrigger)
            {
                Entity = entity;
                Mesh = mesh;
                Convex = convex;
                IsTrigger = isTrigger;
            }

            public ulong Entity { get; }

            public ulong Mesh { get; }

            public bool Convex { get; }

            public bool IsTrigger { get; }
        }

        private sealed class FakeRuntimeObjectProvider : IRuntimeObjectProvider
        {
            private ulong _nextEntity = 1001UL;

            public ulong CreateRuntimeObject(string name)
            {
                ulong entity = _nextEntity;
                _nextEntity++;
                return entity;
            }

            public Component? CreateRuntimeScript(ulong entity, Type scriptType)
            {
                return null;
            }

            public bool SetRuntimeTransform(ulong entity, Vector3 position, Quaternion rotation, Vector3 scale)
            {
                return true;
            }

            public bool SetRuntimeParent(ulong child, ulong parent)
            {
                return true;
            }

            public ulong GetRuntimeParent(ulong child)
            {
                return 0UL;
            }

            public bool CreateRuntimeBody(
                ulong entity,
                RuntimeColliderShape shape,
                float radius,
                Vector3 halfExtents,
                float height,
                bool isTrigger)
            {
                return true;
            }

            public bool DestroyRuntimeObject(ulong entity)
            {
                return true;
            }
        }

        private sealed class FakeRenderProvider : IRenderProvider
        {
            private ulong _nextHandle = 100UL;

            public ulong CreateMesh(Vector3[] vertices, Vector3[] normals, int[] triangles, Vector2[] uvs, IndexFormat indexFormat)
            {
                ulong handle = _nextHandle;
                _nextHandle++;
                return handle;
            }

            public void DestroyMesh(ulong meshHandle)
            {
            }

            public ulong CreateMaterial()
            {
                return 1UL;
            }

            public void SetMaterialColor(ulong materialHandle, Color color)
            {
            }

            public ulong CreateCamera(ulong entityId)
            {
                return 1UL;
            }

            public void UpdateCamera(
                ulong cameraHandle,
                float orthographicSize,
                float fieldOfView,
                float nearClipPlane,
                float farClipPlane,
                Color backgroundColor,
                float depth,
                Rect rect,
                CameraClearFlags clearFlags,
                int cullingMask)
            {
            }

            public Vector3 WorldToScreenPoint(ulong cameraHandle, Vector3 worldPoint)
            {
                return Vector3.zero;
            }

            public Ray ScreenPointToRay(ulong cameraHandle, Vector3 screenPoint)
            {
                return default;
            }

            public ulong CreateRenderer(ulong entityId, ulong meshHandle, ulong materialHandle)
            {
                return 1UL;
            }

            public void SetRendererEnabled(ulong rendererHandle, bool enabled)
            {
            }

            public void SetRendererShadowCastingMode(ulong rendererHandle, UnityEngine.Rendering.ShadowCastingMode mode)
            {
            }

            public bool TryGetRendererShadowCastingMode(ulong rendererHandle, out UnityEngine.Rendering.ShadowCastingMode mode)
            {
                mode = UnityEngine.Rendering.ShadowCastingMode.On;
                return false;
            }

            public ulong CreateLight(ulong entityId)
            {
                return 1UL;
            }

            public void UpdateLight(
                ulong lightHandle,
                LightType kind,
                Vector3 direction,
                Color color,
                float intensity,
                float range,
                float spotAngle,
                float innerSpotAngle)
            {
            }

            public byte[] RenderFrame(ulong cameraHandle, uint width, uint height)
            {
                return Array.Empty<byte>();
            }

            public uint[] RenderIdMap(ulong cameraHandle, uint width, uint height)
            {
                return Array.Empty<uint>();
            }
        }
    }
}
