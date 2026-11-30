using System;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.JavaScript;
using System.Runtime.Versioning;
using Unitas.Bridge;

namespace Unitas.PlayerHost.Web
{
    [SupportedOSPlatform("browser")]
    public static partial class Host
    {
        private const uint InputKey = 32;

        private static ulong _runtimeHandle;
        private static int _frameCount;

        public static int Main()
        {
            return Boot();
        }

        [JSExport]
        public static int Tick(double deltaSeconds)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return -1;
            }

            int result = RuntimeInterop.unitas_runtime_tick(runtime, deltaSeconds);
            if (result != 0)
            {
                return -1;
            }

            // The browser producer owns the frame's audio transport mix: the
            // Rust side defers during the tick's UpdateAudio and this push
            // renders the frame budget at the browser rate. A suspended or
            // missing output leaves the clock with the runtime's own mix.
            RuntimeInterop.UnitasWebFrameAudio(runtime, deltaSeconds);

            _frameCount++;
            return _frameCount;
        }

        [JSExport]
        public static void Shutdown()
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return;
            }

            _runtimeHandle = 0UL;
            RuntimeInterop.unitas_runtime_destroy(runtime);
        }

        [JSImport("UnitasWeb.host.sceneBytes", "main.js")]
        private static partial byte[] GetSceneBytes();

        private static int Boot()
        {
            byte[] sceneBytes = GetSceneBytes();
            if (sceneBytes.Length == 0)
            {
                Console.Error.WriteLine("the browser player received no cooked scene bytes");
                return (int)PlayerHostStage.InvalidArgument;
            }

            ulong runtime = RuntimeInterop.unitas_runtime_new();
            if (runtime == 0UL)
            {
                Console.Error.WriteLine("The browser player could not create the engine runtime.");
                return (int)PlayerHostStage.BootFailed;
            }

            _runtimeHandle = runtime;
            // The merged wasm module links no-op stubs for the audio output's
            // web-sys imports, so constructing it would abort the module; the
            // per-frame audio push reports the missing output and leaves the
            // clock with the runtime's own mix until real imports ship.
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, (ulong)sceneBytes.Length);
            if (buffer == IntPtr.Zero)
            {
                Console.Error.WriteLine("The browser player could not allocate the native scene buffer.");
                return FailBoot(runtime, (int)PlayerHostStage.BootFailed);
            }

            Marshal.Copy(sceneBytes, 0, buffer, sceneBytes.Length);
            // The cooked payload arrives over HTTP, not from a filesystem: load
            // it through the cooked artifact ABI rather than treating the bytes
            // as a path or a raw text scene.
            int loadResult = RuntimeInterop.unitas_runtime_load_cooked_scene_bytes(runtime, buffer, (ulong)sceneBytes.Length);
            if (loadResult != 0)
            {
                Console.Error.WriteLine("the browser player could not load the cooked scene: " + ErrorMessage(runtime));
                return FailBoot(runtime, (int)PlayerHostStage.BootFailed);
            }

            int rootCount = RuntimeInterop.unitas_runtime_root_count(runtime);
            double inputStateBefore;
            double inputStateAfter;
            bool framed = InputProbe.Observe(
                () => RuntimeInterop.unitas_runtime_input_key_event(runtime, InputKey, 1U),
                () =>
                {
                    // The runtime's first tick initializes pending scripts and
                    // does not run the player loop, so the queued event only
                    // synchronizes into the input state on the next tick.
                    if (Tick(0.0) < 0)
                    {
                        return false;
                    }
                    return Tick(0.0) >= 0;
                },
                () => RuntimeInterop.unitas_runtime_input_key_state(runtime, InputKey),
                out inputStateBefore,
                out inputStateAfter);
            if (!framed)
            {
                Console.Error.WriteLine("The browser player could not advance a frame.");
                return FailBoot(runtime, (int)PlayerHostStage.BootFailed);
            }

            string facts = SceneFacts.Build(
                rootCount,
                rootCount > 0,
                inputStateBefore,
                inputStateAfter,
                _frameCount,
                true);
            Console.WriteLine("unitas-scene-facts " + facts);
            return (int)PlayerHostStage.Ok;
        }

        // Every failure after unitas_runtime_new succeeded must release the
        // native runtime before the boot stage code is returned.
        private static int FailBoot(ulong runtime, int stage)
        {
            RuntimeInterop.unitas_runtime_destroy(runtime);
            _runtimeHandle = 0UL;
            return stage;
        }

        private static string ErrorMessage(ulong runtime)
        {
            IntPtr pointer = RuntimeInterop.unitas_runtime_error_message(runtime);
            if (pointer == IntPtr.Zero)
            {
                return "no error detail";
            }

            return Marshal.PtrToStringUTF8(pointer) ?? "no error detail";
        }
    }
}
