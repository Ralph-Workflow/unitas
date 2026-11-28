using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using UnityEngine;
using UnityEngine.Tilemaps;

namespace Unitas.Bridge.Tests
{
    public sealed class FakeTilemapProvider : ITilemapProvider
    {
        private readonly Dictionary<Vector3Int, TileBase> _tiles = new Dictionary<Vector3Int, TileBase>();

        public int CreateCount { get; private set; }

        public int DestroyCount { get; private set; }

        public int ClearCount { get; private set; }

        public int SetCount { get; private set; }

        public int ModePushCount { get; private set; }

        public TilemapRenderer.Mode LastMode { get; private set; }

        public int LastSortingLayer { get; private set; }

        public int LastSortingOrder { get; private set; }

        public ulong CreatedHandle { get; private set; } = 17UL;

        public ulong CreateTilemap(ulong entityId)
        {
            CreateCount++;
            return CreatedHandle;
        }

        public void DestroyTilemap(ulong tilemapHandle)
        {
            DestroyCount++;
        }

        public void SetTilemapMode(ulong tilemapHandle, TilemapRenderer.Mode mode)
        {
            ModePushCount++;
            LastMode = mode;
        }

        public void SetTilemapSortingLayer(ulong tilemapHandle, int sortingLayerId)
        {
            LastSortingLayer = sortingLayerId;
        }

        public void SetTilemapSortingOrder(ulong tilemapHandle, int sortingOrder)
        {
            LastSortingOrder = sortingOrder;
        }

        public BoundsInt GetTilemapCellBounds(ulong tilemapHandle)
        {
            if (_tiles.Count == 0)
            {
                return default;
            }

            Vector3Int min = new Vector3Int(int.MaxValue, int.MaxValue, int.MaxValue);
            Vector3Int max = new Vector3Int(int.MinValue, int.MinValue, int.MinValue);
            foreach (Vector3Int position in _tiles.Keys)
            {
                min = new Vector3Int(
                    Math.Min(min.x, position.x),
                    Math.Min(min.y, position.y),
                    Math.Min(min.z, position.z));
                max = new Vector3Int(
                    Math.Max(max.x, position.x),
                    Math.Max(max.y, position.y),
                    Math.Max(max.z, position.z));
            }

            return new BoundsInt(min, new Vector3Int(max.x - min.x, max.y - min.y, max.z - min.z));
        }

        public TileBase? GetTilemapTile(ulong tilemapHandle, Vector3Int position)
        {
            return _tiles.TryGetValue(position, out TileBase? tile) ? tile : null;
        }

        public void SetTilemapTile(ulong tilemapHandle, Vector3Int position, TileBase tile)
        {
            SetCount++;
            _tiles[position] = tile;
        }

        public void RemoveTilemapTile(ulong tilemapHandle, Vector3Int position)
        {
            _tiles.Remove(position);
        }

        public void ClearTilemapTiles(ulong tilemapHandle)
        {
            ClearCount++;
            _tiles.Clear();
        }
    }

    public static class TilemapTests
    {
        [ModuleInitializer]
        internal static void RegisterWithRunner()
        {
            Run();
        }

        public static void Run()
        {
            try
            {
                RunChecks();
            }
            catch (Exception error)
            {
                Check.That("Tilemap checks ran without an unexpected failure: " + error.Message, false);
            }
        }

        private static void RunChecks()
        {
            GameObject host = new GameObject("TilemapHost");
            FakeTilemapProvider provider = new FakeTilemapProvider();
            Tilemap.Provider = provider;
            try
            {
                Tilemap tilemap = host.AddComponent<Tilemap>()!;
                Check.That("Tilemap component attaches to its game object", ReferenceEquals(tilemap.gameObject, host));

                Vector3Int first = new Vector3Int(1, 2, 0);
                Vector3Int second = new Vector3Int(-3, 4, 0);
                Tile ground = ScriptableObject.CreateInstance<Tile>();
                ground.sprite = "Assets/Tiles/ground.png";
                Tile water = ScriptableObject.CreateInstance<Tile>();
                water.sprite = "Assets/Tiles/water.png";

                tilemap.SetTile(first, ground);
                Check.Equal("Tilemap creates one native tilemap", 1, provider.CreateCount);
                Check.That("GetTile returns the tile that was set", ReferenceEquals(tilemap.GetTile(first), ground));
                Check.That("GetTile returns null for an empty cell", tilemap.GetTile(second) == null);

                tilemap.SetTile(second, water);
                BoundsInt bounds = tilemap.cellBounds;
                Check.Equal("cellBounds covers the smallest filled cell", -3, bounds.min.x);
                Check.Equal("cellBounds covers the largest filled cell", 1, bounds.max.x);
                Check.Equal("cellBounds spans the filled cells", 4, bounds.size.x);
                Check.Equal("cellBounds spans the filled rows", 2, bounds.size.y);

                int setCountBeforeRefresh = provider.SetCount;
                tilemap.RefreshTile(first);
                Check.Equal("RefreshTile re-pushes the cell", setCountBeforeRefresh + 1, provider.SetCount);
                Check.That("RefreshTile keeps the tile", ReferenceEquals(tilemap.GetTile(first), ground));

                tilemap.RemoveTile(first);
                Check.That("RemoveTile clears the cell", tilemap.GetTile(first) == null);
                Check.That("RemoveTile leaves the other cell", ReferenceEquals(tilemap.GetTile(second), water));

                tilemap.ClearAllTiles();
                Check.Equal("ClearAllTiles reaches the provider", 1, provider.ClearCount);
                Check.That("ClearAllTiles clears every cell", tilemap.GetTile(second) == null);

                TilemapRenderer renderer = host.AddComponent<TilemapRenderer>()!;
                Check.That("TilemapRenderer component attaches to its game object", ReferenceEquals(renderer.gameObject, host));
                Check.Equal("TilemapRenderer sorts in chunk mode by default", (int)TilemapRenderer.Mode.Chunk, (int)renderer.mode);
                Check.Equal("TilemapRenderer has no sorting layer by default", 0, renderer.sortingLayerID);
                Check.Equal("TilemapRenderer has no sorting order by default", 0, renderer.sortingOrder);

                renderer.mode = TilemapRenderer.Mode.Individual;
                Check.Equal("TilemapRenderer pushes the individual mode", (int)TilemapRenderer.Mode.Individual, (int)provider.LastMode);
                Check.That("TilemapRenderer pushes the mode to the provider", provider.ModePushCount > 0);

                renderer.sortingLayerID = 3;
                renderer.sortingOrder = 7;
                renderer.sortingLayerName = "Foreground";
                Check.Equal("TilemapRenderer pushes the sorting layer", 3, provider.LastSortingLayer);
                Check.Equal("TilemapRenderer pushes the sorting order", 7, provider.LastSortingOrder);
                Check.Equal("TilemapRenderer keeps the sorting layer name", "Foreground", renderer.sortingLayerName);

                Tilemap.Provider = null;
                Check.That("A tilemap without a provider has no tile", tilemap.GetTile(first) == null);
            }
            finally
            {
                Tilemap.Provider = null;
                UnityEngine.Object.Destroy(host);
            }
        }
    }
}
