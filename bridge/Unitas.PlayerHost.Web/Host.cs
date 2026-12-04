using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.JavaScript;
using System.Runtime.Versioning;
using System.Text;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Tasks;
using Unitas.Bridge;
using Unitas.Bridge.Scripting;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace Unitas.PlayerHost.Web
{
    [SupportedOSPlatform("browser")]
    public static partial class Host
    {
        private const uint InputKey = (uint)KeyCode.Space;

        private const string CanvasId = "unitas-canvas";

        private const int AttachInvalidId = -4;

        private const int PointerStateBytes = 32;

        private const int PendingNameBytes = 1024;

        private const int OutputChannels = 2;

        private const uint MouseButtonUnsupported = uint.MaxValue;

        // The engine's gamepad surface maps the standard pad: sixteen buttons and six axes.
        private const uint GamepadButtonCount = 16;

        private const uint GamepadAxisCount = 6;

        // The axis value the engine's dead zone treats as the rest position.
        private const double GamepadAxisEpsilon = 1e-4;

        // The packaged game scripts' Update callbacks the engine dispatched in the browser.
        private static long _updateCallbackCount;

        private const int PrefsStoreOk = 0;

        private const int PrefsStoreQuotaExceeded = 1;

        private const int PrefsStorePermissionDenied = 2;

        private const int PrefsStoreIoError = 3;

        private static ulong _runtimeHandle;
        private static int _frameCount;
        private static int _presentStatus;
        private static ScriptExecution? _scriptExecution;
        private static HostSceneSync? _sceneSync;
        private static WebRuntimeObjectHost? _runtimeObjects;
        private static WebInputProvider? _input;
        private static bool _inputSystemUpdatedThisTick;

        // The browser window's focus and pause state the packaged scripts read.
        private static bool _isFocused = true;
        private static bool _isPaused;
        private static long _focusDeliveredCount;
        private static long _pauseDeliveredCount;

        // The scene facts are published once the boot finished and then every frame, so the
        // lane reads a fresh line while it waits for the facts to change.
        private static bool _bootFactsPublished;

        // The browser lane reads the scene facts from the console, so the host publishes them
        // when they change instead of writing a facts line every frame. The epochs count the
        // focus and pause calls, so a call that keeps the state publishes the facts again.
        private static long _focusEpoch;

        private static long _pauseEpoch;

        private static string _publishedFactsSignature = string.Empty;

        // The native runtime drives the scene's script lifecycle through these callbacks;
        // they stay rooted in static fields so the runtime can call them for the page's life.
        private static double _lastPointerX;
        private static double _lastPointerY;
        private static readonly byte[] PointerStateBuffer = new byte[PointerStateBytes];

        public static Task<int> Main()
        {
            return BootAsync();
        }

        [JSExport]
        public static int Tick(double deltaSeconds)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return -1;
            }

            _inputSystemUpdatedThisTick = false;
            double tickDeltaSeconds = WebFrameClock.TickDelta(deltaSeconds);
            int result = RuntimeInterop.unitas_runtime_tick(runtime, tickDeltaSeconds);
            if (result != 0)
            {
                return -1;
            }

            _presentStatus = RuntimeInterop.UnitasWebPresent(runtime);
            ReadNativePointer(runtime);
            EnsureInputSystemUpdatedForTick();
            _sceneSync?.SyncSimulatedTransforms();
            PumpFrame();
            _frameCount++;
            if (_bootFactsPublished)
            {
                PublishFrameFacts();
            }
            return _frameCount;
        }
        /// <summary>
        /// The frames a bound body moved; the lane reads it to prove the gameplay.
        /// </summary>
        [JSExport]
        public static int BodyMotionFrames()
        {
            return _sceneSync?.BodyMotionFrames ?? 0;
        }
        /// <summary>
        /// The browser window's focus state; the application host reports it to the scripts.
        /// </summary>
        public static bool IsWindowFocused => _isFocused;
        /// <summary>
        /// The browser player's pause state; the application host reports it to the scripts.
        /// </summary>
        public static bool IsWindowPaused => _isPaused;
        /// <summary>
        /// Installs the engine's providers for the browser: the input, physics and
        /// runtime-object surfaces the packaged scripts read.
        /// </summary>
        private static void InstallProviders(ulong runtime)
        {
            WebPhysicsProviders physics = new WebPhysicsProviders(runtime);
            _runtimeObjects = new WebRuntimeObjectHost(runtime);
            _input = new WebInputProvider(runtime);
            Input.Provider = _input;
            Physics.Provider = physics;
            Physics2D.Provider = physics;
            CharacterController.Provider = physics;
            MeshColliderProvider.Provider = physics;
            RuntimeObjectProvider.Current = _runtimeObjects;
            RuntimeObjectProvider.ScriptFactoryRegistrar = ScriptGlueRegistry.RegisterTypeFactory;
        }
        /// <summary>
        /// Pumps the once-per-tick input latch the desktop host runs before the scripts read
        /// the input state.
        /// </summary>
        private static void EnsureInputSystemUpdatedForTick()
        {
            if (_inputSystemUpdatedThisTick)
            {
                return;
            }
            _inputSystemUpdatedThisTick = true;
            UnityEngine.InputSystem.InputSystem.Update();
        }
        /// <summary>
        /// Pumps the coroutines, the scheduled invokes and the pending continuations with
        /// the desktop host's containment.
        /// </summary>
        private static void PumpFrame()
        {
            if (CoroutineScheduler.ActiveCount == 0
                && InvokeScheduler.ActiveCount == 0
                && UnitySynchronizationContext.PendingContinuationCount == 0)
            {
                return;
            }
            SceneManager.EnterCallbackScope();
            try
            {
                CoroutineScheduler.PumpFixed();
                CoroutineScheduler.PumpFrame();
                InvokeScheduler.PumpFrame();
                UnitySynchronizationContext.PumpFrame();
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                Debug.LogException(ex);
            }
            finally
            {
                SceneManager.ExitCallbackScope();
            }
        }
        /// <summary>
        /// Creates the managed script of a native script entity the runtime asked for.
        /// </summary>
        private static MonoBehaviour? CreateRuntimeScript(ulong entity, ulong guidHi, ulong guidLo)
        {
            ulong handle = _scriptExecution?.CreateScript(entity, guidHi, guidLo) ?? 0UL;
            return handle == 0UL ? null : _scriptExecution?.LastCreatedScript;
        }

        [JSExport]
        public static double[] MixAudio(int frames)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL || frames <= 0)
            {
                return Array.Empty<double>();
            }

            int samples = frames * OutputChannels;
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(
                runtime,
                (ulong)(samples * sizeof(float)));
            if (buffer == IntPtr.Zero)
            {
                return new double[samples];
            }

            ulong mixed = unitas_runtime_audio_mix(
                runtime,
                (ulong)frames,
                (ulong)buffer.ToInt64());
            float[] interleaved = new float[samples];
            int copy = (int)Math.Min(mixed * (ulong)OutputChannels, (ulong)samples);
            if (copy > 0)
            {
                Marshal.Copy(buffer, interleaved, 0, copy);
            }

            double[] output = new double[samples];
            for (int index = 0; index < copy; index++)
            {
                output[index] = interleaved[index];
            }

            return output;
        }

        [JSExport]
        public static int AttachAudio()
        {
            return RuntimeInterop.UnitasWebAttachAudio();
        }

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
        public static void OnMouseButton(int button, bool pressed)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return;
            }

            uint mouseButton = EngineMouseButton(button);
            if (mouseButton == MouseButtonUnsupported)
            {
                return;
            }

            RuntimeInterop.unitas_runtime_input_mouse_button_event(runtime, mouseButton, pressed ? 1U : 0U);
        }

        /// <summary>
        /// Tells the packaged scripts that the browser window gained or lost the focus. The
        /// delivery reaches the scripts through the same managed path the desktop host uses.
        /// </summary>
        [JSExport]
        public static void SetFocus(bool focused)
        {
            Interlocked.Increment(ref _focusEpoch);
            if (_isFocused == focused)
            {
                return;
            }

            _isFocused = focused;
            Application.RaiseFocusChanged(focused);
            if ((_scriptExecution?.DispatchApplicationFocus(focused) ?? 0) > 0)
            {
                Interlocked.Increment(ref _focusDeliveredCount);
            }
        }

        /// <summary>
        /// Tells the packaged scripts that the browser player paused or resumed.
        /// </summary>
        [JSExport]
        public static void SetPaused(bool paused)
        {
            Interlocked.Increment(ref _pauseEpoch);
            if (_isPaused == paused)
            {
                return;
            }

            _isPaused = paused;
            ulong runtime = _runtimeHandle;
            if (runtime != 0UL)
            {
                unitas_runtime_audio_set_paused(runtime, paused ? 1U : 0U);
            }
            Application.RaisePauseChanged(paused);
            if ((_scriptExecution?.DispatchApplicationPause(paused) ?? 0) > 0)
            {
                Interlocked.Increment(ref _pauseDeliveredCount);
            }
        }

        /// <summary>
        /// Tells the engine that a browser gamepad connected or disconnected.
        /// </summary>
        [JSExport]
        public static void OnGamepadConnected(bool connected)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return;
            }

            unitas_runtime_input_gamepad_set_connected(runtime, connected ? 1U : 0U);
        }

        /// <summary>
        /// Tells the engine that a browser gamepad button changed its pressed state.
        /// </summary>
        [JSExport]
        public static void OnGamepadButton(int button, bool pressed)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL || button < 0)
            {
                return;
            }

            unitas_runtime_input_gamepad_button_event(runtime, (uint)button, pressed ? 1U : 0U);
        }

        /// <summary>
        /// Tells the engine that a browser gamepad axis moved. The engine rejects a value
        /// that is not finite, so the page never hands it one.
        /// </summary>
        [JSExport]
        public static void OnGamepadAxis(int axis, double value)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL || axis < 0 || (uint)axis >= GamepadAxisCount || !double.IsFinite(value))
            {
                return;
            }

            unitas_runtime_input_gamepad_axis_event(runtime, (uint)axis, value);
        }

        [JSExport]
        public static int MouseButtonState(int button)
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return 0;
            }

            uint mouseButton = EngineMouseButton(button);
            if (mouseButton == MouseButtonUnsupported)
            {
                return 0;
            }

            return (int)RuntimeInterop.unitas_runtime_input_mouse_state(runtime, mouseButton);
        }

        [JSExport]
        public static int SetPreference(string key, string value)
        {
            try
            {
                PlayerPrefs.SetString(key, value);
                PlayerPrefs.Save();
                return PrefsStoreOk;
            }
            catch (PlayerPrefsException)
            {
                return 1;
            }
        }

        [JSExport]
        public static string GetPreference(string key)
        {
            return PlayerPrefs.GetString(key, string.Empty);
        }

        [JSExport]
        public static bool PrefsLoaded()
        {
            return PlayerPrefs.LastLoadState == PlayerPrefsLoadState.Loaded;
        }

        [JSExport]
        public static int SavePrefs()
        {
            try
            {
                PlayerPrefs.Save();
                return PrefsStoreOk;
            }
            catch (PlayerPrefsException)
            {
                return 1;
            }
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
            if (Application.Host is WebApplicationHost)
            {
                Application.Host = null;
            }
            RuntimeInterop.unitas_runtime_destroy(runtime);
        }

        [JSImport("UnitasWeb.host.sceneBytes", "main.js")]
        private static partial byte[] GetSceneBytes();

        [JSImport("UnitasWeb.host.sceneUrl", "main.js")]
        private static partial string GetSceneUrl();

        [JSImport("UnitasWeb.host.fetchBytesBase64", "main.js")]
        private static partial Task<string> FetchBytesBase64(string url);

        [JSImport("UnitasWeb.host.audioSilentFrames", "main.js")]
        private static partial double AudioSilentFrames();

        [JSImport("UnitasWeb.host.audioUnderflow", "main.js")]
        private static partial double AudioUnderflow();

        [JSImport("UnitasWeb.host.drainedFrames", "main.js")]
        private static partial double DrainedFrames();

        [JSImport("UnitasWeb.host.prefsRead", "main.js")]
        private static partial string? ReadBrowserPreferences();

        [JSExport]
        public static int PrefsLoadFailureReason()
        {
            return (int)PlayerPrefs.LastLoadFailureReason;
        }

        [JSImport("UnitasWeb.host.prefsWrite", "main.js")]
        private static partial int WriteBrowserPreferences(string content);

        // The browser runtime calls these from native code, so each callback travels as an
        // unmanaged function pointer. The browser runtime only builds a native to managed
        // transition for a method marked [UnmanagedCallersOnly], and the compiler only lets
        // such a method travel as a function pointer, so the engine receives the method
        // addresses directly instead of a marshalled delegate.

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static unsafe extern int unitas_runtime_set_script_callback(
            ulong runtime,
            uint slot,
            void* callback);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_audio_pending_stream_count(ulong handle);
        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_audio_pending_stream_entity(ulong handle, ulong index);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_audio_pending_stream_name(
            ulong handle,
            ulong index,
            ulong outBuffer);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_audio_load_music_bytes(
            ulong handle,
            ulong address,
            ulong length);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_audio_set_music(ulong handle, ulong entity, ulong stream);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_audio_play(ulong handle, ulong entity, uint oneShot);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_audio_mix(ulong handle, ulong frames, ulong outBuffer);

        // The gamepad exports are internal to Unitas.Bridge, so the web host declares its own P/Invokes.
        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_audio_set_paused(ulong handle, uint paused);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_input_gamepad_set_connected(ulong handle, uint connected);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_input_gamepad_button_event(ulong handle, uint button, uint pressed);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_input_gamepad_axis_event(ulong handle, uint axis, double value);

        private static async Task<int> BootAsync()
        {
            InstallBrowserPreferencesStore();
            byte[] sceneBytes = GetSceneBytes();
            if (sceneBytes.Length == 0)
            {
                await Console.Error.WriteLineAsync("the browser player received no cooked scene bytes").ConfigureAwait(true);
                return (int)PlayerHostStage.InvalidArgument;
            }

            ulong runtime = RuntimeInterop.unitas_runtime_new();
            if (runtime == 0UL)
            {
                await Console.Error.WriteLineAsync("The browser player could not create the engine runtime.").ConfigureAwait(true);
                return (int)PlayerHostStage.BootFailed;
            }

            _runtimeHandle = runtime;
            InstallProviders(runtime);
            Application.Host = new WebApplicationHost();
            RuntimeInterop.StartProfilerCapture();
            Console.WriteLine("unitas-canvas-attach " + AttachCanvas());

            // The packaged payload loads before the scene so the native scene's script
            // entities bind to managed scripts and the engine drives their lifecycle.
            ScriptExecution scripts = new ScriptExecution();
            _sceneSync = new HostSceneSync(scripts.LifecycleHost, runtime);
            _runtimeObjects?.SetScriptCreator(CreateRuntimeScript);
            await LoadPackagedScriptsAsync(scripts).ConfigureAwait(true);
            InstallScriptCallbacks(runtime, scripts);

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, (ulong)sceneBytes.Length);
            if (buffer == IntPtr.Zero)
            {
                await Console.Error.WriteLineAsync("The browser player could not allocate the native scene buffer.").ConfigureAwait(true);
                return FailBoot(runtime, (int)PlayerHostStage.BootFailed);
            }

            Marshal.Copy(sceneBytes, 0, buffer, sceneBytes.Length);
            int loadResult = RuntimeInterop.unitas_runtime_load_cooked_scene_bytes(
                runtime,
                buffer,
                (ulong)sceneBytes.Length);
            if (loadResult != 0)
            {
                await Console.Error.WriteLineAsync("the browser player could not load the cooked scene: " + ErrorMessage(runtime)).ConfigureAwait(true);
                return FailBoot(runtime, (int)PlayerHostStage.BootFailed);
            }

            await BindPendingStreamsAsync(runtime).ConfigureAwait(true);
            RuntimeInterop.UnitasWebAttachAudio();

            int rootCount = RuntimeInterop.unitas_runtime_root_count(runtime);
            if (Tick(0.0) < 0 || Tick(0.0) < 0)
            {
                await Console.Error.WriteLineAsync("The browser player could not advance a frame.").ConfigureAwait(true);
                return FailBoot(runtime, (int)PlayerHostStage.BootFailed);
            }

            ScriptExecutionResult scriptFacts = scripts.Result;
            PublishSceneFacts(rootCount, scriptFacts, GamepadConnected(), GamepadButtons(), GamepadAxes(),
                Interlocked.Read(ref _focusDeliveredCount), Interlocked.Read(ref _pauseDeliveredCount));
            _bootFactsPublished = true;
            return (int)PlayerHostStage.Ok;
        }

        /// <summary>
        /// Loads the packaged game scripts from the bundle's managed payload so the engine's
        /// script machinery can bind the packaged scene's script entities.
        /// </summary>
        private static async Task LoadPackagedScriptsAsync(ScriptExecution scripts)
        {
            string sceneUrl = GetSceneUrl() ?? string.Empty;
            try
            {
                byte[] game = await FetchManagedPayloadAsync(sceneUrl, ScriptExecution.GameAssemblyFileName).ConfigureAwait(true);
                byte[] glue = await FetchManagedPayloadAsync(sceneUrl, ScriptExecution.GlueAssemblyFileName).ConfigureAwait(true);
                scripts.Load(game, glue);
            }
            catch (Exception ex)
            {
                scripts.RecordFailure(ex.Message);
            }
        }

        /// <summary>
        /// Registers the engine's script callbacks with the native runtime so the packaged
        /// scene's script entities bind to managed scripts. The browser runtime calls these
        /// from native code, so they travel as unmanaged function pointers.
        /// </summary>
        private static unsafe void InstallScriptCallbacks(ulong runtime, ScriptExecution scripts)
        {
            _scriptExecution = scripts;
            unitas_runtime_set_script_callback(
                runtime,
                0,
                (delegate* unmanaged<ulong, ulong, ulong, ulong>)&OnCreateScript);
            unitas_runtime_set_script_callback(
                runtime,
                1,
                (delegate* unmanaged<ulong, void>)&OnAwake);
            unitas_runtime_set_script_callback(
                runtime,
                2,
                (delegate* unmanaged<ulong, void>)&OnOnEnable);
            unitas_runtime_set_script_callback(
                runtime,
                3,
                (delegate* unmanaged<ulong, void>)&OnStart);
            unitas_runtime_set_script_callback(
                runtime,
                4,
                (delegate* unmanaged<ulong, double, void>)&OnFixedUpdate);
            unitas_runtime_set_script_callback(
                runtime,
                5,
                (delegate* unmanaged<ulong, double, void>)&OnUpdate);
            unitas_runtime_set_script_callback(
                runtime,
                6,
                (delegate* unmanaged<ulong, double, void>)&OnLateUpdate);
            unitas_runtime_set_script_callback(
                runtime,
                7,
                (delegate* unmanaged<ulong, void>)&OnOnDisable);
            unitas_runtime_set_script_callback(
                runtime,
                8,
                (delegate* unmanaged<ulong, void>)&OnDestroy);
            unitas_runtime_set_script_callback(
                runtime,
                9,
                (delegate* unmanaged<ulong, ulong, uint, void>)&OnCollision);
            unitas_runtime_set_script_callback(
                runtime,
                10,
                (delegate* unmanaged<ulong, ulong, uint, void>)&OnTrigger);
        }

        [UnmanagedCallersOnly]
        private static ulong OnCreateScript(ulong entity, ulong guidHi, ulong guidLo)
        {
            try
            {
                ulong handle = _scriptExecution?.CreateScript(entity, guidHi, guidLo) ?? 0UL;
                if (handle != 0UL)
                {
                    _sceneSync?.MaterializePhysicsComponent(entity);
                }
                return handle;
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                // An exception crossing the unmanaged boundary aborts the browser
                // runtime, so a faulting script is reported and the boot continues.
                _scriptExecution?.RecordLifecycleFault("create script: " + ex.Message);
                return 0UL;
            }
        }

        [UnmanagedCallersOnly]
        private static void OnAwake(ulong handle)
        {
            GuardCallback(handle, static (scripts, id) => scripts.Awake(id));
        }

        [UnmanagedCallersOnly]
        private static void OnOnEnable(ulong handle)
        {
            GuardCallback(handle, static (scripts, id) => scripts.OnEnable(id));
        }

        [UnmanagedCallersOnly]
        private static void OnStart(ulong handle)
        {
            GuardCallback(handle, static (scripts, id) => scripts.Start(id));
        }

        // Runs a lifecycle callback behind the unmanaged boundary, where an exception
        // would abort the browser runtime instead of the one script that raised it.
        private static void GuardCallback(ulong handle, Action<ScriptExecution, ulong> callback)
        {
            ScriptExecution? scripts = _scriptExecution;
            if (scripts == null)
            {
                return;
            }

            try
            {
                callback(scripts, handle);
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                scripts.RecordLifecycleFault("lifecycle callback: " + ex.Message);
            }
        }

        // Runs a contact callback behind the unmanaged boundary, where an exception would
        // abort the browser runtime instead of the one script that raised it.
        private static void GuardContact(ulong entityA, ulong entityB, uint phase, Action<ScriptExecution, ulong, ulong, uint> callback)
        {
            ScriptExecution? scripts = _scriptExecution;
            if (scripts == null)
            {
                return;
            }

            try
            {
                callback(scripts, entityA, entityB, phase);
            }
            catch (Exception ex) when (ex is not OutOfMemoryException)
            {
                scripts.RecordLifecycleFault("lifecycle callback: " + ex.Message);
            }
        }

        // The native runtime calls the phase callback once per bound script, so the browser
        // host runs each script as the runtime reaches it; the native contract does not
        // need the desktop host's phase barrier.
        [UnmanagedCallersOnly]
        private static void OnFixedUpdate(ulong handle, double fixedDeltaSeconds)
        {
            GuardCallback(handle, static (scripts, id) => scripts.FixedUpdate(id));
        }

        [UnmanagedCallersOnly]
        private static void OnUpdate(ulong handle, double deltaSeconds)
        {
            GuardCallback(handle, static (scripts, id) =>
            {
                scripts.Update(id);
                Interlocked.Increment(ref _updateCallbackCount);
            });
        }

        [UnmanagedCallersOnly]
        private static void OnLateUpdate(ulong handle, double deltaSeconds)
        {
            GuardCallback(handle, static (scripts, id) => scripts.LateUpdate(id));
        }

        [UnmanagedCallersOnly]
        private static void OnOnDisable(ulong handle)
        {
            GuardCallback(handle, static (scripts, id) => scripts.OnDisable(id));
        }

        [UnmanagedCallersOnly]
        private static void OnDestroy(ulong handle)
        {
            GuardCallback(handle, static (scripts, id) => scripts.Destroy(id));
        }

        [UnmanagedCallersOnly]
        private static void OnCollision(ulong entityA, ulong entityB, uint phase)
        {
            GuardContact(entityA, entityB, phase, static (scripts, first, second, code) => scripts.Collision(first, second, code));
        }

        [UnmanagedCallersOnly]
        private static void OnTrigger(ulong entityA, ulong entityB, uint phase)
        {
            GuardContact(entityA, entityB, phase, static (scripts, first, second, code) => scripts.Trigger(first, second, code));
        }

        private static async Task<byte[]> FetchManagedPayloadAsync(string sceneUrl, string fileName)
        {
            string encoded = await FetchBytesBase64(ManagedPayloadUrl(sceneUrl, fileName)).ConfigureAwait(true);
            return string.IsNullOrEmpty(encoded)
                ? Array.Empty<byte>()
                : Convert.FromBase64String(encoded);
        }

        /// <summary>
        /// The bundle's managed payload sits beside the cooked payload of the data
        /// directory the scene url names.
        /// </summary>
        private static string ManagedPayloadUrl(string sceneUrl, string fileName)
        {
            const string cooked = "/Cooked/";
            int marker = sceneUrl.IndexOf(cooked, StringComparison.Ordinal);
            if (marker < 0)
            {
                return "Managed/" + fileName;
            }

            return string.Concat(sceneUrl.AsSpan(0, marker), "/Managed/", fileName);
        }

        private static async Task BindPendingStreamsAsync(ulong runtime)
        {
            ulong count = unitas_runtime_audio_pending_stream_count(runtime);
            if (count == 0UL)
            {
                return;
            }

            var pending = new (ulong Entity, string Name)[(int)count];
            for (ulong index = 0UL; index < count; index++)
            {
                ulong entity = unitas_runtime_audio_pending_stream_entity(runtime, index);
                string? name = ReadPendingStreamName(runtime, index);
                pending[(int)index] = (entity, name ?? string.Empty);
            }

            string sceneUrl = GetSceneUrl() ?? string.Empty;
            foreach ((ulong entity, string name) in pending)
            {
                if (entity == 0UL || name.Length == 0)
                {
                    continue;
                }

                await BindPendingStreamAsync(runtime, sceneUrl, entity, name).ConfigureAwait(true);
            }
        }

        private static async Task BindPendingStreamAsync(
            ulong runtime,
            string sceneUrl,
            ulong entity,
            string name)
        {
            string url = ArtifactUrl(sceneUrl, name);
            byte[] bytes;
            try
            {
                string encoded = await FetchBytesBase64(url).ConfigureAwait(true);
                bytes = string.IsNullOrEmpty(encoded)
                    ? Array.Empty<byte>()
                    : Convert.FromBase64String(encoded);
            }
            catch (Exception thrown)
            {
                await Console.Error.WriteLineAsync(
                    "the browser player could not fetch streamed audio " + url + ": " + thrown.Message).ConfigureAwait(true);
                return;
            }

            if (bytes.Length == 0)
            {
                return;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, (ulong)bytes.Length);
            if (buffer == IntPtr.Zero)
            {
                return;
            }

            Marshal.Copy(bytes, 0, buffer, bytes.Length);
            ulong stream = unitas_runtime_audio_load_music_bytes(
                runtime,
                (ulong)buffer.ToInt64(),
                (ulong)bytes.Length);
            if (stream == 0UL)
            {
                await Console.Error.WriteLineAsync("the browser player could not load streamed audio bytes for " + name).ConfigureAwait(true);
                return;
            }

            if (unitas_runtime_audio_set_music(runtime, entity, stream) != 0)
            {
                await Console.Error.WriteLineAsync("the browser player could not bind streamed audio " + name).ConfigureAwait(true);
                return;
            }

            unitas_runtime_audio_play(runtime, entity, 0U);
        }

        private static string? ReadPendingStreamName(ulong runtime, ulong index)
        {
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, PendingNameBytes);
            if (buffer == IntPtr.Zero)
            {
                return null;
            }

            if (unitas_runtime_audio_pending_stream_name(
                    runtime,
                    index,
                    (ulong)buffer.ToInt64()) != 0)
            {
                return null;
            }

            return Marshal.PtrToStringUTF8(buffer);
        }

        private static string ArtifactUrl(string sceneUrl, string artifactName)
        {
            const string cooked = "/Cooked/";
            int marker = sceneUrl.IndexOf(cooked, StringComparison.Ordinal);
            if (marker < 0)
            {
                return artifactName;
            }

            string dataRoot = sceneUrl.Substring(0, marker);
            if (artifactName.StartsWith("Cooked/", StringComparison.Ordinal))
            {
                return dataRoot + "/" + artifactName;
            }

            return dataRoot + cooked + artifactName.TrimStart('/');
        }

        private static void PublishSceneFacts(
            int rootCount,
            ScriptExecutionResult scripts,
            bool gamepadConnected,
            int[] gamepadButtons,
            (int Axis, double Value)[] gamepadAxes,
            long focusDeliveredCount,
            long pauseDeliveredCount)
        {
            string facts = SceneFacts.Build(
                rootCount,
                rootCount > 0,
                KeyState(),
                _presentStatus,
                NativeProfilerMs(),
                _frameCount,
                rootCount > 0,
                scripts.InitializedScriptCount,
                scripts.SceneBoundScriptCount,
                scripts.LifecycleFaultCount,
                scripts.FailureReason,
                scripts.LifecycleFailureReason,
                gamepadConnected,
                gamepadButtons,
                gamepadAxes,
                _isFocused,
                focusDeliveredCount,
                pauseDeliveredCount);
            JsonNode node = JsonNode.Parse(facts) ?? new JsonObject();
            node["scriptUpdateCount"] = Interlocked.Read(ref _updateCallbackCount);
            node["audioSilentFrames"] = (long)AudioSilentFrames();
            node["audioUnderflow"] = (long)AudioUnderflow();
            node["drainedFrames"] = (long)DrainedFrames();
            node["prefsLoaded"] = PrefsLoaded();
            node["prefsLoadFailureReason"] = PrefsLoadFailureReason();
            Console.WriteLine("unitas-scene-facts " + node.ToJsonString());
        }

        // The lane waits for the facts to change, so the host republishes them when the
        // state the lane reads changes, not on every frame.
        private static void PublishFrameFacts()
        {
            ulong runtime = _runtimeHandle;
            if (runtime == 0UL)
            {
                return;
            }

            bool gamepadConnected = GamepadConnected();
            int[] gamepadButtons = GamepadButtons();
            (int Axis, double Value)[] gamepadAxes = GamepadAxes();
            long focusDelivered = Interlocked.Read(ref _focusDeliveredCount);
            long pauseDelivered = Interlocked.Read(ref _pauseDeliveredCount);
            string signature = string.Join(
                "|",
                gamepadConnected,
                string.Join(",", gamepadButtons),
                string.Join(",", gamepadAxes),
                _isFocused,
                focusDelivered,
                pauseDelivered,
                Interlocked.Read(ref _focusEpoch),
                Interlocked.Read(ref _pauseEpoch));
            if (signature == _publishedFactsSignature)
            {
                return;
            }

            _publishedFactsSignature = signature;
            int rootCount = (int)RuntimeInterop.unitas_runtime_root_count(runtime);
            ScriptExecutionResult scripts = _scriptExecution?.Result
                ?? new ScriptExecutionResult(0, 0, 0, string.Empty, string.Empty);
            PublishSceneFacts(rootCount, scripts, gamepadConnected, gamepadButtons, gamepadAxes,
                focusDelivered, pauseDelivered);
        }

        // The gamepad facts report the managed input state the packaged scripts read, not
        // the page's view of the pad.
        private static bool GamepadConnected()
        {
            return _input?.IsGamepadConnected() ?? false;
        }

        private static int[] GamepadButtons()
        {
            List<int> buttons = new List<int>();
            for (uint button = 0; button < GamepadButtonCount; button++)
            {
                if (_input?.GetGamepadButton(button) == true)
                {
                    buttons.Add((int)button);
                }
            }

            return buttons.ToArray();
        }

        private static (int Axis, double Value)[] GamepadAxes()
        {
            List<(int Axis, double Value)> axes = new List<(int Axis, double Value)>();
            for (uint axis = 0; axis < GamepadAxisCount; axis++)
            {
                double value = _input?.GetGamepadAxis(axis) ?? 0.0;
                if (Math.Abs(value) > GamepadAxisEpsilon)
                {
                    axes.Add(((int)axis, value));
                }
            }

            return axes.ToArray();
        }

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

        private static uint EngineMouseButton(int browserButton)
        {
            switch (browserButton)
            {
                case 0: return 0U;
                case 1: return 2U;
                case 2: return 1U;
                default: return MouseButtonUnsupported;
            }
        }

        private static void InstallBrowserPreferencesStore()
        {
            PlayerPrefs.BrowserReadStore = ReadBrowserStore;
            PlayerPrefs.BrowserWriteStore = content => BrowserStoreFailure(WriteBrowserPreferences(content));
        }

        private static StorageFailureReason ReadBrowserStore(out string content)
        {
            content = string.Empty;
            string payload;
            try
            {
                payload = ReadBrowserPreferences() ?? string.Empty;
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine("the browser player could not read the PlayerPrefs store: " + ex.Message);
                return StorageFailureReason.IoError;
            }

            if (string.IsNullOrEmpty(payload))
            {
                Console.Error.WriteLine("the browser player read an empty PlayerPrefs store response");
                return StorageFailureReason.IoError;
            }

            try
            {
                JsonNode? root = JsonNode.Parse(payload);
                string state = root?["state"]?.GetValue<string>() ?? string.Empty;
                if (state == "ok")
                {
                    content = root?["content"]?.GetValue<string>() ?? string.Empty;
                    return StorageFailureReason.None;
                }

                if (state == "absent")
                {
                    return StorageFailureReason.None;
                }

                if (state == "denied")
                {
                    return StorageFailureReason.PermissionDenied;
                }

                Console.Error.WriteLine("the browser player read an unknown PlayerPrefs store state: " + state);
                return StorageFailureReason.IoError;
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine("the browser player read a malformed PlayerPrefs store response: " + ex.Message);
                return StorageFailureReason.IoError;
            }
        }

        private static StorageFailureReason BrowserStoreFailure(int code)
        {
            switch (code)
            {
                case PrefsStoreQuotaExceeded: return StorageFailureReason.QuotaExceeded;
                case PrefsStorePermissionDenied: return StorageFailureReason.PermissionDenied;
                case PrefsStoreIoError: return StorageFailureReason.IoError;
                default: return StorageFailureReason.None;
            }
        }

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
