using System;
using System.Runtime.InteropServices;

namespace Unitas.PlayerHost.Web.Tests
{
    /// The browser boot ABI against a real native runtime library: a corrupt
    /// cooked payload must fail the load without poisoning the runtime, and
    /// the destroy call must still succeed afterwards. The P/Invokes live here
    /// because the test project does not compile Unitas.Bridge. The test
    /// skips with a printed SKIP line when no native library can be resolved
    /// in the sandbox; the exit status stays 0 in that case.
    public static class HostInteropTests
    {
        private const string LibraryName = "unitas_runtime";

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_new();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr unitas_runtime_path_buffer(ulong runtime, ulong capacity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_load_cooked_scene_bytes(ulong runtime, IntPtr address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_destroy(ulong runtime);

        private static bool _resolverInstalled;

        public static void Run()
        {
            string? libraryPath = Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY");
            if (string.IsNullOrEmpty(libraryPath))
            {
                if (!DefaultLibraryResolves())
                {
                    Console.WriteLine(
                        "SKIP: no native runtime library resolved in this sandbox (UNITAS_RUNTIME_LIBRARY="
                        + (libraryPath ?? "<unset>")
                        + "); the host interop test did not run");
                    return;
                }

                libraryPath = LibraryName;
            }

            if (!NativeLibrary.TryLoad(libraryPath, out IntPtr library))
            {
                Console.WriteLine(
                    "SKIP: the native runtime library could not be loaded from "
                    + libraryPath
                    + "; the host interop test did not run");
                return;
            }

            InstallResolver();
            CorruptPayloadFailsTheLoadAndLeavesTheRuntimeDestroyable();
        }

        private static void InstallResolver()
        {
            if (_resolverInstalled)
            {
                return;
            }

            _resolverInstalled = true;
            NativeLibrary.SetDllImportResolver(
                typeof(HostInteropTests).Assembly,
                (libraryName, assembly, searchPath) =>
                {
                    if (libraryName != LibraryName)
                    {
                        return IntPtr.Zero;
                    }

                    string? configured = Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY");
                    return string.IsNullOrEmpty(configured) || !NativeLibrary.TryLoad(configured, out IntPtr handle)
                        ? IntPtr.Zero
                        : handle;
                });
        }

        private static bool DefaultLibraryResolves()
        {
            string fileName = OperatingSystem.IsWindows() ? "unitas_runtime.dll"
                : OperatingSystem.IsMacOS() ? "libunitas_runtime.dylib"
                : "libunitas_runtime.so";
            return NativeLibrary.TryLoad(fileName, out _);
        }

        private static void CorruptPayloadFailsTheLoadAndLeavesTheRuntimeDestroyable()
        {
            ulong runtime = unitas_runtime_new();
            Check.That("the interop runtime handle is created", runtime != 0);
            if (runtime == 0UL)
            {
                return;
            }

            bool destroyed = false;
            try
            {
                // Deliberately not a cooked artifact: the decoder must reject it.
                byte[] payload = { 0x75, 0x6E, 0x69, 0x74, 0x61, 0x73, 0x2D, 0x63, 0x6F, 0x72, 0x72, 0x75, 0x70, 0x74 };
                IntPtr buffer = unitas_runtime_path_buffer(runtime, (ulong)payload.Length);
                Check.That("the interop scene buffer is allocated", buffer != IntPtr.Zero);
                if (buffer == IntPtr.Zero)
                {
                    return;
                }

                Marshal.Copy(payload, 0, buffer, payload.Length);
                // Any non-zero return is acceptable evidence that the decoder
                // rejected the corrupt payload.
                int loadResult = unitas_runtime_load_cooked_scene_bytes(runtime, buffer, (ulong)payload.Length);
                Check.That("the corrupt cooked payload fails the load", loadResult != 0);
                int destroyResult = unitas_runtime_destroy(runtime);
                Check.Equal("the runtime is still destroyable after the failed load", 0, destroyResult);
                destroyed = true;
            }
            finally
            {
                if (!destroyed)
                {
                    unitas_runtime_destroy(runtime);
                }
            }
        }
    }
}
