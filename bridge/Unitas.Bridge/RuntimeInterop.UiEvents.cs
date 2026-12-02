using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_ui_events_poll(
            ulong handle,
            ulong eventsPtr,
            ulong capacity);
        // END GENERATED: tools/emit_bindings.py
    }
}
