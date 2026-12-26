using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py skinning
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_skinned_mesh_create(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_skinned_mesh_destroy(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_skinned_mesh_get_shared_mesh(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_skinned_mesh_set_shared_mesh(ulong handle, ulong entity, ulong meshHandle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_skinned_mesh_get_root_bone(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_skinned_mesh_set_root_bone(ulong handle, ulong entity, ulong rootBone);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_skinned_mesh_get_bone_count(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_skinned_mesh_get_bone(ulong handle, ulong entity, int index);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_skinned_mesh_set_bones(ulong handle, ulong entity, UIntPtr bonesAddress, int count);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_skinned_mesh_get_update_when_offscreen(ulong handle, ulong entity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_skinned_mesh_set_update_when_offscreen(ulong handle, ulong entity, int value);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern float unitas_runtime_skinned_mesh_get_blend_shape_weight(ulong handle, ulong entity, int index);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_skinned_mesh_set_blend_shape_weight(ulong handle, ulong entity, int index, float weight);
        // END GENERATED: tools/emit_bindings.py skinning
    }
}
