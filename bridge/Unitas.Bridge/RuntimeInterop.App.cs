using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py abi-app
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_company_name(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_product_name(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_project_version(ulong runtime);
        // END GENERATED: tools/emit_bindings.py abi-app

        // BEGIN GENERATED: tools/emit_bindings.py abi-jobs-app
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_script_index_build(ulong runtime, IntPtr address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_resources_scan(ulong runtime, IntPtr address, ulong length);
        // END GENERATED: tools/emit_bindings.py abi-jobs-app
    }
}
