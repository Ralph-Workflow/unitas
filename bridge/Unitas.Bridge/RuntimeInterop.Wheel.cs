using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py wheel
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_wheel_create(ulong runtime, ulong entity, ulong inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_wheel_append_at(ulong runtime, ulong entity, ulong inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_wheel_configure_at(ulong runtime, ulong entity, UIntPtr index, ulong inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_wheel_desc_at(ulong runtime, ulong entity, UIntPtr index, ulong outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_wheel_state_at(ulong runtime, ulong entity, UIntPtr index, ulong outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_wheel_pose_at(ulong runtime, ulong entity, UIntPtr index, ulong outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_wheel_count(ulong runtime, ulong entity, ulong outBuffer);
        // END GENERATED: tools/emit_bindings.py wheel
    }
}
