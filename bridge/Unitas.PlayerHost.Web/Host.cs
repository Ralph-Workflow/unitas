using System;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.JavaScript;
using System.Runtime.Versioning;
using System.Text;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.PlayerHost.Web
{
    [SupportedOSPlatform("browser")]
    public static partial class Host
    {
        private const uint InputKey = (uint)KeyCode.Space;

        private const string CanvasId = "unitas-canvas";

        // The native codes the canvas attach reports (see web_presenter.rs).
        private const int AttachInvalidId = -4;

        // The pointer readback ABI writes four doubles into the runtime's path
        // buffer: x, y, dx, dy.
        private const int PointerStateBytes = 32;

        private static ulong _runtimeHandle;
        private static int _frameCount;
        private static int _presentStatus;
        private static double _lastPointerX;
        private static double _lastPointerY;
        private static readonly byte[] PointerStateBuffer = new byte[PointerStateBytes];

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

            _presentStatus = RuntimeInterop.UnitasWebPresent(runtime);

            // The engine applies the queued pointer move in the tick, so the
            // published pointer is the state the runtime holds after the frame.
            ReadNativePointer(runtime);

            _frameCount++;
            return _frameCount;
        }

        // The runtime owns the input state; the page only forwards the DOM
        // events it observes.
        [JSExport]
        public static void OnKey(int code, bool pressed)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return;
            }

            uint key = EngineKey(code);
            if (key == 0U)
            {
                return;
            }

            RuntimeInterop.unitas_runtime_input_key_event(runtime, key, pressed ? 1U : 0U);
        }

        [JSExport]
        public static void OnPointerMove(double x, double y)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return;
            }

            RuntimeInterop.unitas_runtime_input_pointer_move(runtime, x, y);
            ReadNativePointer(runtime);
        }

        [JSExport]
        public static int KeyState()
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return 0;
            }

            return (int)RuntimeInterop.unitas_runtime_input_key_state(runtime, InputKey);
        }

        [JSExport]
        public static double LastPointerX()
        {
            return _lastPointerX;
        }

        [JSExport]
        public static double LastPointerY()
        {
            return _lastPointerY;
        }

        [JSExport]
        public static int PresentStatus()
        {
            return _presentStatus;
        }

        [JSExport]
        public static double NativeProfilerMs()
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return 0.0;
            }

            return RuntimeInterop.unitas_runtime_profiler_total_ms(runtime);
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
            RuntimeInterop.StartProfilerCapture();

            // The canvas the page created is the presenter's surface; a failed
            // attach is published and never fails the boot.
            Console.WriteLine("unitas-canvas-attach " + AttachCanvas());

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

            // The runtime's first tick initializes the pending scripts and does
            // not run the player loop, so the second tick is the first frame the
            // loop drives.
            if (Tick(0.0) < 0 || Tick(0.0) < 0)
            {
                Console.Error.WriteLine("The browser player could not advance a frame.");
                return FailBoot(runtime, (int)PlayerHostStage.BootFailed);
            }

            string facts = SceneFacts.Build(
                rootCount,
                rootCount > 0,
                KeyState(),
                _presentStatus,
                NativeProfilerMs(),
                _frameCount,
                true);
            Console.WriteLine("unitas-scene-facts " + facts);
            return (int)PlayerHostStage.Ok;
        }

        // The published pointer is the engine's own state: the runtime writes
        // it into its path buffer and the page reads that buffer back.
        private static void ReadNativePointer(ulong runtime)
        {
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, PointerStateBytes);
            if (buffer == IntPtr.Zero)
            {
                return;
            }

            if (RuntimeInterop.unitas_runtime_input_pointer(runtime, buffer) != 0)
            {
                return;
            }

            Marshal.Copy(buffer, PointerStateBuffer, 0, PointerStateBytes);
            _lastPointerX = BitConverter.ToDouble(PointerStateBuffer, 0);
            _lastPointerY = BitConverter.ToDouble(PointerStateBuffer, 8);
        }

        // The native presenter reads the canvas id from its own id buffer, so
        // the id is copied there and the buffer's own address is attached.
        private static int AttachCanvas()
        {
            byte[] id = Encoding.UTF8.GetBytes(CanvasId);
            UIntPtr capacity = RuntimeInterop.UnitasWebCanvasIdCapacity();
            if (capacity.ToUInt64() < (ulong)id.Length)
            {
                return AttachInvalidId;
            }

            IntPtr buffer = RuntimeInterop.UnitasWebCanvasIdBuffer();
            if (buffer == IntPtr.Zero)
            {
                return AttachInvalidId;
            }

            Marshal.Copy(id, 0, buffer, id.Length);
            return RuntimeInterop.UnitasWebAttachCanvas(buffer, (UIntPtr)(nuint)id.Length);
        }

        // The DOM key code to the engine key number; zero is no key. The DOM
        // reports the legacy codes and the uppercase letters, the engine keys
        // are the Unity numbers and the lowercase letters.
        private static uint EngineKey(int code)
        {
            if (code >= 65 && code <= 90)
            {
                return (uint)(code + 32);
            }

            if (code >= 48 && code <= 57)
            {
                return (uint)code;
            }

            switch (code)
            {
                case 8: return (uint)KeyCode.Backspace;
                case 9: return (uint)KeyCode.Tab;
                case 13: return (uint)KeyCode.Return;
                case 16: return (uint)KeyCode.LeftShift;
                case 17: return (uint)KeyCode.LeftControl;
                case 18: return (uint)KeyCode.LeftAlt;
                case 27: return (uint)KeyCode.Escape;
                case 32: return (uint)KeyCode.Space;
                case 37: return (uint)KeyCode.LeftArrow;
                case 38: return (uint)KeyCode.UpArrow;
                case 39: return (uint)KeyCode.RightArrow;
                case 40: return (uint)KeyCode.DownArrow;
                case 46: return (uint)KeyCode.Delete;
                default: return 0U;
            }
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
