using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_start_host(ulong handle, uint port, uint maxClients);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_start_server(ulong handle, uint port, uint maxClients);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_start_client(ulong handle, uint port);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_shutdown(ulong handle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern long unitas_runtime_net_spawn(ulong handle, ulong prefabId, ulong ownerClientId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_despawn(ulong handle, ulong networkId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_set_ownership(ulong handle, ulong networkId, ulong ownerClientId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_set_variable(ulong handle, ulong networkId, uint varId, ulong address, uint len);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_get_variable(ulong handle, ulong networkId, uint varId, ulong outPtr, ulong outLen);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_send_rpc(ulong handle, ulong networkId, uint rpcId, long targetClientId, ulong address, uint len);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_poll_event(ulong handle, ulong outKind, ulong outA, ulong outB, ulong outPtr, ulong outLen);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_set_sim_profile(ulong handle, ulong delayMs, ulong jitterMs, float lossRate, float duplicationRate);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_net_tick(ulong handle, double nowSeconds);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_net_local_client_id(ulong handle);
    }
}
