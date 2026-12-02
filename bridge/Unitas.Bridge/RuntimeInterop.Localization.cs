using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_localization_load_bundle(
            ulong handle,
            ulong blobPtr,
            ulong blobLen);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_localization_set_locale(
            ulong handle,
            ulong blobPtr,
            ulong blobLen);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern long unitas_runtime_localization_get_locale(ulong handle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern long unitas_runtime_localization_get_localized_string(
            ulong handle,
            ulong blobPtr,
            ulong blobLen);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern long unitas_runtime_localization_format_string(
            ulong handle,
            ulong blobPtr,
            ulong blobLen);
        // END GENERATED: tools/emit_bindings.py
    }
}
