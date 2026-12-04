using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine.UI;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py ui
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_text_set(ulong runtime, ulong objectId, ulong textPointer, ulong textLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_text_style(ulong runtime, ulong objectId, float fontSize, float r, float g, float b, float a);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_text_layout(
            ulong runtime,
            ulong objectId,
            uint alignment,
            uint horizontalOverflow,
            uint verticalOverflow,
            float lineSpacing);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_text_rich_set(ulong runtime, ulong objectId, uint richText);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_set_text_font(ulong runtime, ulong objectId, ulong familyPointer, ulong familyLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_register_font(ulong runtime, ulong familyPointer, ulong familyLength, ulong dataPointer, ulong dataLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_pointer_over(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_element_enabled_set(ulong runtime, ulong objectId, uint enabled);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_layout_group_set(
            ulong runtime,
            ulong objectId,
            uint axis,
            ulong paddingPacked,
            float spacing,
            uint childAlignment,
            uint flags);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_content_size_fitter_set(ulong runtime, ulong objectId, uint horizontalFit, uint verticalFit, uint enabled);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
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

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_rect_transform_get(ulong runtime, ulong objectId, ulong outPointer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_rect_transform_corners_get(ulong runtime, ulong objectId, ulong outPointer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_canvas_group_set(
            ulong runtime,
            ulong objectId,
            float alpha,
            uint interactable,
            uint blocksRaycasts,
            uint ignoreParentGroups,
            uint enabled);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_canvas_scaler_set(
            ulong runtime,
            ulong objectId,
            uint scaleMode,
            float scaleFactor,
            float referenceWidth,
            float referenceHeight,
            uint matchMode,
            float matchValue,
            uint physicalUnit,
            float fallbackDpi);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_slider_create(
            ulong runtime,
            ulong objectId,
            float minValue,
            float maxValue,
            float value,
            uint wholeNumbers,
            uint direction,
            uint interactable,
            ulong fillId,
            ulong handleId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_slider_set_value(ulong runtime, ulong objectId, float value, uint notify);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern float unitas_runtime_ui_slider_get_value(ulong runtime, ulong objectId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_slider_take_value_changed(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_toggle_create(ulong runtime, ulong objectId, uint isOn, uint interactable, ulong graphicId, ulong groupId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_toggle_set_value(ulong runtime, ulong objectId, uint isOn, uint notify);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_toggle_get(ulong runtime, ulong objectId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_toggle_take_value_changed(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_scroll_rect_create(
            ulong runtime,
            ulong objectId,
            ulong contentId,
            ulong viewportId,
            uint horizontal,
            uint vertical,
            float scrollSensitivity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_scroll_rect_set_normalized(ulong runtime, ulong objectId, float x, float y);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern float unitas_runtime_ui_scroll_rect_get_horizontal(ulong runtime, ulong objectId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern float unitas_runtime_ui_scroll_rect_get_vertical(ulong runtime, ulong objectId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_dropdown_set_options(ulong runtime, ulong objectId, ulong ptr, ulong len);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_dropdown_set_value(ulong runtime, ulong objectId, int value, uint notify);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_dropdown_set_open(ulong runtime, ulong objectId, uint open);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_dropdown_take_value_changed(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_grid_layout_group_set(
            ulong runtime,
            ulong objectId,
            float cellWidth,
            float cellHeight,
            float spacingX,
            float spacingY,
            uint constraint,
            uint constraintCount,
            uint enabled);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_aspect_ratio_fitter_set(ulong runtime, ulong objectId, float aspectRatio, uint mode, uint enabled);
        // END GENERATED: tools/emit_bindings.py ui
    }

    /// <summary>
    /// Native entry points for the uGUI text metrics surface. The native ABI is
    /// still landing, so every declaration for it lives in this one class: a
    /// changed export name or out-value convention is corrected here alone.
    /// </summary>
    internal static class UiTextBindings
    {
        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_text_metrics_get")]
        internal static extern int TextMetricsGet(
            ulong runtime,
            ulong objectId,
            out float resolvedFontSize,
            out float layoutWidth,
            out uint characterCount,
            out uint wordCount,
            out uint lineCount);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_text_missing_glyph_get")]
        internal static extern int TextMissingGlyphGet(ulong runtime, ulong objectId);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_ui_text_best_fit_set")]
        internal static extern int TextBestFitSet(
            ulong runtime,
            ulong objectId,
            uint enabled,
            float min,
            float max);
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

        public bool TryGetTextMetrics(
            ulong objectId,
            out float resolvedFontSize,
            out float layoutWidth)
        {
            return TryGetTextMetrics(
                objectId,
                out resolvedFontSize,
                out layoutWidth,
                out _,
                out _,
                out _);
        }

        public bool TryGetTextMetrics(
            ulong objectId,
            out float resolvedFontSize,
            out float layoutWidth,
            out uint characterCount,
            out uint wordCount,
            out uint lineCount)
        {
            resolvedFontSize = 0f;
            layoutWidth = 0f;
            characterCount = 0;
            wordCount = 0;
            lineCount = 0;
            return UiTextBindings.TextMetricsGet(
                _runtimeHandle,
                objectId,
                out resolvedFontSize,
                out layoutWidth,
                out characterCount,
                out wordCount,
                out lineCount) == 0;
        }

        public bool TryGetTextMissingGlyph(ulong objectId, out string diagnostic)
        {
            diagnostic = string.Empty;
            int byteLength = UiTextBindings.TextMissingGlyphGet(_runtimeHandle, objectId);
            if (byteLength < 0)
            {
                return false;
            }

            if (byteLength == 0)
            {
                return true;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)byteLength);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            diagnostic = Marshal.PtrToStringUTF8(buffer, byteLength) ?? string.Empty;
            return true;
        }

        public int SetTextBestFit(ulong objectId, bool enabled, float min, float max)
        {
            return UiTextBindings.TextBestFitSet(
                _runtimeHandle,
                objectId,
                enabled ? 1U : 0U,
                min,
                max);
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

        public int SetCanvasGroup(
            ulong objectId,
            float alpha,
            bool interactable,
            bool blocksRaycasts,
            bool ignoreParentGroups,
            bool enabled)
        {
            return RuntimeInterop.unitas_runtime_ui_canvas_group_set(
                _runtimeHandle,
                objectId,
                alpha,
                interactable ? 1U : 0U,
                blocksRaycasts ? 1U : 0U,
                ignoreParentGroups ? 1U : 0U,
                enabled ? 1U : 0U);
        }

        public int SetCanvasScaler(
            ulong objectId,
            CanvasScaler.ScaleMode scaleMode,
            float scaleFactor,
            UnityEngine.Vector2 referenceResolution,
            CanvasScaler.ScreenMatchMode matchMode,
            float matchWidthOrHeight,
            uint physicalUnit,
            float fallbackDpi)
        {
            return RuntimeInterop.unitas_runtime_ui_canvas_scaler_set(
                _runtimeHandle,
                objectId,
                (uint)scaleMode,
                scaleFactor,
                referenceResolution.x,
                referenceResolution.y,
                (uint)matchMode,
                matchWidthOrHeight,
                physicalUnit,
                fallbackDpi);
        }

        public int CreateSlider(
            ulong objectId,
            float minValue,
            float maxValue,
            float value,
            bool wholeNumbers,
            Slider.Direction direction,
            bool interactable,
            ulong fillId,
            ulong handleId)
        {
            return RuntimeInterop.unitas_runtime_ui_slider_create(
                _runtimeHandle,
                objectId,
                minValue,
                maxValue,
                value,
                wholeNumbers ? 1U : 0U,
                (uint)direction,
                interactable ? 1U : 0U,
                fillId,
                handleId);
        }

        public int SetSliderValue(
            ulong objectId,
            float value,
            bool notify)
        {
            return RuntimeInterop.unitas_runtime_ui_slider_set_value(
                _runtimeHandle,
                objectId,
                value,
                notify ? 1U : 0U);
        }

        public bool TryGetSliderValue(
            ulong objectId,
            out float value)
        {
            value = RuntimeInterop.unitas_runtime_ui_slider_get_value(_runtimeHandle, objectId);
            return !float.IsNaN(value);
        }

        public int PollSliderValueChanged(List<UiSliderValueChangedEvent> events)
        {
            if (events == null)
            {
                return 0;
            }

            int count = RuntimeInterop.unitas_runtime_ui_slider_take_value_changed(_runtimeHandle);
            if (count <= 0)
            {
                return 0;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 1UL);
            if (buffer == IntPtr.Zero)
            {
                return 0;
            }

            int offset = 0;
            for (int index = 0; index < count; index++)
            {
                ulong entityId = (ulong)Marshal.ReadInt64(buffer, offset);
                offset += 8;
                float value = BitConverter.Int32BitsToSingle(Marshal.ReadInt32(buffer, offset));
                offset += 4;
                events.Add(new UiSliderValueChangedEvent(entityId, value));
            }

            return count;
        }

        public int CreateToggle(
            ulong objectId,
            bool isOn,
            bool interactable,
            ulong graphicId,
            ulong groupId)
        {
            return RuntimeInterop.unitas_runtime_ui_toggle_create(
                _runtimeHandle,
                objectId,
                isOn ? 1U : 0U,
                interactable ? 1U : 0U,
                graphicId,
                groupId);
        }

        public int SetToggleValue(
            ulong objectId,
            bool isOn,
            bool notify)
        {
            return RuntimeInterop.unitas_runtime_ui_toggle_set_value(
                _runtimeHandle,
                objectId,
                isOn ? 1U : 0U,
                notify ? 1U : 0U);
        }

        public bool TryGetToggleIsOn(
            ulong objectId,
            out bool isOn)
        {
            int status = RuntimeInterop.unitas_runtime_ui_toggle_get(_runtimeHandle, objectId);
            if (status < 0)
            {
                isOn = false;
                return false;
            }

            isOn = status != 0;
            return true;
        }

        public int PollToggleValueChanged(List<UiToggleValueChangedEvent> events)
        {
            if (events == null)
            {
                return 0;
            }

            int count = RuntimeInterop.unitas_runtime_ui_toggle_take_value_changed(_runtimeHandle);
            if (count <= 0)
            {
                return 0;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 1UL);
            if (buffer == IntPtr.Zero)
            {
                return 0;
            }

            int offset = 0;
            for (int index = 0; index < count; index++)
            {
                ulong entityId = (ulong)Marshal.ReadInt64(buffer, offset);
                offset += 8;
                bool isOn = Marshal.ReadByte(buffer, offset) != 0;
                offset += 1;
                events.Add(new UiToggleValueChangedEvent(entityId, isOn));
            }

            return count;
        }

        public int CreateScrollRect(
            ulong objectId,
            ulong contentId,
            ulong viewportId,
            bool horizontal,
            bool vertical,
            float scrollSensitivity)
        {
            return RuntimeInterop.unitas_runtime_ui_scroll_rect_create(
                _runtimeHandle,
                objectId,
                contentId,
                viewportId,
                horizontal ? 1U : 0U,
                vertical ? 1U : 0U,
                scrollSensitivity);
        }

        public int SetScrollRectNormalizedPosition(
            ulong objectId,
            float x,
            float y)
        {
            return RuntimeInterop.unitas_runtime_ui_scroll_rect_set_normalized(
                _runtimeHandle,
                objectId,
                x,
                y);
        }

        public bool TryGetScrollRectNormalizedPosition(
            ulong objectId,
            out UnityEngine.Vector2 position)
        {
            float x = RuntimeInterop.unitas_runtime_ui_scroll_rect_get_horizontal(_runtimeHandle, objectId);
            float y = RuntimeInterop.unitas_runtime_ui_scroll_rect_get_vertical(_runtimeHandle, objectId);
            if (float.IsNaN(x) || float.IsNaN(y))
            {
                position = default;
                return false;
            }

            position = new UnityEngine.Vector2(x, y);
            return true;
        }

        public bool IsPointerOver()
        {
            return RuntimeInterop.unitas_runtime_ui_pointer_over(_runtimeHandle) != 0;
        }

        public int PollPointerEvents(ulong[] events)
        {
            if (events == null || events.Length == 0)
            {
                return 0;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(events.Length * sizeof(ulong)));
            if (buffer == IntPtr.Zero)
            {
                return 0;
            }

            int count = RuntimeInterop.unitas_runtime_ui_events_poll(
                _runtimeHandle,
                (ulong)buffer.ToInt64(),
                (ulong)(events.Length / 3));
            if (count <= 0)
            {
                return 0;
            }

            if (count > events.Length / 3)
            {
                count = events.Length / 3;
            }

            for (int index = 0; index < count * 3; index++)
            {
                events[index] = (ulong)Marshal.ReadInt64(buffer, index * sizeof(ulong));
            }

            return count;
        }
    }
}
