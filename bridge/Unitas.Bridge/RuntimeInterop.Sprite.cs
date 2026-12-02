using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py sprite
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_sprite_create(ulong handle, ulong entity, ulong address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_sprite_set_color(ulong handle, ulong entity, float r, float g, float b, float a);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_sprite_set_sorting(ulong handle, ulong entity, int sortingLayer, int sortingOrder);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_sprite_set_flip(ulong handle, ulong entity, byte flipX, byte flipY);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_sprite_set_enabled(ulong handle, ulong entity, byte enabled);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_sprite_set_draw_mode(ulong handle, ulong entity, uint mode);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_sprite_get_state(ulong handle, ulong entity, IntPtr blob);
        // END GENERATED: tools/emit_bindings.py sprite
    }
}
