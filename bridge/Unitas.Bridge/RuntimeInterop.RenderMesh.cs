using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py render-mesh
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_render_mesh_create_with_uvs(
            ulong handle,
            IntPtr positions,
            uint positionCount,
            IntPtr normals,
            uint normalCount,
            IntPtr indices,
            uint indexCount,
            IntPtr uvs,
            uint uvCount,
            uint indexFormat);
        // END GENERATED: tools/emit_bindings.py render-mesh
    }
}
