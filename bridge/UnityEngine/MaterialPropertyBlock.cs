namespace UnityEngine
{
    public sealed class MaterialPropertyBlock
    {
        private bool _hasColor;
        private Color _color;

        public void SetColor(string name, Color value)
        {
            _ = name;
            _hasColor = true;
            _color = value;
        }

        public void SetColor(int nameID, Color value)
        {
            _ = nameID;
            _hasColor = true;
            _color = value;
        }

        public Color GetColor(string name)
        {
            _ = name;
            return _hasColor ? _color : Color.clear;
        }

        public Color GetColor(int nameID)
        {
            _ = nameID;
            return _hasColor ? _color : Color.clear;
        }

        public void Clear()
        {
            _hasColor = false;
            _color = Color.clear;
        }

        internal bool TryGetColor(out Color color)
        {
            color = _color;
            return _hasColor;
        }

        internal void CopyFrom(MaterialPropertyBlock? source)
        {
            if (source == null || !source._hasColor)
            {
                Clear();
                return;
            }

            _hasColor = true;
            _color = source._color;
        }

        internal void CopyColorTo(MaterialPropertyBlock destination)
        {
            if (!_hasColor)
            {
                destination.Clear();
                return;
            }

            destination._hasColor = true;
            destination._color = _color;
        }
    }
}
