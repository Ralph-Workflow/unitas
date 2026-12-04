using System;

namespace UnityEngine
{
    /// The width of the indices a mesh stores. A mesh with more than 65,535
    /// vertices needs the 32-bit format.
    public enum IndexFormat
    {
        UInt16 = 0,
        UInt32 = 1,
    }

    /// The primitive a mesh's index buffer draws.
    public enum MeshTopology
    {
        Triangles = 0,
        Quads = 2,
        Lines = 3,
        LineStrip = 4,
        Points = 5,
    }

    public sealed class Mesh : Object
    {
        private const int MaxUInt16VertexCount = 65535;

        private Vector3[] _vertices = Array.Empty<Vector3>();
        private Vector3[] _normals = Array.Empty<Vector3>();
        private Vector2[] _uvs = Array.Empty<Vector2>();
        private int[] _indices = Array.Empty<int>();
        private MeshTopology _topology = MeshTopology.Triangles;
        private IndexFormat _indexFormat = IndexFormat.UInt16;
        private ulong _nativeMeshHandle;
        public static IRenderProvider? Provider { get; set; }
        public Vector3[] vertices
        {
            get => _vertices;
            set
            {
                Vector3[] values = value ?? Array.Empty<Vector3>();
                if (!AcceptsVertexCount(values.Length))
                {
                    return;
                }

                _vertices = values;
                PushMesh();
            }
        }
        public Vector3[] normals
        {
            get => _normals;
            set
            {
                _normals = value ?? Array.Empty<Vector3>();
                PushMesh();
            }
        }
        /// The UV attribute of the mesh, one UV per vertex.
        public Vector2[] uv
        {
            get => _uvs;
            set
            {
                _uvs = value ?? Array.Empty<Vector2>();
                PushMesh();
            }
        }
        /// The index buffer of the mesh, read as triangles.
        public int[] triangles
        {
            get => _topology == MeshTopology.Triangles ? _indices : Array.Empty<int>();
            set => SetTriangles(value);
        }
        /// The width of the indices the mesh stores.
        public IndexFormat indexFormat
        {
            get => _indexFormat;
            set
            {
                if (value == IndexFormat.UInt16 && _vertices.Length > MaxUInt16VertexCount)
                {
                    Debug.LogError(
                        $"Mesh '{name}' has {_vertices.Length} vertices, which the 16-bit index format cannot address.",
                        this);
                    return;
                }

                _indexFormat = value;
                PushMesh();
            }
        }
        /// The primitive the index buffer draws.
        public MeshTopology topology => _topology;
        public void SetVertices(Vector3[] value)
        {
            vertices = value;
        }
        public void SetNormals(Vector3[] value)
        {
            normals = value;
        }
        public void SetUVs(Vector2[] value)
        {
            uv = value;
        }
        public void SetTriangles(int[] value)
        {
            SetIndices(value, MeshTopology.Triangles);
        }
        /// Sets the index buffer and the primitive it draws.
        public void SetIndices(int[] indices, MeshTopology topology)
        {
            int[] values = indices ?? Array.Empty<int>();
            if (!AcceptsIndices(values))
            {
                return;
            }

            _indices = values;
            _topology = topology;
            PushMesh();
        }
        /// Sets the index buffer of one submesh. The runtime draws one submesh
        /// per mesh, so only submesh zero is accepted.
        public void SetIndices(int[] indices, MeshTopology topology, int submesh)
        {
            if (submesh != 0)
            {
                Debug.LogError(
                    $"Mesh '{name}' cannot hold submesh {submesh}: the runtime draws one submesh per mesh.",
                    this);
                return;
            }

            SetIndices(indices, topology);
        }
        internal ulong NativeMeshHandle => EnsureNativeMesh();
        private ulong EnsureNativeMesh()
        {
            if (_nativeMeshHandle != 0UL)
            {
                return _nativeMeshHandle;
            }
            IRenderProvider? provider = Provider;
            if (provider == null)
            {
                return 0UL;
            }
            _nativeMeshHandle = provider.CreateMesh(
                _vertices,
                _normals,
                _topology == MeshTopology.Triangles ? _indices : Array.Empty<int>(),
                _uvs,
                _indexFormat);
            return _nativeMeshHandle;
        }
        private void PushMesh()
        {
            IRenderProvider? provider = Provider;
            if (provider == null || _nativeMeshHandle == 0UL)
            {
                return;
            }
            provider.DestroyMesh(_nativeMeshHandle);
            _nativeMeshHandle = 0UL;
            EnsureNativeMesh();
        }
        private bool AcceptsVertexCount(int count)
        {
            if (_indexFormat == IndexFormat.UInt16 && count > MaxUInt16VertexCount)
            {
                Debug.LogError(
                    $"Mesh '{name}' has {count} vertices, which the 16-bit index format cannot address. Set indexFormat to IndexFormat.UInt32.",
                    this);
                return false;
            }
            return true;
        }
        private bool AcceptsIndices(int[] indices)
        {
            int vertexCount = _vertices.Length;
            if (vertexCount == 0)
            {
                return true;
            }
            for (int index = 0; index < indices.Length; index++)
            {
                int value = indices[index];
                if (value < 0 || value >= vertexCount)
                {
                    Debug.LogError(
                        $"Mesh '{name}' has index {value} outside its {vertexCount} vertices.",
                        this);
                    return false;
                }
            }
            return true;
        }
    }
}
