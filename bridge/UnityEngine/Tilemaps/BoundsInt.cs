using System;
using System.Globalization;

namespace UnityEngine
{
    [Serializable]
    public struct BoundsInt : IEquatable<BoundsInt>
    {
        private Vector3Int _position;
        private Vector3Int _size;

        public BoundsInt(Vector3Int position, Vector3Int size)
        {
            _position = position;
            _size = size;
        }

        public Vector3Int position
        {
            get => _position;
            set => _position = value;
        }

        public Vector3Int size
        {
            get => _size;
            set => _size = value;
        }

        public Vector3Int min => new Vector3Int(
            Mathf.Min(_position.x, _position.x + _size.x),
            Mathf.Min(_position.y, _position.y + _size.y),
            Mathf.Min(_position.z, _position.z + _size.z));

        public Vector3Int max => new Vector3Int(
            Mathf.Max(_position.x, _position.x + _size.x),
            Mathf.Max(_position.y, _position.y + _size.y),
            Mathf.Max(_position.z, _position.z + _size.z));

        public static bool operator ==(BoundsInt lhs, BoundsInt rhs) => lhs.Equals(rhs);

        public static bool operator !=(BoundsInt lhs, BoundsInt rhs) => !(lhs == rhs);

        public bool Equals(BoundsInt other) => _position.Equals(other._position) && _size.Equals(other._size);

        public override bool Equals(object? obj) => obj is BoundsInt other && Equals(other);

        public override int GetHashCode() => HashCode.Combine(_position, _size);

        public override string ToString() => string.Format(
            CultureInfo.InvariantCulture,
            "Position: {0}, Size: {1}",
            _position,
            _size);
    }
}
