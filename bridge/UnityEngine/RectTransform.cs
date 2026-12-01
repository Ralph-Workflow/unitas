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

        int GetRectTransform(
            ulong objectId,
            out Vector2 anchorMin,
            out Vector2 anchorMax,
            out Vector2 anchoredPosition,
            out Vector2 sizeDelta,
            out Vector2 pivot);

        int GetRectTransformCorners(
            ulong objectId,
            out Vector2 bottomLeft,
            out Vector2 topLeft,
            out Vector2 topRight,
            out Vector2 bottomRight);
    }

    /// <summary>
    /// The managed RectTransform of the bounded uGUI slice. Native canvas rect
    /// state is the authority; properties read and write through the UI
    /// provider get/set ABI, and GetWorldCorners reads the resolved corners
    /// from that same layout.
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

        private static readonly Vector2 DefaultAnchor = new Vector2(0.5f, 0.5f);
        private static readonly Vector2 DefaultPivot = new Vector2(0.5f, 0.5f);

        public Vector2 anchorMin
        {
            get => ReadOrDefault().AnchorMin;
            set
            {
                RectState state = ReadOrDefault();
                TryWriteState(value, state.AnchorMax, state.AnchoredPosition, state.SizeDelta, state.Pivot);
            }
        }

        public Vector2 anchorMax
        {
            get => ReadOrDefault().AnchorMax;
            set
            {
                RectState state = ReadOrDefault();
                TryWriteState(state.AnchorMin, value, state.AnchoredPosition, state.SizeDelta, state.Pivot);
            }
        }

        public Vector2 anchoredPosition
        {
            get => ReadOrDefault().AnchoredPosition;
            set
            {
                RectState state = ReadOrDefault();
                TryWriteState(state.AnchorMin, state.AnchorMax, value, state.SizeDelta, state.Pivot);
            }
        }

        public Vector2 sizeDelta
        {
            get => ReadOrDefault().SizeDelta;
            set
            {
                RectState state = ReadOrDefault();
                TryWriteState(state.AnchorMin, state.AnchorMax, state.AnchoredPosition, value, state.Pivot);
            }
        }

        public Vector2 pivot
        {
            get => ReadOrDefault().Pivot;
            set
            {
                RectState state = ReadOrDefault();
                TryWriteState(state.AnchorMin, state.AnchorMax, state.AnchoredPosition, state.SizeDelta, value);
            }
        }

        /// <summary>
        /// The offset of the lower left corner of the rectangle relative to the
        /// lower left anchor, as Unity documents it.
        /// </summary>
        public Vector2 offsetMin
        {
            get
            {
                if (!TryReadState(out RectState state))
                {
                    return Vector2.zero;
                }

                return state.AnchoredPosition - Scale(state.SizeDelta, state.Pivot);
            }
            set
            {
                if (!TryReadState(out RectState state))
                {
                    return;
                }

                Vector2 offsetMax = state.AnchoredPosition + Scale(state.SizeDelta, Vector2.one - state.Pivot);
                Vector2 sizeDelta = offsetMax - value;
                Vector2 anchoredPosition = value + Scale(sizeDelta, state.Pivot);
                TryWriteState(state.AnchorMin, state.AnchorMax, anchoredPosition, sizeDelta, state.Pivot);
            }
        }

        /// <summary>
        /// The offset of the upper right corner of the rectangle relative to the
        /// upper right anchor, as Unity documents it.
        /// </summary>
        public Vector2 offsetMax
        {
            get
            {
                if (!TryReadState(out RectState state))
                {
                    return Vector2.zero;
                }

                return state.AnchoredPosition + Scale(state.SizeDelta, Vector2.one - state.Pivot);
            }
            set
            {
                if (!TryReadState(out RectState state))
                {
                    return;
                }

                Vector2 offsetMin = state.AnchoredPosition - Scale(state.SizeDelta, state.Pivot);
                Vector2 sizeDelta = value - offsetMin;
                Vector2 anchoredPosition = offsetMin + Scale(sizeDelta, state.Pivot);
                TryWriteState(state.AnchorMin, state.AnchorMax, anchoredPosition, sizeDelta, state.Pivot);
            }
        }

        /// <summary>
        /// The calculated rectangle in the local space of the Transform.
        /// </summary>
        public Rect rect
        {
            get
            {
                if (!TryReadState(out RectState state)
                    || !TryReadCorners(out Vector2 bottomLeft, out Vector2 topLeft, out Vector2 topRight, out _))
                {
                    return default;
                }

                float width = topRight.x - bottomLeft.x;
                float height = topLeft.y - bottomLeft.y;
                return new Rect(-state.Pivot.x * width, -state.Pivot.y * height, width, height);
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

            if (!TryReadCorners(out Vector2 bottomLeft, out Vector2 topLeft, out Vector2 topRight, out Vector2 bottomRight))
            {
                return;
            }

            fourCorners[0] = new Vector3(bottomLeft.x, bottomLeft.y, 0f);
            fourCorners[1] = new Vector3(topLeft.x, topLeft.y, 0f);
            fourCorners[2] = new Vector3(topRight.x, topRight.y, 0f);
            fourCorners[3] = new Vector3(bottomRight.x, bottomRight.y, 0f);
        }

        internal void PushNativeState()
        {
            RectState state = ReadOrDefault();
            TryWriteState(
                state.AnchorMin,
                state.AnchorMax,
                state.AnchoredPosition,
                state.SizeDelta,
                state.Pivot);
        }

        private RectState ReadOrDefault()
        {
            return TryReadState(out RectState state) ? state : RectState.Default;
        }

        private bool TryWriteState(
            Vector2 anchorMinValue,
            Vector2 anchorMaxValue,
            Vector2 anchoredPositionValue,
            Vector2 sizeDeltaValue,
            Vector2 pivotValue)
        {
            IRectTransformProvider? provider = Ui.Provider as IRectTransformProvider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return false;
            }

            return provider.SetRectTransform(
                objectId,
                anchorMinValue,
                anchorMaxValue,
                anchoredPositionValue,
                sizeDeltaValue,
                pivotValue) == 0;
        }

        private bool TryReadState(out RectState state)
        {
            state = default;
            IRectTransformProvider? provider = Ui.Provider as IRectTransformProvider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return false;
            }

            if (provider.GetRectTransform(
                    objectId,
                    out Vector2 anchorMinValue,
                    out Vector2 anchorMaxValue,
                    out Vector2 anchoredPositionValue,
                    out Vector2 sizeDeltaValue,
                    out Vector2 pivotValue) != 0)
            {
                return false;
            }

            state = new RectState(
                anchorMinValue,
                anchorMaxValue,
                anchoredPositionValue,
                sizeDeltaValue,
                pivotValue);
            return true;
        }

        private bool TryReadCorners(
            out Vector2 bottomLeft,
            out Vector2 topLeft,
            out Vector2 topRight,
            out Vector2 bottomRight)
        {
            bottomLeft = default;
            topLeft = default;
            topRight = default;
            bottomRight = default;
            IRectTransformProvider? provider = Ui.Provider as IRectTransformProvider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return false;
            }

            return provider.GetRectTransformCorners(
                objectId,
                out bottomLeft,
                out topLeft,
                out topRight,
                out bottomRight) == 0;
        }

        private static Vector2 Scale(Vector2 a, Vector2 b) => new Vector2(a.x * b.x, a.y * b.y);

        private readonly struct RectState
        {
            internal static RectState Default { get; } = new RectState(
                DefaultAnchor,
                DefaultAnchor,
                Vector2.zero,
                Vector2.zero,
                DefaultPivot);

            internal RectState(
                Vector2 anchorMin,
                Vector2 anchorMax,
                Vector2 anchoredPosition,
                Vector2 sizeDelta,
                Vector2 pivot)
            {
                AnchorMin = anchorMin;
                AnchorMax = anchorMax;
                AnchoredPosition = anchoredPosition;
                SizeDelta = sizeDelta;
                Pivot = pivot;
            }

            internal Vector2 AnchorMin { get; }

            internal Vector2 AnchorMax { get; }

            internal Vector2 AnchoredPosition { get; }

            internal Vector2 SizeDelta { get; }

            internal Vector2 Pivot { get; }
        }
    }
}
