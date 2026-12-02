using System.Collections.Generic;
using UnityEngine.Events;

namespace UnityEngine.UI
{
    public class ScrollRect : MonoBehaviour
    {
        public enum MovementType
        {
            Unrestricted = 0,
            Elastic = 1,
            Clamped = 2,
        }

        public sealed class ScrollRectEvent : UnityEvent<Vector2>
        {
            public ScrollRectEvent() : base("ScrollRect", "m_OnValueChanged")
            {
            }
        }

        private ScrollRectEvent? _onValueChanged;
        private bool _horizontal = true;
        private bool _vertical = true;
        private float _scrollSensitivity = 1f;
        private MovementType _movementType = MovementType.Clamped;
        private Component? _content;
        private Component? _viewport;
        private Vector2 _normalizedPosition = new Vector2(0f, 1f);
        private IUiProvider? _syncedProvider;
        private ulong _syncedObjectId;

        public ScrollRect()
        {
            UiScrollRects.Register(this);
        }

        public ScrollRectEvent onValueChanged
        {
            get => _onValueChanged ??= new ScrollRectEvent();
            set => _onValueChanged = value;
        }

        public bool horizontal
        {
            get => _horizontal;
            set
            {
                _horizontal = value;
                PushNativeConfig();
            }
        }

        public bool vertical
        {
            get => _vertical;
            set
            {
                _vertical = value;
                PushNativeConfig();
            }
        }

        public float scrollSensitivity
        {
            get => _scrollSensitivity;
            set
            {
                _scrollSensitivity = value;
                PushNativeConfig();
            }
        }

        public MovementType movementType
        {
            get => _movementType;
            set => _movementType = value;
        }

        public Component? content
        {
            get => _content;
            set
            {
                _content = value;
                PushNativeConfig();
            }
        }

        public Component? viewport
        {
            get => _viewport;
            set
            {
                _viewport = value;
                PushNativeConfig();
            }
        }

        public Vector2 normalizedPosition
        {
            get
            {
                PullNativeNormalizedPosition();
                return _normalizedPosition;
            }
            set => SetNormalizedPosition(value, sendCallback: true);
        }

        public float horizontalNormalizedPosition
        {
            get => normalizedPosition.x;
            set => SetNormalizedPosition(new Vector2(value, normalizedPosition.y), true);
        }

        public float verticalNormalizedPosition
        {
            get => normalizedPosition.y;
            set => SetNormalizedPosition(new Vector2(normalizedPosition.x, value), true);
        }

        public Vector2 velocity => Vector2.zero;

        public ulong NativeObjectId
        {
            get
            {
                GameObject? owner = Owner;
                return owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
            }
        }

        internal GameObject? Owner => OwnerOrNull;

        public void SetNormalizedPositionWithoutNotify(Vector2 position)
        {
            SetNormalizedPosition(position, sendCallback: false);
        }

        public bool HandleNativeScrollPositionChanged(Vector2 position)
        {
            _normalizedPosition = new Vector2(
                Mathf.Clamp01(position.x),
                Mathf.Clamp01(position.y));
            onValueChanged.Invoke(_normalizedPosition);
            return true;
        }

        internal bool SyncNormalizedPositionFromNative(IUiProvider provider)
        {
            ulong objectId = NativeObjectId;
            if (objectId == 0UL)
            {
                return false;
            }

            EnsureNativeSynced(provider);
            if (!provider.TryGetScrollRectNormalizedPosition(objectId, out Vector2 nativePosition))
            {
                return false;
            }

            if (_normalizedPosition == nativePosition)
            {
                return false;
            }

            return HandleNativeScrollPositionChanged(nativePosition);
        }

        internal void EnsureNativeSynced(IUiProvider provider)
        {
            ulong objectId = NativeObjectId;
            if (objectId == 0UL)
            {
                return;
            }

            if (_syncedProvider == provider && _syncedObjectId == objectId)
            {
                return;
            }

            _syncedProvider = provider;
            _syncedObjectId = objectId;
            float sensitivity = _scrollSensitivity > 0f ? _scrollSensitivity : 1f;
            provider.CreateScrollRect(
                objectId,
                ResolveRelatedId(_content),
                ResolveRelatedId(_viewport),
                _horizontal,
                _vertical,
                sensitivity);
            provider.SetScrollRectNormalizedPosition(
                objectId,
                _normalizedPosition.x,
                _normalizedPosition.y);
        }

