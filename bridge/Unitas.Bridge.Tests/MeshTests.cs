using System;
using System.Collections.Generic;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class MeshTests
    {
        public static void Run()
        {
            TestUvRoundTrip();
            TestIndexFormatDefault();
            TestSixteenBitFormatRefusesALargeMesh();
            TestThirtyTwoBitFormatAcceptsALargeMesh();
            TestOutOfRangeIndexIsRefused();
            TestTopologyIsKept();
            TestProviderReceivesTheUvsAndTheIndexFormat();
        }

        private static void TestUvRoundTrip()
        {
            Mesh mesh = new Mesh();
            Check.Equal("Mesh starts without UVs", 0, mesh.uv.Length);
            mesh.SetUVs(new Vector2[] { new Vector2(0f, 0f), new Vector2(0.25f, 0.5f), new Vector2(1f, 1f) });
            Check.Equal("Mesh keeps the UV count", 3, mesh.uv.Length);
            Check.Equal("Mesh keeps the first UV x", 0f, mesh.uv[0].x);
            Check.Equal("Mesh keeps the first UV y", 0f, mesh.uv[0].y);
            Check.Equal("Mesh keeps the second UV x", 0.25f, mesh.uv[1].x);
            Check.Equal("Mesh keeps the second UV y", 0.5f, mesh.uv[1].y);
            Check.Equal("Mesh keeps the last UV x", 1f, mesh.uv[2].x);
            Check.Equal("Mesh keeps the last UV y", 1f, mesh.uv[2].y);
        }

        private static void TestIndexFormatDefault()
        {
            Mesh mesh = new Mesh();
            Check.Equal("Mesh starts with 16-bit indices", (int)IndexFormat.UInt16, (int)mesh.indexFormat);
        }

        private static void TestSixteenBitFormatRefusesALargeMesh()
        {
            LogRecorder.Clear();
            Mesh mesh = new Mesh();
            mesh.name = "SixteenBitMesh";
            mesh.SetVertices(new Vector3[65536]);
            Check.Equal("Mesh keeps its vertices when the 16-bit format refuses them", 0, mesh.vertices.Length);
            IReadOnlyList<LogEntry> errors = LogRecorder.OfSeverity(LogSeverity.Error);
            Check.Equal("The refusal is logged once", 1, errors.Count);
            Check.That("The refusal names the mesh", errors[0].Message.Contains("SixteenBitMesh", StringComparison.Ordinal));
        }

        private static void TestThirtyTwoBitFormatAcceptsALargeMesh()
        {
            LogRecorder.Clear();
            Mesh mesh = new Mesh();
            mesh.name = "ThirtyTwoBitMesh";
            mesh.indexFormat = IndexFormat.UInt32;
            mesh.SetVertices(new Vector3[65536]);
            Check.Equal("Mesh keeps its vertices with the 32-bit format", 65536, mesh.vertices.Length);
            Check.Equal("Mesh reports the 32-bit format", (int)IndexFormat.UInt32, (int)mesh.indexFormat);
            Check.Equal("The 32-bit format logs no error", 0, LogRecorder.OfSeverity(LogSeverity.Error).Count);
        }

        private static void TestOutOfRangeIndexIsRefused()
        {
            LogRecorder.Clear();
            Mesh mesh = new Mesh();
            mesh.name = "IndexedMesh";
            mesh.SetVertices(new Vector3[] { Vector3.zero, Vector3.up, Vector3.right });
            mesh.SetIndices(new int[] { 0, 1, 5 }, MeshTopology.Triangles);
            Check.Equal("Mesh keeps its indices when an index is out of range", 0, mesh.triangles.Length);
            IReadOnlyList<LogEntry> errors = LogRecorder.OfSeverity(LogSeverity.Error);
            Check.Equal("The refusal is logged once", 1, errors.Count);
            Check.That("The refusal names the mesh", errors[0].Message.Contains("IndexedMesh", StringComparison.Ordinal));
        }

        private static void TestTopologyIsKept()
        {
            Mesh mesh = new Mesh();
            mesh.SetVertices(new Vector3[] { Vector3.zero, Vector3.up, Vector3.right });
            mesh.SetIndices(new int[] { 0, 1 }, MeshTopology.Lines);
            Check.Equal("Mesh keeps the line topology", (int)MeshTopology.Lines, (int)mesh.topology);
            Check.Equal("Mesh reads no triangles from a line topology", 0, mesh.triangles.Length);
        }

        private static void TestProviderReceivesTheUvsAndTheIndexFormat()
        {
            IRenderProvider? savedMesh = Mesh.Provider;
            IRenderProvider? savedFilter = MeshFilter.Provider;
            IRenderProvider? savedRenderer = MeshRenderer.Provider;
            IRenderProvider? savedMaterial = Material.Provider;
            RecordingProvider provider = new RecordingProvider();
            Mesh.Provider = provider;
            MeshFilter.Provider = provider;
            MeshRenderer.Provider = provider;
            Material.Provider = provider;
            try
            {
                GameObject owner = new GameObject("MeshOwner");
                MeshFilter filter = owner.AddComponent<MeshFilter>();
                MeshRenderer renderer = owner.AddComponent<MeshRenderer>();
                renderer.sharedMaterial = new Material();

                Mesh mesh = new Mesh();
                mesh.indexFormat = IndexFormat.UInt32;
                mesh.SetVertices(new Vector3[] { Vector3.zero, Vector3.up, Vector3.right });
                mesh.SetNormals(new Vector3[] { Vector3.forward, Vector3.forward, Vector3.forward });
                mesh.SetUVs(new Vector2[] { new Vector2(0f, 0f), new Vector2(1f, 0f), new Vector2(0f, 1f) });
                mesh.SetIndices(new int[] { 0, 1, 2 }, MeshTopology.Triangles);
                filter.sharedMesh = mesh;

                Check.Equal("The provider receives the mesh once", 1, provider.CreateMeshCalls);
                Check.Equal("The provider receives the vertex count", 3, provider.LastVertices.Length);
                Check.Equal("The provider receives the UV count", 3, provider.LastUvs.Length);
                Check.Equal("The provider receives the first UV x", 1f, provider.LastUvs[1].x);
                Check.Equal("The provider receives the index count", 3, provider.LastTriangles.Length);
                Check.Equal(
                    "The provider receives the index format",
                    (int)IndexFormat.UInt32,
                    (int)provider.LastIndexFormat);
            }
            finally
            {
                Mesh.Provider = savedMesh;
                MeshFilter.Provider = savedFilter;
                MeshRenderer.Provider = savedRenderer;
                Material.Provider = savedMaterial;
            }
        }

        private sealed class RecordingProvider : IRenderProvider
        {
            public int CreateMeshCalls { get; private set; }

            public Vector3[] LastVertices { get; private set; } = Array.Empty<Vector3>();

            public Vector3[] LastNormals { get; private set; } = Array.Empty<Vector3>();

            public int[] LastTriangles { get; private set; } = Array.Empty<int>();

            public Vector2[] LastUvs { get; private set; } = Array.Empty<Vector2>();

            public IndexFormat LastIndexFormat { get; private set; }

            public ulong CreateMesh(Vector3[] vertices, Vector3[] normals, int[] triangles, Vector2[] uvs, IndexFormat indexFormat)
            {
                CreateMeshCalls++;
                LastVertices = vertices;
                LastNormals = normals;
                LastTriangles = triangles;
                LastUvs = uvs;
                LastIndexFormat = indexFormat;
                return 7UL;
            }

            public void DestroyMesh(ulong meshHandle)
            {
            }

            public ulong CreateMaterial()
            {
                return 11UL;
            }

            public void SetMaterialColor(ulong materialHandle, Color color)
            {
            }

            public ulong CreateCamera(ulong entityId)
            {
                return 13UL;
            }

            public void UpdateCamera(ulong cameraHandle, float orthographicSize, float fieldOfView, float nearClipPlane, float farClipPlane, Color backgroundColor, float depth, Rect rect, CameraClearFlags clearFlags, int cullingMask)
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
                return 17UL;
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
                return 19UL;
            }

            public void UpdateLight(ulong lightHandle, LightType kind, Vector3 direction, Color color, float intensity, float range, float spotAngle, float innerSpotAngle)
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
