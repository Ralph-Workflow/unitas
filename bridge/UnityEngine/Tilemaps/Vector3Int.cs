using System;
using System.Globalization;

namespace UnityEngine
{
    [Serializable]
    public struct Vector3Int : IEquatable<Vector3Int>
    {
        public int x;
        public int y;
        public int z;

        public Vector3Int(int x, int y, int z)
        {
            this.x = x;
            this.y = y;
            this.z = z;
        }

        public static Vector3Int zero => new Vector3Int(0, 0, 0);
        public static Vector3Int one => new Vector3Int(1, 1, 1);
        public static Vector3Int up => new Vector3Int(0, 1, 0);
        public static Vector3Int down => new Vector3Int(0, -1, 0);
        public static Vector3Int left => new Vector3Int(-1, 0, 0);
        public static Vector3Int right => new Vector3Int(1, 0, 0);
        public static Vector3Int forward => new Vector3Int(0, 0, 1);
        public static Vector3Int back => new Vector3Int(0, 0, -1);

        public static bool operator ==(Vector3Int lhs, Vector3Int rhs) => lhs.Equals(rhs);

        public static bool operator !=(Vector3Int lhs, Vector3Int rhs) => !(lhs == rhs);

        public bool Equals(Vector3Int other) => x == other.x && y == other.y && z == other.z;

        public override bool Equals(object? obj) => obj is Vector3Int other && Equals(other);

        public override int GetHashCode() => HashCode.Combine(x, y, z);

        public override string ToString() => string.Format(CultureInfo.InvariantCulture, "({0}, {1}, {2})", x, y, z);
    }
}
