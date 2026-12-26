using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py director
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_director_create(ulong handle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_destroy(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_play(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_pause(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_stop(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_evaluate(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern double unitas_runtime_director_get_time(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_set_time(ulong handle, ulong directorId, double time);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern double unitas_runtime_director_get_duration(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_get_state(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_get_wrap_mode(ulong handle, ulong directorId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_director_set_wrap_mode(ulong handle, ulong directorId, int wrapMode);
        // END GENERATED: tools/emit_bindings.py director
    }
}
