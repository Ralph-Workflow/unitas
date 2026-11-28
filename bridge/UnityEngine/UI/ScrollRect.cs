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
            set => _horizontal = value;
        }

        public bool vertical
        {
            get => _vertical;
            set => _vertical = value;
        }

        public float scrollSensitivity
        {
            get => _scrollSensitivity;
            set => _scrollSensitivity = value;
        }

        public MovementType movementType
        {
            get => _movementType;
            set => _movementType = value;
        }

        public Component? content
        {
            get => _content;
            set => _content = value;
        }

        public Component? viewport
        {
            get => _viewport;
            set => _viewport = value;
        }

        public Vector2 normalizedPosition
        {
            get => _normalizedPosition;
            set => SetNormalizedPosition(value, sendCallback: true);
        }

        public float horizontalNormalizedPosition
        {
            get => _normalizedPosition.x;
            set => SetNormalizedPosition(new Vector2(value, _normalizedPosition.y), true);
        }

        public float verticalNormalizedPosition
        {
            get => _normalizedPosition.y;
            set => SetNormalizedPosition(new Vector2(_normalizedPosition.x, value), true);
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
            SetNormalizedPosition(position, sendCallback: true);
            return true;
        }

        private void SetNormalizedPosition(Vector2 position, bool sendCallback)
        {
            Vector2 clamped = new Vector2(
                Mathf.Clamp01(position.x),
                Mathf.Clamp01(position.y));
            if (_normalizedPosition == clamped)
            {
                return;
            }
            _normalizedPosition = clamped;
            if (sendCallback)
            {
                onValueChanged.Invoke(_normalizedPosition);
            }
        }
    }

    internal static class UiScrollRects
    {
        private static readonly List<ScrollRect> ScrollRects = new List<ScrollRect>();

        internal static void Register(ScrollRect scrollRect)
        {
            ScrollRects.Add(scrollRect);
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
