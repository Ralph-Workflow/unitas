using System;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Unitas.PlayerHost.Web.Tests
{
    /// The web input provider against the native runtime ABI: an injected key
    /// event must read back as a held key with a down edge, and the matching
    /// release must read back as an up edge. The P/Invokes live here because
    /// the test project does not compile the native runtime; the test skips
    /// with a printed SKIP line when no native library can be resolved in the
    /// sandbox, and the exit status stays 0 in that case.
    public static class WebInputProviderTests
    {
        private const string LibraryName = "unitas_runtime";

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_new();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_input_key_event(ulong runtime, uint key, uint pressed);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_tick(ulong runtime, double deltaSeconds);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_destroy(ulong runtime);

        public static void Run()
        {
            ImplementsIInputProvider();
            NullOrEmptyAxisAndButtonNamesReturnFalse();
            NegativeMouseButtonReturnsFalse();

            string? libraryPath = ResolveNativeLibrary();
            if (libraryPath == null)
            {
                Console.WriteLine(
                    "SKIP: no native runtime library resolved in this sandbox (UNITAS_RUNTIME_LIBRARY="
                    + (Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY") ?? "<unset>")
                    + "); the web input provider native test did not run");
                return;
            }

            InstallResolver(libraryPath);
            ZeroRuntimeHandleReadsDefaults();
            InjectedKeyEventsSurfaceAsHeldAndEdgeStates();
        }

        private static void ImplementsIInputProvider()
        {
            IInputProvider provider = new WebInputProvider(0UL);
            Check.That("WebInputProvider implements IInputProvider", provider != null);
        }

        private static void NullOrEmptyAxisAndButtonNamesReturnFalse()
        {
            var provider = new WebInputProvider(0UL);
            Check.That("TryGetAxis rejects empty name", !provider.TryGetAxis(string.Empty, out float axisValue) && axisValue == 0f);
            Check.That("TryGetAxisRaw rejects empty name", !provider.TryGetAxisRaw(string.Empty, out float rawValue) && rawValue == 0f);
            Check.That("TryGetInjectedAxis rejects empty name", !provider.TryGetInjectedAxis(string.Empty, out float injectedValue) && injectedValue == 0f);
            Check.That("TryGetButton rejects empty name", !provider.TryGetButton(string.Empty, out bool buttonValue) && !buttonValue);
            Check.That("TryGetButtonDown rejects empty name", !provider.TryGetButtonDown(string.Empty, out bool downValue) && !downValue);
            Check.That("TryGetButtonUp rejects empty name", !provider.TryGetButtonUp(string.Empty, out bool upValue) && !upValue);
        }

        private static void NegativeMouseButtonReturnsFalse()
        {
            var provider = new WebInputProvider(0UL);
            Check.That("GetMouseButton rejects negative index", !provider.GetMouseButton(-1));
            Check.That("GetMouseButtonDown rejects negative index", !provider.GetMouseButtonDown(-1));
            Check.That("GetMouseButtonUp rejects negative index", !provider.GetMouseButtonUp(-1));
        }

        private static void ZeroRuntimeHandleReadsDefaults()
        {
            var provider = new WebInputProvider(0UL);
            Check.That("a zero runtime handle reports no key down", !provider.GetKey(KeyCode.Space));
            Check.That("a zero runtime handle reports no key down edge", !provider.GetKeyDown(KeyCode.Space));
            Check.That("a zero runtime handle reports no key up edge", !provider.GetKeyUp(KeyCode.Space));
            Check.That("a zero runtime handle reports no mouse button", !provider.GetMouseButton(0));
            Vector3 pointer = provider.GetMousePosition();
            Check.That("a zero runtime handle reports the zero pointer", pointer.x == 0f && pointer.y == 0f);
            Vector3 pointerDelta = provider.GetMousePositionDelta();
            Check.That("a zero runtime handle reports the zero pointer delta", pointerDelta.x == 0f && pointerDelta.y == 0f);
            Vector3 scrollDelta = provider.GetMouseScrollDelta();
            Check.That("a zero runtime handle reports the zero scroll delta", scrollDelta.x == 0f && scrollDelta.y == 0f);
            Check.That("a zero runtime handle reports no gamepad", !provider.IsGamepadConnected());
            Check.That("a zero runtime handle reports the zero gamepad axis", provider.GetGamepadAxis(0) == 0f);
        }

        private static void InjectedKeyEventsSurfaceAsHeldAndEdgeStates()
        {
            ulong runtime = unitas_runtime_new();
            Check.That("the web input provider runtime handle is created", runtime != 0UL);
            if (runtime == 0UL)
            {
                return;
            }

            try
            {
                var provider = new WebInputProvider(runtime);
                const uint key = (uint)KeyCode.Space;

                Check.Equal("the key press event is accepted", 0, unitas_runtime_input_key_event(runtime, key, 1));
                // The runtime applies queued key events on a frame boundary and its
                // first tick only initializes the scene, so the press edge lands on
                // the second tick.
                Check.Equal("the priming tick succeeds", 0, unitas_runtime_tick(runtime, 0.016));
                Check.Equal("the tick that applies the press succeeds", 0, unitas_runtime_tick(runtime, 0.016));

                Check.That("the pressed key is held", provider.GetKey(KeyCode.Space));
                Check.That("the pressed key reports the down edge", provider.GetKeyDown(KeyCode.Space));
                Check.That("the pressed key reports no up edge", !provider.GetKeyUp(KeyCode.Space));

                Check.Equal("the key release event is accepted", 0, unitas_runtime_input_key_event(runtime, key, 0));
                Check.Equal("the tick that applies the release succeeds", 0, unitas_runtime_tick(runtime, 0.016));

                Check.That("the released key is no longer held", !provider.GetKey(KeyCode.Space));
                Check.That("the released key reports no down edge", !provider.GetKeyDown(KeyCode.Space));
                Check.That("the released key reports the up edge", provider.GetKeyUp(KeyCode.Space));
            }
            finally
            {
                unitas_runtime_destroy(runtime);
            }
        }

        private static string? ResolveNativeLibrary()
        {
            string? configured = Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY");
            if (!string.IsNullOrEmpty(configured))
            {
                return NativeLibrary.TryLoad(configured, out _) ? configured : null;
            }

            string fileName = OperatingSystem.IsWindows() ? "unitas_runtime.dll"
                : OperatingSystem.IsMacOS() ? "libunitas_runtime.dylib"
                : "libunitas_runtime.so";
            return NativeLibrary.TryLoad(fileName, out _) ? fileName : null;
        }

        private static void InstallResolver(string libraryPath)
        {
            try
            {
                NativeLibrary.SetDllImportResolver(
                    typeof(WebInputProviderTests).Assembly,
                    (libraryName, assembly, searchPath) => libraryName == LibraryName
                        ? NativeLibrary.Load(libraryPath)
                        : IntPtr.Zero);
            }
            catch (InvalidOperationException)
            {
                // Another test class already installed the resolver for this assembly.
            }
        }
    }
}
