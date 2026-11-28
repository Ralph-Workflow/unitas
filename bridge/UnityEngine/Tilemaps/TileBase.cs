namespace UnityEngine.Tilemaps
{
    public class TileBase : ScriptableObject
    {
        private static ulong s_nextTileId = 1UL;

        private readonly ulong _tileId = NextTileId();

        public ulong TileId => _tileId;

        private static ulong NextTileId()
        {
            ulong id = s_nextTileId;
            s_nextTileId++;
            return id;
        }
    }
}
