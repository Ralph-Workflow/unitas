using System;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.JavaScript;
using System.Runtime.Versioning;
using System.Text;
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

        [JSImport("UnitasWeb.host.sceneText", "main.js")]
        private static partial string GetSceneText();

        private static int Boot()
        {
            string sceneText = GetSceneText();
            if (string.IsNullOrEmpty(sceneText))
            {
                Console.Error.WriteLine("The browser player received no scene text.");
                return (int)PlayerHostStage.InvalidArgument;
            }

            byte[] sceneBytes = Encoding.UTF8.GetBytes(sceneText);
            ulong runtime = RuntimeInterop.unitas_runtime_new();
            if (runtime == 0UL)
            {
                Console.Error.WriteLine("The browser player could not create the engine runtime.");
                return (int)PlayerHostStage.BootFailed;
            }

            _runtimeHandle = runtime;
            // Claim the browser audio output early: the first frames already
            // push mixed audio, and a later user gesture still resumes a
            // suspended context through the existing worklet path.
            _ = RuntimeInterop.UnitasWebAttachAudio(runtime);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, (ulong)sceneBytes.Length);
            if (buffer == IntPtr.Zero)
            {
                Console.Error.WriteLine("The browser player could not allocate the native scene buffer.");
                return (int)PlayerHostStage.BootFailed;
            }

            Marshal.Copy(sceneBytes, 0, buffer, sceneBytes.Length);
            // The scene arrives over HTTP, not from a filesystem: load it from
            // memory rather than treating the bytes as a path.
            int loadResult = RuntimeInterop.unitas_runtime_load_scene_bytes(runtime, buffer, (ulong)sceneBytes.Length);
            if (loadResult != 0)
            {
                Console.Error.WriteLine("The browser player could not load the scene: " + ErrorMessage(runtime));
                return (int)PlayerHostStage.BootFailed;
            }

            int sceneCount = RuntimeInterop.unitas_runtime_scene_count(runtime);
            double inputStateBefore;
            double inputStateAfter;
            bool framed = InputProbe.Observe(
                () => RuntimeInterop.unitas_runtime_input_key_event(runtime, InputKey, 1U),
                () => Tick(0.0) >= 0,
                () => RuntimeInterop.unitas_runtime_input_key_state(runtime, InputKey),
                out inputStateBefore,
                out inputStateAfter);
            if (!framed)
            {
                Console.Error.WriteLine("The browser player could not advance a frame.");
                return (int)PlayerHostStage.BootFailed;
            }

            string facts = SceneFacts.Build(
                sceneCount,
                sceneCount > 0,
                inputStateBefore,
                inputStateAfter,
                _frameCount,
                true);
            Console.WriteLine("unitas-scene-facts " + facts);
            return (int)PlayerHostStage.Ok;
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
