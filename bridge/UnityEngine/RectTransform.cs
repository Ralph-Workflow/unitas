using System;
using UnityEngine.UI;

namespace UnityEngine
{
    /// <summary>
    /// The optional capability a UI provider implements when it can carry a
    /// RectTransform onto the native canvas rect.
    /// </summary>
    public interface IRectTransformProvider
    {
        int SetRectTransform(
            ulong objectId,
            Vector2 anchorMin,
            Vector2 anchorMax,
            Vector2 anchoredPosition,
            Vector2 sizeDelta,
            Vector2 pivot);

        int GetRectTransformCorners(ulong objectId, Vector3[] corners);
    }

    /// <summary>
    /// The managed RectTransform of the bounded uGUI slice. The anchors, pivot,
    /// size delta, and anchored position live in the managed component and are
    /// pushed onto the native canvas rect through the UI provider, and
    /// GetWorldCorners reads the resolved corners back from that same layout.
    ///
    /// RECORDED BOUNDARY: this slice carries no LayoutGroup, no
    /// ContentSizeFitter, and no nested canvas. The native canvas resolves a
    /// rect against its canvas root, so a rect nested under another rect keeps
    /// the canvas root as its layout parent, and no layout group drives the
    /// rect size.
    /// </summary>
    public class RectTransform : Transform
    {
        private const int CornerCount = 4;

        private Vector2 _anchorMin = new Vector2(0.5f, 0.5f);
        private Vector2 _anchorMax = new Vector2(0.5f, 0.5f);
        private Vector2 _anchoredPosition = Vector2.zero;
        private Vector2 _sizeDelta = Vector2.zero;
        private Vector2 _pivot = new Vector2(0.5f, 0.5f);

        public Vector2 anchorMin
        {
            get => _anchorMin;
            set
            {
                _anchorMin = value;
                PushNativeState();
            }
        }

        public Vector2 anchorMax
        {
            get => _anchorMax;
            set
            {
                _anchorMax = value;
                PushNativeState();
            }
        }

        public Vector2 anchoredPosition
        {
            get => _anchoredPosition;
            set
            {
                _anchoredPosition = value;
                PushNativeState();
            }
        }

        public Vector2 sizeDelta
        {
            get => _sizeDelta;
            set
            {
                _sizeDelta = value;
                PushNativeState();
            }
        }

        public Vector2 pivot
        {
            get => _pivot;
            set
            {
                _pivot = value;
                PushNativeState();
            }
        }

        /// <summary>
        /// The lower left corner of the rect relative to the lower left corner
        /// of the parent rect, as Unity documents it.
        /// </summary>
        public Vector2 offsetMin
        {
            get => ResolveOffsets().Min;
            set
            {
                RectOffsets offsets = ResolveOffsets();
                ApplyOffsets(value, offsets.Max);
            }
        }

        /// <summary>
        /// The upper right corner of the rect relative to the upper right
        /// corner of the parent rect, as Unity documents it.
        /// </summary>
        public Vector2 offsetMax
        {
            get => ResolveOffsets().Max;
            set
            {
                RectOffsets offsets = ResolveOffsets();
                ApplyOffsets(offsets.Min, value);
            }
        }

        /// <summary>
        /// The rect in the space of the parent rect.
        /// </summary>
        public Rect rect
        {
            get
            {
                RectOffsets offsets = ResolveOffsets();
                return new Rect(offsets.Min.x, offsets.Min.y, offsets.Size.x, offsets.Size.y);
            }
        }

        public ulong NativeObjectId
        {
            get
            {
                GameObject? owner = Owner;
                return owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
            }
        }

        internal GameObject? Owner => OwnerOrNull;

