using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py imgui
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_imgui_begin_frame(ulong handle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_imgui_set_rect(
            ulong handle,
            ulong id,
            uint kind,
            float x,
            float y,
            float width,
            float height);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_imgui_get_rect(
            ulong handle,
            ulong id,
            uint kind,
            UIntPtr outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_imgui_draw_rect(
            ulong handle,
            float x,
            float y,
            float width,
            float height,
            float r,
            float g,
            float b,
            float a,
            int depth);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_imgui_draw_text(
            ulong handle,
            ulong textLength,
            float x,
            float y,
            float size,
            float r,
            float g,
            float b,
            float a,
            int depth);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_imgui_drag_window(
            ulong handle,
            ulong id,
            float x,
            float y);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_imgui_consume_input(
            ulong handle,
            uint kind,
            uint code);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_imgui_events(
            ulong handle,
            UIntPtr outBuffer,
            ulong capacity);
        // END GENERATED: tools/emit_bindings.py imgui
    }
}
