using System;
using UnityEngine;

namespace UnityEngine.Tilemaps
{
    public interface ITilemapProvider
    {
        ulong CreateTilemap(ulong entityId);

        void DestroyTilemap(ulong tilemapHandle);

        void SetTilemapMode(ulong tilemapHandle, TilemapRenderer.Mode mode);

        void SetTilemapSortingLayer(ulong tilemapHandle, int sortingLayerId);

        void SetTilemapSortingOrder(ulong tilemapHandle, int sortingOrder);

        BoundsInt GetTilemapCellBounds(ulong tilemapHandle);

        TileBase? GetTilemapTile(ulong tilemapHandle, Vector3Int position);

        void SetTilemapTile(ulong tilemapHandle, Vector3Int position, TileBase tile);

        void RemoveTilemapTile(ulong tilemapHandle, Vector3Int position);

        void ClearTilemapTiles(ulong tilemapHandle);
    }

    public class Tilemap : MonoBehaviour
    {
        private static ITilemapProvider? s_provider;
        private static Func<ITilemapProvider?>? s_defaultProviderFactory;

        private ulong _nativeTilemapHandle;
        private ulong _nativeEntityId;

        public static ITilemapProvider? Provider
        {
            get => s_provider ?? s_defaultProviderFactory?.Invoke();
            set => s_provider = value;
        }

        public static void RegisterDefaultProviderFactory(Func<ITilemapProvider?>? factory)
        {
            s_defaultProviderFactory = factory;
        }

        public ulong NativeTilemapHandle => EnsureNativeTilemap();

        public BoundsInt cellBounds
        {
            get
            {
                ITilemapProvider? provider = Provider;
                if (provider == null)
                {
                    return default;
                }

                ulong handle = EnsureNativeTilemap();
                if (handle == 0UL)
                {
                    return default;
                }

                return provider.GetTilemapCellBounds(handle);
            }
        }

        public TileBase? GetTile(Vector3Int position)
        {
            ITilemapProvider? provider = Provider;
            if (provider == null)
            {
                return null;
            }

            ulong handle = EnsureNativeTilemap();
            if (handle == 0UL)
            {
                return null;
            }

            return provider.GetTilemapTile(handle, position);
        }

        public void SetTile(Vector3Int position, TileBase tile)
        {
            if (tile == null)
            {
                throw new ArgumentNullException(nameof(tile));
            }

            ITilemapProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            ulong handle = EnsureNativeTilemap();
            if (handle == 0UL)
            {
                return;
            }

            provider.SetTilemapTile(handle, position, tile);
        }

        public void RemoveTile(Vector3Int position)
        {
            ITilemapProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            ulong handle = EnsureNativeTilemap();
            if (handle == 0UL)
            {
                return;
            }

            provider.RemoveTilemapTile(handle, position);
        }

        public void ClearAllTiles()
        {
            ITilemapProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            ulong handle = EnsureNativeTilemap();
            if (handle == 0UL)
            {
                return;
            }

            provider.ClearTilemapTiles(handle);
        }

        public void RefreshTile(Vector3Int position)
        {
            ITilemapProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            ulong handle = EnsureNativeTilemap();
            if (handle == 0UL)
            {
                return;
            }

            TileBase? tile = provider.GetTilemapTile(handle, position);
            if (tile == null)
            {
                provider.RemoveTilemapTile(handle, position);
                return;
            }

            provider.SetTilemapTile(handle, position, tile);
        }

        public override void OnEnable()
        {
            base.OnEnable();
            EnsureNativeTilemap();
        }

        public override void OnDestroy()
        {
            base.OnDestroy();
            ITilemapProvider? provider = Provider;
            if (provider != null && _nativeTilemapHandle != 0UL)
            {
                provider.DestroyTilemap(_nativeTilemapHandle);
            }

            _nativeTilemapHandle = 0UL;
            _nativeEntityId = 0UL;
        }

        private ulong EnsureNativeTilemap()
        {
            GameObject? owner = OwnerOrNull;
            ulong entityId = owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
            if (_nativeTilemapHandle != 0UL && _nativeEntityId == entityId)
            {
                return _nativeTilemapHandle;
            }

            ITilemapProvider? provider = Provider;
            if (provider == null)
            {
                return 0UL;
            }

            if (_nativeTilemapHandle != 0UL)
            {
                provider.DestroyTilemap(_nativeTilemapHandle);
            }

            _nativeEntityId = entityId;
            _nativeTilemapHandle = provider.CreateTilemap(entityId);
            return _nativeTilemapHandle;
        }
    }
}
