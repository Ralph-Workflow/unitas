namespace UnityEngine.Tilemaps
{
    public class Tile : TileBase
    {
        private string _sprite = string.Empty;

        public string sprite
        {
            get => _sprite;
            set => _sprite = value ?? string.Empty;
        }
    }
}
