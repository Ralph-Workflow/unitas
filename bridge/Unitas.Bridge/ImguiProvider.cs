using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine;

namespace Unitas.Bridge
{
    /// The provider that draws the immediate-mode GUI through the native
    /// runtime: the runtime keeps the windows, the control rectangles and
    /// the draw list the renderer shows after the cameras.
    internal sealed class RuntimeImguiProvider : IImguiProvider
    {
        /// The words one GUI event takes on the wire.
        private const int EventWords = 8;

        /// The events one frame carries at most.
        private const int MaxEvents = 32;

        /// The bytes one rectangle takes on the wire.
        private const int RectBytes = 16;

        /// The rectangle of a control of the frame.
        private const uint RectKindControl = 0;

        /// The rectangle of a window, which stays between the frames.
        private const uint RectKindWindow = 1;

        private readonly ulong _runtimeHandle;
        private readonly Queue<Event> _events = new Queue<Event>();
        private bool _eventsLoaded;

        public RuntimeImguiProvider(ulong runtimeHandle)
        {
            _runtimeHandle = runtimeHandle;
        }

        public void BeginFrame()
        {
            _events.Clear();
            _eventsLoaded = false;
            RuntimeInterop.unitas_runtime_imgui_begin_frame(_runtimeHandle);
        }

        public bool TryGetNextEvent(out Event guiEvent)
        {
            if (!_eventsLoaded)
            {
                _eventsLoaded = true;
                LoadEvents();
            }

            if (_events.Count == 0)
            {
                guiEvent = null!;
                return false;
            }

            guiEvent = _events.Dequeue();
            return true;
        }

        public bool TryGetControlRect(int controlId, out Rect rect)
        {
            return TryGetRect(RectKindControl, controlId, out rect);
        }

        public void SetControlRect(int controlId, Rect rect)
        {
            SetRect(RectKindControl, controlId, rect);
        }

        public bool TryGetWindowRect(int windowId, out Rect rect)
        {
            return TryGetRect(RectKindWindow, windowId, out rect);
        }

        public void SetWindowRect(int windowId, Rect rect)
        {
            SetRect(RectKindWindow, windowId, rect);
        }

        public bool DragWindow(int windowId, Vector2 pointerPosition)
        {
            int moved = RuntimeInterop.unitas_runtime_imgui_drag_window(
                _runtimeHandle,
                ToNativeId(windowId),
                pointerPosition.x,
                pointerPosition.y);
            return moved != 0;
        }

        public void DrawRect(Rect rect, Color color)
        {
            RuntimeInterop.unitas_runtime_imgui_draw_rect(
                _runtimeHandle,
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                color.r,
                color.g,
                color.b,
                color.a,
                GUI.depth);
        }

        public void DrawText(Rect rect, string text, Color color, float fontSize)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(text ?? string.Empty);
            if (bytes.Length == 0)
            {
                return;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)bytes.Length);
            if (buffer == IntPtr.Zero)
            {
                return;
            }

            Marshal.Copy(bytes, 0, buffer, bytes.Length);
            RuntimeInterop.unitas_runtime_imgui_draw_text(
                _runtimeHandle,
                (ulong)bytes.Length,
                rect.x,
                rect.y,
                fontSize,
                color.r,
                color.g,
                color.b,
                color.a,
                GUI.depth);
        }

        public void ConsumeInput(int kind, int code)
        {
            RuntimeInterop.unitas_runtime_imgui_consume_input(_runtimeHandle, (uint)kind, (uint)code);
        }

        /// The native id of a control. The managed id is a signed number, so
        /// it travels as its bits.
        private static ulong ToNativeId(int id)
        {
            return (ulong)(uint)id;
        }

        private bool TryGetRect(uint kind, int id, out Rect rect)
        {
            rect = default;
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, RectBytes);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            int result = RuntimeInterop.unitas_runtime_imgui_get_rect(
                _runtimeHandle,
                ToNativeId(id),
                kind,
                (UIntPtr)buffer);
            if (result != 0)
            {
                return false;
            }

            rect = new Rect(
                ReadSingle(buffer, 0),
                ReadSingle(buffer, 4),
                ReadSingle(buffer, 8),
                ReadSingle(buffer, 12));
            return true;
        }

        private void SetRect(uint kind, int id, Rect rect)
        {
            RuntimeInterop.unitas_runtime_imgui_set_rect(
                _runtimeHandle,
                ToNativeId(id),
                kind,
                rect.x,
                rect.y,
                rect.width,
                rect.height);
        }

        /// Reads the events of the frame from the runtime.
        private void LoadEvents()
        {
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(
                _runtimeHandle,
                (ulong)(EventWords * 8 * MaxEvents));
            if (buffer == IntPtr.Zero)
            {
                return;
            }

            int count = RuntimeInterop.unitas_runtime_imgui_events(
                _runtimeHandle,
                (UIntPtr)buffer,
                MaxEvents);
            for (int index = 0; index < count; index++)
            {
                int offset = index * EventWords * 8;
                _events.Enqueue(new Event
                {
                    type = (EventType)Marshal.ReadInt64(buffer, offset),
                    mousePosition = new Vector2(
                        ReadSingle(buffer, offset + 8),
                        ReadSingle(buffer, offset + 12)),
                    button = (int)Marshal.ReadInt64(buffer, offset + 24),
                    keyCode = (KeyCode)Marshal.ReadInt64(buffer, offset + 32),
                    character = (char)Marshal.ReadInt64(buffer, offset + 40),
                    modifiers = (EventModifiers)Marshal.ReadInt64(buffer, offset + 48),
                });
            }
        }

        /// Reads one float the runtime wrote into the buffer.
        private static float ReadSingle(IntPtr buffer, int offset)
        {
            return BitConverter.Int32BitsToSingle(Marshal.ReadInt32(buffer, offset));
        }
    }
}