        /// <summary>
        /// Fills the four world corners of the rect, ordered bottom left, top
        /// left, top right, and bottom right, the order Unity documents.
        /// </summary>
        public void GetWorldCorners(Vector3[] fourCorners)
        {
            if (fourCorners == null)
            {
                throw new ArgumentNullException(nameof(fourCorners));
            }

            if (fourCorners.Length < CornerCount)
            {
                throw new ArgumentException("The array needs four corners.", nameof(fourCorners));
            }

            IRectTransformProvider? provider = Ui.Provider as IRectTransformProvider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            Vector3[] corners = new Vector3[CornerCount];
            if (provider.GetRectTransformCorners(objectId, corners) != 0)
            {
                return;
            }

            for (int index = 0; index < CornerCount; index++)
            {
                fourCorners[index] = corners[index];
            }
        }

        /// <summary>
        /// Binds the rect of a GameObject whose entity owns a native canvas
        /// rect, so a scene that authored a rect exposes the managed state.
        /// </summary>
        internal static void BindNativeRectTransform(GameObject owner)
        {
            RectTransform? rect = owner.GetComponent<RectTransform>();
            rect?.PushNativeState();
        }

        internal void PushNativeState()
        {
            IRectTransformProvider? provider = Ui.Provider as IRectTransformProvider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetRectTransform(
                objectId,
                _anchorMin,
                _anchorMax,
                _anchoredPosition,
                _sizeDelta,
                _pivot);
        }

        private void ApplyOffsets(Vector2 offsetMin, Vector2 offsetMax)
        {
            if (!TryResolveParentSize(out Vector2 parentSize))
            {
                return;
            }

            Vector2 anchorSize = (_anchorMax - _anchorMin) * parentSize;
            Vector2 rectMin = offsetMin;
            Vector2 rectMax = parentSize + offsetMax;
            Vector2 size = rectMax - rectMin;
            _sizeDelta = size - anchorSize;
            _anchoredPosition = rectMin
                + (_pivot * size)
                - (_anchorMin * parentSize)
                - (anchorSize * _pivot);
            PushNativeState();
        }

        private RectOffsets ResolveOffsets()
        {
            if (!TryResolveParentSize(out Vector2 parentSize))
            {
                return default;
            }

            Vector2 anchorSize = (_anchorMax - _anchorMin) * parentSize;
            Vector2 size = anchorSize + _sizeDelta;
            Vector2 pivotPosition = (_anchorMin * parentSize) + (anchorSize * _pivot) + _anchoredPosition;
            Vector2 rectMin = pivotPosition - (_pivot * size);
            Vector2 rectMax = rectMin + size;
            return new RectOffsets(rectMin, rectMax - parentSize, size);
        }

        /// <summary>
        /// The parent rect size is the size a stretched rect with no size delta
        /// resolves to, so the probe stretches the anchors across the parent,
        /// reads the resolved size, and restores the pushed state.
        /// </summary>
        private bool TryResolveParentSize(out Vector2 parentSize)
        {
            parentSize = Vector2.zero;
            IRectTransformProvider? provider = Ui.Provider as IRectTransformProvider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return false;
            }

            Vector2 anchorMin = _anchorMin;
            Vector2 anchorMax = _anchorMax;
            Vector2 sizeDelta = _sizeDelta;
            try
            {
                if (provider.SetRectTransform(
                        objectId,
                        Vector2.zero,
                        Vector2.one,
                        _anchoredPosition,
                        Vector2.zero,
                        _pivot) != 0)
                {
                    return false;
                }

                Vector3[] corners = new Vector3[CornerCount];
                if (provider.GetRectTransformCorners(objectId, corners) != 0)
                {
                    return false;
                }

                parentSize = new Vector2(
                    corners[2].x - corners[0].x,
                    corners[1].y - corners[0].y);
                return true;
            }
            finally
            {
                provider.SetRectTransform(
                    objectId,
                    anchorMin,
                    anchorMax,
                    _anchoredPosition,
                    sizeDelta,
                    _pivot);
            }
        }

        private readonly struct RectOffsets
        {
            internal RectOffsets(Vector2 min, Vector2 max, Vector2 size)
            {
                Min = min;
                Max = max;
                Size = size;
            }

            internal Vector2 Min { get; }

            internal Vector2 Max { get; }

            internal Vector2 Size { get; }
        }
    }
}
