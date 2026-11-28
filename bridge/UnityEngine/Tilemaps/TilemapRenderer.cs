using UnityEngine;

namespace UnityEngine.Tilemaps
{
    public class TilemapRenderer : MonoBehaviour
    {
        public enum Mode
        {
            Chunk = 0,
            Individual = 1,
        }

        private Mode _mode = Mode.Chunk;
        private int _sortingLayerId;
        private string _sortingLayerName = string.Empty;
        private int _sortingOrder;

        public Mode mode
        {
            get => _mode;
            set
            {
                _mode = value;
                PushSettings();
            }
        }

        public int sortingLayerID
        {
            get => _sortingLayerId;
            set
            {
                _sortingLayerId = value;
                PushSettings();
            }
        }

        public string sortingLayerName
        {
            get => _sortingLayerName;
            set => _sortingLayerName = value ?? string.Empty;
        }

        public int sortingOrder
        {
            get => _sortingOrder;
            set
            {
                _sortingOrder = value;
                PushSettings();
            }
        }

        public override void OnEnable()
        {
            base.OnEnable();
            PushSettings();
        }

        private void PushSettings()
        {
            ITilemapProvider? provider = Tilemap.Provider;
            if (provider == null)
            {
                return;
            }

            Tilemap? tilemap = OwnerOrNull?.GetComponent<Tilemap>();
            if (tilemap == null)
            {
                return;
            }

            ulong handle = tilemap.NativeTilemapHandle;
            if (handle == 0UL)
            {
                return;
            }

            provider.SetTilemapMode(handle, _mode);
            provider.SetTilemapSortingLayer(handle, _sortingLayerId);
            provider.SetTilemapSortingOrder(handle, _sortingOrder);
        }
    }
}
