using System;
using System.Runtime.InteropServices;
using System.Text;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_text_set")]
        public static extern int unitas_runtime_ui_text_set(ulong runtime, ulong objectId, ulong textPointer, ulong textLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_text_style")]
        public static extern int unitas_runtime_ui_text_style(ulong runtime, ulong objectId, float fontSize, float r, float g, float b, float a);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_text_layout")]
        public static extern int unitas_runtime_ui_text_layout(
            ulong runtime,
            ulong objectId,
            uint alignment,
            uint horizontalOverflow,
            uint verticalOverflow,
            float lineSpacing);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_text_rich_set")]
        public static extern int unitas_runtime_ui_text_rich_set(ulong runtime, ulong objectId, uint richText);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_set_text_font")]
        public static extern int unitas_runtime_ui_set_text_font(
            ulong runtime,
            ulong objectId,
            ulong familyPointer,
            ulong familyLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_register_font")]
        public static extern int unitas_runtime_ui_register_font(
            ulong runtime,
            ulong familyPointer,
            ulong familyLength,
            ulong dataPointer,
            ulong dataLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_pointer_over")]
        public static extern int unitas_runtime_ui_pointer_over(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_element_enabled_set")]
        public static extern int unitas_runtime_ui_element_enabled_set(ulong runtime, ulong objectId, uint enabled);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_poll_clicks")]
        public static extern int unitas_runtime_ui_poll_clicks(ulong runtime, ulong clicksPointer, ulong capacity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_layout_group_set")]
        public static extern int unitas_runtime_ui_layout_group_set(
            ulong runtime,
            ulong objectId,
            uint axis,
            ulong paddingPacked,
            float spacing,
            uint childAlignment,
            uint flags);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_content_size_fitter_set")]
        public static extern int unitas_runtime_ui_content_size_fitter_set(
            ulong runtime,
            ulong objectId,
            uint horizontalFit,
            uint verticalFit,
            uint enabled);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_rect_transform_set")]
        public static extern int unitas_runtime_ui_rect_transform_set(
            ulong runtime,
            ulong objectId,
            float anchorMinX,
            float anchorMinY,
            float anchorMaxX,
            float anchorMaxY,
            float anchoredPositionX,
            float anchoredPositionY,
            float sizeDeltaX,
            float sizeDeltaY,
            float pivotX,
            float pivotY);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_rect_transform_get")]
        public static extern int unitas_runtime_ui_rect_transform_get(
            ulong runtime,
            ulong objectId,
            ulong outPointer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_rect_transform_corners_get")]
        public static extern int unitas_runtime_ui_rect_transform_corners_get(
            ulong runtime,
            ulong objectId,
            ulong outPointer);
    }

    internal sealed partial class RuntimeUiProvider : UnityEngine.UI.IUiProvider, UnityEngine.UI.IRichTextUiProvider, UnityEngine.IRectTransformProvider
    {
        private const int RectValueCount = 10;
        private const int CornerValueCount = 8;

        private readonly ulong _runtimeHandle;
        private readonly float[] _rectValues = new float[RectValueCount];
        private readonly float[] _cornerValues = new float[CornerValueCount];

        internal RuntimeUiProvider(ulong runtimeHandle)
        {
            _runtimeHandle = runtimeHandle;
        }

        public int SetActiveEnabled(ulong objectId, bool enabled)
        {
            if (objectId == 0)
            {
                return 0;
            }

            return RuntimeInterop.unitas_runtime_ui_element_enabled_set(
                _runtimeHandle,
                objectId,
                enabled ? 1U : 0U);
        }

        public int SetText(ulong objectId, string text)
        {
            byte[] utf8 = Encoding.UTF8.GetBytes(text ?? string.Empty);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)Math.Max(utf8.Length, 1));
            if (buffer == IntPtr.Zero)
            {
                return -1;
            }

            Marshal.Copy(utf8, 0, buffer, utf8.Length);
            return RuntimeInterop.unitas_runtime_ui_text_set(
                _runtimeHandle,
                objectId,
                (ulong)buffer.ToInt64(),
                (ulong)utf8.Length);
        }

        public int SetTextStyle(ulong objectId, float fontSize, UnityEngine.Color color)
        {
            return RuntimeInterop.unitas_runtime_ui_text_style(
                _runtimeHandle,
                objectId,
                fontSize,
                color.r,
                color.g,
                color.b,
                color.a);
        }

        public int SetTextLayout(
            ulong objectId,
            UnityEngine.TextAnchor alignment,
            UnityEngine.HorizontalWrapMode horizontalOverflow,
            UnityEngine.VerticalWrapMode verticalOverflow,
            float lineSpacing)
        {
            return RuntimeInterop.unitas_runtime_ui_text_layout(
                _runtimeHandle,
                objectId,
                (uint)alignment,
                (uint)horizontalOverflow,
                (uint)verticalOverflow,
                lineSpacing);
        }

        public int SetTextRichText(ulong objectId, bool richText)
        {
            return RuntimeInterop.unitas_runtime_ui_text_rich_set(
                _runtimeHandle,
                objectId,
                richText ? 1U : 0U);
        }

        public int SetTextFont(ulong objectId, string family)
        {
            byte[] utf8 = Encoding.UTF8.GetBytes(family ?? string.Empty);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)Math.Max(utf8.Length, 1));
            if (buffer == IntPtr.Zero)
            {
                return -1;
            }

            Marshal.Copy(utf8, 0, buffer, utf8.Length);
            return RuntimeInterop.unitas_runtime_ui_set_text_font(
                _runtimeHandle,
                objectId,
                (ulong)buffer.ToInt64(),
                (ulong)utf8.Length);
        }

        public int RegisterFont(string family, byte[] data)
        {
            byte[] utf8 = Encoding.UTF8.GetBytes(family ?? string.Empty);
            byte[] bytes = data ?? Array.Empty<byte>();
            ulong size = (ulong)utf8.Length + 1UL + (ulong)bytes.Length;
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, size);
            if (buffer == IntPtr.Zero)
            {
                return -1;
            }

            Marshal.Copy(utf8, 0, buffer, utf8.Length);
            Marshal.Copy(bytes, 0, buffer + utf8.Length + 1, bytes.Length);
            return RuntimeInterop.unitas_runtime_ui_register_font(
                _runtimeHandle,
                (ulong)buffer.ToInt64(),
                (ulong)utf8.Length,
                (ulong)(buffer.ToInt64() + utf8.Length + 1),
                (ulong)bytes.Length);
        }

        public int SetLayoutGroup(
            ulong objectId,
            uint axis,
            ulong paddingPacked,
            float spacing,
            UnityEngine.TextAnchor childAlignment,
            uint flags)
        {
            return RuntimeInterop.unitas_runtime_ui_layout_group_set(
                _runtimeHandle,
                objectId,
                axis,
                paddingPacked,
                spacing,
                (uint)childAlignment,
                flags);
        }

        public int SetContentSizeFitter(
            ulong objectId,
            UnityEngine.UI.ContentSizeFitter.FitMode horizontalFit,
            UnityEngine.UI.ContentSizeFitter.FitMode verticalFit,
            bool enabled)
        {
            return RuntimeInterop.unitas_runtime_ui_content_size_fitter_set(
                _runtimeHandle,
                objectId,
                (uint)horizontalFit,
                (uint)verticalFit,
                enabled ? 1U : 0U);
        }

        public int SetRectTransform(
            ulong objectId,
            UnityEngine.Vector2 anchorMin,
            UnityEngine.Vector2 anchorMax,
            UnityEngine.Vector2 anchoredPosition,
            UnityEngine.Vector2 sizeDelta,
            UnityEngine.Vector2 pivot)
        {
            return RuntimeInterop.unitas_runtime_ui_rect_transform_set(
                _runtimeHandle,
                objectId,
                anchorMin.x,
                anchorMin.y,
                anchorMax.x,
                anchorMax.y,
                anchoredPosition.x,
                anchoredPosition.y,
                sizeDelta.x,
                sizeDelta.y,
                pivot.x,
                pivot.y);
        }

        public int GetRectTransform(
            ulong objectId,
            out UnityEngine.Vector2 anchorMin,
            out UnityEngine.Vector2 anchorMax,
            out UnityEngine.Vector2 anchoredPosition,
            out UnityEngine.Vector2 sizeDelta,
            out UnityEngine.Vector2 pivot)
        {
            anchorMin = default;
            anchorMax = default;
            anchoredPosition = default;
            sizeDelta = default;
            pivot = default;

            const int RectBytes = RectValueCount * sizeof(float);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, RectBytes);
            if (buffer == IntPtr.Zero)
            {
                return -1;
            }

            int status = RuntimeInterop.unitas_runtime_ui_rect_transform_get(
                _runtimeHandle,
                objectId,
                (ulong)buffer.ToInt64());
            if (status != 0)
            {
                return status;
            }

            Marshal.Copy(buffer, _rectValues, 0, RectValueCount);
            anchorMin = new UnityEngine.Vector2(_rectValues[0], _rectValues[1]);
            anchorMax = new UnityEngine.Vector2(_rectValues[2], _rectValues[3]);
            anchoredPosition = new UnityEngine.Vector2(_rectValues[4], _rectValues[5]);
            sizeDelta = new UnityEngine.Vector2(_rectValues[6], _rectValues[7]);
            pivot = new UnityEngine.Vector2(_rectValues[8], _rectValues[9]);

            return 0;
        }

        public int GetRectTransformCorners(
            ulong objectId,
            out UnityEngine.Vector2 bottomLeft,
            out UnityEngine.Vector2 topLeft,
            out UnityEngine.Vector2 topRight,
            out UnityEngine.Vector2 bottomRight)
        {
            bottomLeft = default;
            topLeft = default;
            topRight = default;
            bottomRight = default;

            const int CornerBytes = CornerValueCount * sizeof(float);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, CornerBytes);
            if (buffer == IntPtr.Zero)
            {
                return -1;
            }

            int status = RuntimeInterop.unitas_runtime_ui_rect_transform_corners_get(
                _runtimeHandle,
                objectId,
                (ulong)buffer.ToInt64());
            if (status != 0)
            {
                return status;
            }

            Marshal.Copy(buffer, _cornerValues, 0, CornerValueCount);
            bottomLeft = new UnityEngine.Vector2(_cornerValues[0], _cornerValues[1]);
            topLeft = new UnityEngine.Vector2(_cornerValues[2], _cornerValues[3]);
            topRight = new UnityEngine.Vector2(_cornerValues[4], _cornerValues[5]);
            bottomRight = new UnityEngine.Vector2(_cornerValues[6], _cornerValues[7]);

            return 0;
        }

        public bool IsPointerOver()
        {
            return RuntimeInterop.unitas_runtime_ui_pointer_over(_runtimeHandle) != 0;
        }

        public int PollClicks(ulong[] clicks)
        {
            if (clicks == null || clicks.Length == 0)
            {
                return 0;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(clicks.Length * sizeof(ulong)));
            if (buffer == IntPtr.Zero)
            {
                return 0;
            }

            int count = RuntimeInterop.unitas_runtime_ui_poll_clicks(
                _runtimeHandle,
                (ulong)buffer.ToInt64(),
                (ulong)clicks.Length);
            if (count <= 0)
            {
                return 0;
            }

            if (count > clicks.Length)
            {
                count = clicks.Length;
            }

            for (int index = 0; index < count; index++)
            {
                clicks[index] = (ulong)Marshal.ReadInt64(buffer, index * sizeof(ulong));
            }

            return count;
        }
    }
}
