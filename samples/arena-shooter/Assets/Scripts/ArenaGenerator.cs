using System.Collections.Generic;
using System.Globalization;
using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// Builds the arena the run plays in: a hexagonal floor of one mesh with
    /// thirty-two bit indices, the pillars and cover walls that cover it and
    /// the boundary wall that keeps the fight inside.
    /// </summary>
    /// <remarks>
    /// The seed drives every draw, so the same seed builds the same layout,
    /// the same vertex data and the same spawn points. The layout hash covers
    /// both, and the wave content reads the spawn points in the order the
    /// seed lays them out.
    /// </remarks>
    public class ArenaGenerator : MonoBehaviour
    {
        /// <summary>The radius of the arena floor in metres.</summary>
        public const float DefaultRadius = 28f;

        /// <summary>The circumradius of one floor cell in metres.</summary>
        public const float FloorCellRadius = 0.25f;

        /// <summary>The number of spawn points the arena offers.</summary>
        public const int SpawnPointCount = 24;

        /// <summary>The number of vertices the floor mesh has to beat.</summary>
        public const int VertexCountLimit = 65535;

        private const float PillarRadius = 0.6f;
        private const float PillarHeight = 3f;
        private const float CoverWallLength = 6f;
        private const float CoverWallHeight = 2f;
        private const float CoverWallDepth = 0.4f;
        private const float BoundaryWallHeight = 3f;
        private const float BoundaryWallThickness = 0.6f;
        private const int BoundaryWallSegments = 24;
        private const float SpawnRadiusFactor = 0.86f;

        /// <summary>The seed the arena was built from.</summary>
        public int seed = 1234;

        /// <summary>The radius of the arena floor in metres.</summary>
        public float arenaRadius = DefaultRadius;

        /// <summary>The number of pillars the arena holds.</summary>
        public int pillarCount = 8;

        /// <summary>The number of cover walls the arena holds.</summary>
        public int coverWallCount = 4;

        /// <summary>The name of the floor object the generator creates.</summary>
        public string floorName = "ArenaFloor";

        /// <summary>The name prefix of the wall objects the generator creates.</summary>
        public string wallNamePrefix = "ArenaWall";

        private int _seed;
        private string _layoutHash = string.Empty;
        private int _vertexCount;
        private readonly Vector3[] _spawnPoints = new Vector3[SpawnPointCount];

        /// <summary>The seed the arena was built from.</summary>
        public int Seed
        {
            get { return _seed; }
        }

        /// <summary>The hash of the generated layout.</summary>
        public string LayoutHash
        {
            get { return _layoutHash; }
        }

        /// <summary>The number of vertices the floor mesh holds.</summary>
        public int VertexCount
        {
            get { return _vertexCount; }
        }

        /// <summary>The spawn points the wave content picks from.</summary>
        public Vector3[] SpawnPoints
        {
            get { return _spawnPoints; }
        }

        /// <summary>The radius of the arena floor in metres.</summary>
        public float Radius
        {
            get { return arenaRadius; }
        }

        private new void Awake()
        {
            Generate(seed);
        }

        /// <summary>
        /// Builds the arena from a seed and reports the layout it built.
        /// </summary>
        public void Generate(int newSeed)
        {
            _seed = newSeed;

            Random.State saved = Random.state;
            Random.InitState(newSeed);

            List<Vector3> floorVertices = new List<Vector3>();
            List<Vector2> floorUvs = new List<Vector2>();
            List<int> floorIndices = new List<int>();
            BuildFloor(floorVertices, floorUvs, floorIndices);
            BuildSpawnPoints();
            BuildWalls();

            _vertexCount = floorVertices.Count;
            _layoutHash = ComputeHash(floorVertices, _spawnPoints);

            Random.state = saved;

            ApplyFloorMesh(floorVertices, floorUvs, floorIndices);

            Debug.Log($"Arena generated: seed {_seed}, layout hash {_layoutHash}, vertices {_vertexCount}, spawns {_spawnPoints.Length}");
            if (_vertexCount > VertexCountLimit)
            {
                Debug.Log("Arena vertex count above 65535");
            }
        }

        /// <summary>
        /// Builds the arena again and reports whether the layout repeated.
        /// </summary>
        public void Regenerate(int newSeed)
        {
            int previousSeed = _seed;
            string previousHash = _layoutHash;

            Generate(newSeed);

            if (newSeed == previousSeed && _layoutHash != previousHash)
            {
                Debug.Log("Arena layout unstable");
                return;
            }

            if (newSeed == previousSeed)
            {
                Debug.Log($"Arena layout stable: seed {_seed}");
                return;
            }

            Debug.Log($"Arena layout differs: seed {_seed}");
        }

        /// <summary>True while a point lies inside the arena.</summary>
        public bool Contains(Vector3 point)
        {
            float x = point.x;
            float z = point.z;
            return x * x + z * z <= arenaRadius * arenaRadius;
        }

        /// <summary>
        /// Lays the floor out as a hexagonal grid of small cells. Every cell is
        /// a fan of six triangles around its centre, so the mesh holds more
        /// than sixty-five thousand vertices and needs thirty-two bit indices.
        /// </summary>
        private void BuildFloor(List<Vector3> vertices, List<Vector2> uvs, List<int> indices)
        {
            float cell = FloorCellRadius;
            float stepX = cell * 1.5f;
            float stepZ = cell * Mathf.Sqrt(3f);
            int ringLimit = Mathf.CeilToInt(arenaRadius / cell) + 1;

            for (int q = -ringLimit; q <= ringLimit; q++)
            {
                for (int r = -ringLimit; r <= ringLimit; r++)
                {
                    float centerX = stepX * q;
                    float centerZ = stepZ * (r + q * 0.5f);
                    if (centerX * centerX + centerZ * centerZ > arenaRadius * arenaRadius)
                    {
                        continue;
                    }

                    AppendCell(vertices, uvs, indices, centerX, centerZ, cell);
                }
            }
        }

        /// <summary>Appends one hexagonal cell to the floor mesh.</summary>
        private static void AppendCell(List<Vector3> vertices, List<Vector2> uvs, List<int> indices, float centerX, float centerZ, float cell)
        {
            int baseIndex = vertices.Count;
            float uvScale = 1f / (cell * 2f);

            vertices.Add(new Vector3(centerX, 0f, centerZ));
            uvs.Add(new Vector2(centerX * uvScale, centerZ * uvScale));

            for (int corner = 0; corner < 6; corner++)
            {
                float angle = corner * Mathf.PI / 3f;
                float x = centerX + Mathf.Cos(angle) * cell;
                float z = centerZ + Mathf.Sin(angle) * cell;
                vertices.Add(new Vector3(x, 0f, z));
                uvs.Add(new Vector2(x * uvScale, z * uvScale));
            }

            for (int corner = 0; corner < 6; corner++)
            {
                indices.Add(baseIndex);
                indices.Add(baseIndex + 1 + corner);
                indices.Add(baseIndex + 1 + ((corner + 1) % 6));
            }
        }

        /// <summary>
        /// Places the spawn points around the arena. The seed decides their
        /// angle and their distance, so the same seed offers the same points.
        /// </summary>
        private void BuildSpawnPoints()
        {
            float radius = arenaRadius * SpawnRadiusFactor;
            for (int index = 0; index < _spawnPoints.Length; index++)
            {
                float angle = index * Mathf.PI * 2f / _spawnPoints.Length + Random.Range(-0.12f, 0.12f);
                float distance = radius * Random.Range(0.92f, 1f);
                _spawnPoints[index] = new Vector3(Mathf.Cos(angle) * distance, 0f, Mathf.Sin(angle) * distance);
            }
        }

        /// <summary>
        /// Builds the pillars, the cover walls and the boundary wall, and gives
        /// every one of them a mesh collider that holds the drone in.
        /// </summary>
        private void BuildWalls()
        {
            for (int index = 0; index < pillarCount; index++)
            {
                float angle = Random.Range(0f, Mathf.PI * 2f);
                float distance = Random.Range(arenaRadius * 0.25f, arenaRadius * 0.7f);
                Vector3 position = new Vector3(Mathf.Cos(angle) * distance, PillarHeight * 0.5f, Mathf.Sin(angle) * distance);
                CreateBox(wallNamePrefix + "Pillar" + index.ToString(CultureInfo.InvariantCulture), position, PillarRadius * 2f, PillarHeight, PillarRadius * 2f);
            }

            for (int index = 0; index < coverWallCount; index++)
            {
                float angle = Random.Range(0f, Mathf.PI * 2f);
                float distance = Random.Range(arenaRadius * 0.2f, arenaRadius * 0.65f);
                Vector3 position = new Vector3(Mathf.Cos(angle) * distance, CoverWallHeight * 0.5f, Mathf.Sin(angle) * distance);
                GameObject wall = CreateBox(wallNamePrefix + "Cover" + index.ToString(CultureInfo.InvariantCulture), position, CoverWallLength, CoverWallHeight, CoverWallDepth);
                wall.transform.rotation = Quaternion.Euler(0f, Random.Range(0f, 180f), 0f);
            }

            BuildBoundaryWall();
        }

        /// <summary>
        /// Builds the boundary wall as a ring of boxes around the arena, so a
        /// shot that leaves the floor meets a collider.
        /// </summary>
        private void BuildBoundaryWall()
        {
            float radius = arenaRadius;
            float segment = radius * Mathf.PI * 2f / BoundaryWallSegments;
            for (int index = 0; index < BoundaryWallSegments; index++)
            {
                float angle = index * Mathf.PI * 2f / BoundaryWallSegments;
                float distance = radius + BoundaryWallThickness * 0.5f;
                Vector3 position = new Vector3(Mathf.Cos(angle) * distance, BoundaryWallHeight * 0.5f, Mathf.Sin(angle) * distance);
                GameObject wall = CreateBox(wallNamePrefix + "Boundary" + index.ToString(CultureInfo.InvariantCulture), position, segment + BoundaryWallThickness, BoundaryWallHeight, BoundaryWallThickness);
                wall.transform.rotation = Quaternion.Euler(0f, -angle * Mathf.Rad2Deg, 0f);
            }
        }

        /// <summary>
        /// Creates one wall object with the mesh and the collider that hold it.
        /// </summary>
        private GameObject CreateBox(string name, Vector3 position, float sizeX, float sizeY, float sizeZ)
        {
            GameObject wall = new GameObject(name);
            wall.transform.position = position;
            wall.layer = 7;

            Mesh mesh = BuildBoxMesh(sizeX, sizeY, sizeZ);
            MeshFilter filter = wall.AddComponent<MeshFilter>();
            filter.sharedMesh = mesh;
            MeshCollider collider = wall.AddComponent<MeshCollider>();
            collider.sharedMesh = mesh;

            return wall;
        }

        /// <summary>Builds the mesh of a box that is one unit wide at its centre.</summary>
        private static Mesh BuildBoxMesh(float sizeX, float sizeY, float sizeZ)
        {
            float halfX = sizeX * 0.5f;
            float halfY = sizeY * 0.5f;
            float halfZ = sizeZ * 0.5f;

            Vector3[] vertices =
            {
                new Vector3(-halfX, -halfY, -halfZ),
                new Vector3(halfX, -halfY, -halfZ),
                new Vector3(halfX, halfY, -halfZ),
                new Vector3(-halfX, halfY, -halfZ),
                new Vector3(-halfX, -halfY, halfZ),
                new Vector3(halfX, -halfY, halfZ),
                new Vector3(halfX, halfY, halfZ),
                new Vector3(-halfX, halfY, halfZ),
            };

            Vector3[] normals =
            {
                new Vector3(0f, 0f, -1f),
                new Vector3(0f, 0f, 1f),
                new Vector3(0f, -1f, 0f),
                new Vector3(0f, 1f, 0f),
                new Vector3(-1f, 0f, 0f),
                new Vector3(1f, 0f, 0f),
            };

            int[] indices =
            {
                0, 1, 2, 0, 2, 3,
                5, 4, 7, 5, 7, 6,
                4, 0, 3, 4, 3, 7,
                1, 5, 6, 1, 6, 2,
                3, 2, 6, 3, 6, 7,
                4, 5, 1, 4, 1, 0,
            };

            Mesh mesh = new Mesh();
            mesh.indexFormat = IndexFormat.UInt32;
            mesh.SetVertices(vertices);
            mesh.SetNormals(normals);
            mesh.SetIndices(indices, MeshTopology.Triangles);
            return mesh;
        }

        /// <summary>Publishes the floor mesh on the floor object of the arena.</summary>
        private void ApplyFloorMesh(List<Vector3> vertices, List<Vector2> uvs, List<int> indices)
        {
            GameObject floor = GameObject.Find(floorName);
            if (floor == null)
            {
                floor = new GameObject(floorName);
                floor.transform.SetParent(transform);
            }

            Mesh mesh = new Mesh();
            mesh.indexFormat = IndexFormat.UInt32;
            mesh.SetVertices(vertices.ToArray());
            mesh.SetNormals(BuildUpNormals(vertices.Count));
            mesh.SetUVs(uvs.ToArray());
            mesh.SetIndices(indices.ToArray(), MeshTopology.Triangles);

            MeshFilter filter = floor.GetComponent<MeshFilter>();
            if (filter == null)
            {
                filter = floor.AddComponent<MeshFilter>();
            }

            filter.sharedMesh = mesh;
        }

        /// <summary>Builds the upward normals the flat floor needs.</summary>
        private Vector3[] BuildUpNormals(int count)
        {
            Vector3[] normals = new Vector3[count];
            for (int index = 0; index < count; index++)
            {
                normals[index] = Vector3.up;
            }

            return normals;
        }

        /// <summary>
        /// Hashes the generated vertex data and the spawn points, so two
        /// layouts can be compared without keeping the meshes around.
        /// </summary>
        private static string ComputeHash(List<Vector3> vertices, Vector3[] spawnPoints)
        {
            ulong hash = 14695981039346656037UL;
            for (int index = 0; index < vertices.Count; index++)
            {
                Vector3 vertex = vertices[index];
                hash = Mix(hash, (ulong)(long)Mathf.RoundToInt(vertex.x * 1000f));
                hash = Mix(hash, (ulong)(long)Mathf.RoundToInt(vertex.y * 1000f));
                hash = Mix(hash, (ulong)(long)Mathf.RoundToInt(vertex.z * 1000f));
            }

            for (int index = 0; index < spawnPoints.Length; index++)
            {
                Vector3 point = spawnPoints[index];
                hash = Mix(hash, (ulong)(long)Mathf.RoundToInt(point.x * 1000f));
                hash = Mix(hash, (ulong)(long)Mathf.RoundToInt(point.z * 1000f));
            }

            return hash.ToString("x16", CultureInfo.InvariantCulture);
        }

        /// <summary>Folds one value into the layout hash.</summary>
        private static ulong Mix(ulong hash, ulong value)
        {
            hash ^= value;
            return hash * 1099511628211UL;
        }
    }
}
