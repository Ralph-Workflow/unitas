using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py physics-settings-3d
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_sync_transforms_3d(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics_set_auto_sync_transforms(ulong runtime, uint autoSync);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics_get_auto_sync_transforms(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics_set_queries_hit_triggers(ulong runtime, uint autoSync);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics_get_queries_hit_triggers(ulong runtime);
        // END GENERATED: tools/emit_bindings.py physics-settings-3d

        // BEGIN GENERATED: tools/emit_bindings.py physics-settings-2d
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_sync_transforms_2d(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics2d_set_auto_sync_transforms(ulong runtime, uint autoSync);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics2d_get_auto_sync_transforms(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics2d_set_queries_hit_triggers(ulong runtime, uint autoSync);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics2d_get_queries_hit_triggers(ulong runtime);
        // END GENERATED: tools/emit_bindings.py physics-settings-2d
    }
}
