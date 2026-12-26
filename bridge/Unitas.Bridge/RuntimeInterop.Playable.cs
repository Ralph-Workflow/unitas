using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_playable_graph_create(ulong handle, UIntPtr nameAddress, ulong nameLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_playable_graph_destroy(ulong handle, ulong graphId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_playable_graph_play(ulong handle, ulong graphId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_playable_graph_stop(ulong handle, ulong graphId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_playable_graph_is_playing(ulong handle, ulong graphId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_playable_graph_evaluate(ulong handle, ulong graphId, double deltaSeconds);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_playable_graph_set_time_update_mode(ulong handle, ulong graphId, uint mode);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_playable_create_clip(ulong handle, ulong graphId, UIntPtr clipAddress, ulong clipLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_playable_create_mixer(ulong handle, ulong graphId, uint inputCount);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_playable_connect(ulong handle, ulong graphId, ulong srcId, uint srcPort, ulong dstId, uint dstPort, double weight);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_playable_set_input_weight(ulong handle, ulong graphId, ulong dstId, uint dstPort, double weight);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_playable_create_animation_output(ulong handle, ulong graphId, UIntPtr nameAddress, ulong nameLength, ulong srcId, ulong targetEntity);
    }
}