        private void PullNativeNormalizedPosition()
        {
            if (!TryEnsureNativeSync(out IUiProvider provider, out ulong objectId))
            {
                return;
            }

            if (provider.TryGetScrollRectNormalizedPosition(objectId, out Vector2 nativePosition))
            {
                _normalizedPosition = nativePosition;
            }
        }

        private void SetNormalizedPosition(Vector2 position, bool sendCallback, bool pushNative = true)
        {
            Vector2 clamped = new Vector2(
                Mathf.Clamp01(position.x),
                Mathf.Clamp01(position.y));
            if (_normalizedPosition == clamped)
            {
                if (pushNative && TryEnsureNativeSync(out IUiProvider existingProvider, out ulong existingObjectId))
                {
                    existingProvider.SetScrollRectNormalizedPosition(
                        existingObjectId,
                        _normalizedPosition.x,
                        _normalizedPosition.y);
                }
                return;
            }
            _normalizedPosition = clamped;
            if (pushNative && TryEnsureNativeSync(out IUiProvider provider, out ulong objectId))
            {
                provider.SetScrollRectNormalizedPosition(
                    objectId,
                    _normalizedPosition.x,
                    _normalizedPosition.y);
            }
            if (sendCallback)
            {
                onValueChanged.Invoke(_normalizedPosition);
            }
        }

        private void PushNativeConfig()
        {
            if (!TryEnsureNativeSync(out IUiProvider provider, out ulong objectId))
            {
                return;
            }

            _syncedProvider = null;
            _syncedObjectId = 0UL;
            EnsureNativeSynced(provider);
            provider.SetScrollRectNormalizedPosition(
                objectId,
                _normalizedPosition.x,
                _normalizedPosition.y);
        }

        private bool TryEnsureNativeSync(out IUiProvider provider, out ulong objectId)
        {
            IUiProvider? currentProvider = Ui.Provider;
            objectId = NativeObjectId;
            if (currentProvider == null || objectId == 0UL)
            {
                provider = null!;
                return false;
            }

            provider = currentProvider;
            EnsureNativeSynced(provider);
            return true;
        }

        private static ulong ResolveRelatedId(Component? component)
        {
            if (component == null || component.IsDestroyed)
            {
                return 0UL;
            }

            GameObject? owner = component.gameObject;
            return owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
        }
    }

    internal static class UiScrollRects
    {
        private static readonly List<ScrollRect> ScrollRects = new List<ScrollRect>();

        internal static void Register(ScrollRect scrollRect)
        {
            ScrollRects.Add(scrollRect);
        }

        internal static void SyncAll(IUiProvider provider)
        {
            for (int index = ScrollRects.Count - 1; index >= 0; index--)
            {
                ScrollRect scrollRect = ScrollRects[index];
                if (scrollRect == null || scrollRect.IsDestroyed)
                {
                    ScrollRects.RemoveAt(index);
                    continue;
                }

                if (scrollRect.NativeObjectId != 0UL)
                {
                    scrollRect.EnsureNativeSynced(provider);
                }
            }
        }

        internal static int SyncNativePositions(IUiProvider provider)
        {
            int changed = 0;
            for (int index = ScrollRects.Count - 1; index >= 0; index--)
            {
                ScrollRect scrollRect = ScrollRects[index];
                if (scrollRect == null || scrollRect.IsDestroyed)
                {
                    ScrollRects.RemoveAt(index);
                    continue;
                }

                if (scrollRect.NativeObjectId == 0UL)
                {
                    continue;
                }

                if (scrollRect.SyncNormalizedPositionFromNative(provider))
                {
                    changed++;
                }
            }

            return changed;
        }

        internal static ScrollRect? Find(ulong objectId)
        {
            if (objectId == 0UL)
            {
                return null;
            }
            for (int index = ScrollRects.Count - 1; index >= 0; index--)
            {
                ScrollRect scrollRect = ScrollRects[index];
                GameObject? owner = scrollRect.Owner;
                if (owner == null || owner.IsDestroyed)
                {
                    ScrollRects.RemoveAt(index);
                    continue;
                }
                if (owner.NativeEntityId == objectId)
                {
                    return scrollRect;
                }
            }
            return null;
        }
    }
}
