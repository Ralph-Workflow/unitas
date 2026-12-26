using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        public const string LibraryName = "unitas_runtime";

        public const string BrowserLibraryName = "unitas_runtime";

        public const int QueryRecordSize = 64;
        public const int QueryRecord2DSize = 32;

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate ulong CreateScriptCallback(ulong entity, ulong guidHi, ulong guidLo);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void AwakeCallback(ulong scriptHandle);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void OnEnableCallback(ulong scriptHandle);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void StartCallback(ulong scriptHandle);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void FixedUpdateCallback(ulong scriptHandle, double fixedDeltaSeconds);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void UpdateCallback(ulong scriptHandle, double deltaSeconds);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void LateUpdateCallback(ulong scriptHandle, double deltaSeconds);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void OnDisableCallback(ulong scriptHandle);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void DestroyCallback(ulong scriptHandle);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void CollisionCallback(ulong entityA, ulong entityB, uint phase);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void TriggerCallback(ulong entityA, ulong entityB, uint phase);

        // Contract C2 batch entry: the native side passes the script handle array and the
        // reserved per-script delta array as plain pointers.
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void ScriptBatchDispatchCallback(uint kind, IntPtr handles, IntPtr deltas, ulong len);

        static RuntimeInterop()
        {
            InstallPlayerLoopHost();
            NativeLibrary.SetDllImportResolver(
                typeof(RuntimeInterop).Assembly,
                (libraryName, assembly, searchPath) =>
                {
                    if (libraryName == LibraryName)
                    {
                        if (OperatingSystem.IsBrowser())
                        {
                            return NativeLibrary.TryLoad(BrowserLibraryName, out IntPtr browserHandle)
                                ? browserHandle
                                : IntPtr.Zero;
                        }

                        string? envPath = Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY");
                        if (!string.IsNullOrEmpty(envPath) && NativeLibrary.TryLoad(envPath, out IntPtr handle))
                        {
                            return handle;
                        }
                    }
                    return IntPtr.Zero;
                });
            UnityEngine.Time.TimeScaleHost = TimeScaleHostImpl;
            UnityEngine.Screen.ResolutionChangeHandler = ApplyDisplayResolution;
            UnityEngine.Screen.FullScreenChangeHandler = ApplyDisplayFullScreen;
            UnityEngine.Application.TargetFrameRateChangeHandler = ApplyDisplayTargetFrameRate;
            UnityEngine.Application.QuitRequestHandler = RequestDisplayQuit;
            UnityEngine.QualitySettings.VSyncCountChangeHandler = ApplyDisplayVSyncCount;
            UnityEngine.QualitySettings.QualityLevelChangeHandler = ApplyDisplayQualityLevel;
        }

        private sealed class TimeScaleHost : UnityEngine.ITimeScaleHost
        {
            // A fresh runtime clamps fixed-step catch-up at 1/3 s, so the default is never pushed again.
            private const double NativeDefaultMaximumDeltaTime = 1.0 / 3.0;

            private ulong _liveRuntime;
            private double _appliedScale = 1.0;
            private float _requestedMaximumDeltaTime = UnityEngine.Time.DefaultMaximumDeltaTime;
            private double _appliedMaximumDeltaTime = NativeDefaultMaximumDeltaTime;

            public void Attach(ulong runtime)
            {
                _liveRuntime = runtime;
                _appliedMaximumDeltaTime = NativeDefaultMaximumDeltaTime;
                if (_requestedMaximumDeltaTime != UnityEngine.Time.DefaultMaximumDeltaTime)
                {
                    ApplyMaximumDeltaTime(_requestedMaximumDeltaTime);
                }
            }

            public void Detach(ulong runtime)
            {
                if (_liveRuntime == runtime)
                {
                    _liveRuntime = 0;
                }
            }

            public void ApplyTimeScale(float timeScale)
            {
                _appliedScale = timeScale;
                if (_liveRuntime == 0)
                {
                    return;
                }
                if (unitas_runtime_set_time_scale(_liveRuntime, timeScale) != 0)
                {
                    _liveRuntime = 0;
                }
            }

            public bool TryGetTimeScale(out float timeScale)
            {
                timeScale = 0f;
                if (_liveRuntime == 0)
                {
                    return false;
                }
                double nativeScale = unitas_runtime_time_scale(_liveRuntime);
                if (nativeScale != _appliedScale)
                {
                    return false;
                }
                timeScale = (float)nativeScale;
                return true;
            }

            public void ApplyMaximumDeltaTime(float maximumDeltaTime)
            {
                _requestedMaximumDeltaTime = maximumDeltaTime;
                if (_liveRuntime == 0)
                {
                    return;
                }
                if (maximumDeltaTime == _appliedMaximumDeltaTime)
                {
                    return;
                }
                if (unitas_runtime_set_maximum_delta_time(_liveRuntime, maximumDeltaTime) != 0)
                {
                    _liveRuntime = 0;
                    return;
                }
                _appliedMaximumDeltaTime = maximumDeltaTime;
            }

            public bool TryGetMaximumDeltaTime(out float maximumDeltaTime)
            {
                maximumDeltaTime = 0f;
                if (_liveRuntime == 0)
                {
                    return false;
                }
                double nativeMaximumDeltaTime = unitas_runtime_maximum_delta_time(_liveRuntime);
                if (nativeMaximumDeltaTime != _appliedMaximumDeltaTime)
                {
                    return false;
                }
                maximumDeltaTime = (float)nativeMaximumDeltaTime;
                return true;
            }
        }

        private static readonly TimeScaleHost TimeScaleHostImpl = new TimeScaleHost();

        // BEGIN GENERATED: tools/emit_bindings.py abi-core
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_new")]
        private static extern ulong unitas_runtime_new_native();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr unitas_runtime_path_buffer(ulong runtime, ulong capacity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_load_cooked_scene_file(ulong runtime, IntPtr address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_load_cooked_scene_bytes(ulong runtime, IntPtr address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_load_scene_bytes(ulong runtime, IntPtr address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_load_cooked_scene_bytes_mode(ulong runtime, IntPtr address, ulong length, uint mode);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_root_count(ulong runtime);

        // deltaSeconds is the unscaled wall delta; the runtime applies its own time scale.
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_tick(ulong runtime, double deltaSeconds);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_destroy")]
        private static extern int unitas_runtime_destroy_native(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr unitas_runtime_error_message(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern double unitas_runtime_fixed_timestep(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_set_time_scale(ulong runtime, double timeScale);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern double unitas_runtime_time_scale(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_set_maximum_delta_time(ulong runtime, double seconds);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern double unitas_runtime_maximum_delta_time(ulong runtime);
        // END GENERATED: tools/emit_bindings.py abi-core

        // Hand-written: the generator skips this export's managed declaration,
        // so the scenario step that sets the runtime's fixed step declares it here.
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_set_fixed_timestep(ulong runtime, double seconds);

        public static ulong unitas_runtime_new()
        {
            ulong handle = unitas_runtime_new_native();
            TimeScaleHostImpl.Attach(handle);
            QualityHostInstance.Attach(handle);
            UnityEngine.Time.PushTimeScaleToHost();
            return handle;
        }

        // Hand-written: the generator skips this export's managed declaration, because the
        // callback travels as a raw function pointer. The slot numbers index the runtime's
        // script callback table: create, awake, onEnable, start, fixedUpdate, update,
        // lateUpdate, onDisable, destroy, collision, trigger.
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static unsafe extern int unitas_runtime_set_script_callback(ulong runtime, uint slot, void* callback);

        // Contract C2 batch entry; registered separately so the callbacks table ABI stays stable.
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_set_script_batch_dispatch(ulong runtime, ScriptBatchDispatchCallback scriptBatchDispatch);

        // Animator script events; registered separately so the callbacks table ABI stays stable.
        // kind maps StateMachineCallbackKind: 0=enter, 1=update, 2=exit, 5=machine-enter,
        // 6=machine-exit (3/4 are OnStateMove/OnStateIK, delivered via the IK/move callbacks).
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void AnimatorStateEventCallback(ulong handle, ulong entity, uint kind, uint stateIndex, IntPtr stateName, uint stateNameLength, IntPtr machineName, uint machineNameLength);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void AnimatorIKCallback(ulong handle, ulong entity, uint layerIndex);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate uint AnimatorMoveCallback(ulong handle, ulong entity, IntPtr deltaPosition, IntPtr deltaRotation);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_set_animator_script_callbacks(ulong runtime, AnimatorStateEventCallback stateEvent, AnimatorIKCallback animatorIK, AnimatorMoveCallback animatorMove);

        // The browser producer's per-frame audio push (see Host.Tick).
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_web_frame_audio")]
        public static extern int UnitasWebFrameAudio(ulong runtimeHandle, double deltaSeconds);

        // Claims the browser AudioContext/worklet output for this session.
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_web_attach_audio")]
        public static extern int UnitasWebAttachAudio();

        // Binds the native presenter to the canvas the page created; the id
        // travels through the native id buffer so the pointer stays inside it.
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_web_attach_canvas")]
        public static extern int UnitasWebAttachCanvas(IntPtr canvasId, UIntPtr canvasIdLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_web_canvas_id_buffer")]
        public static extern IntPtr UnitasWebCanvasIdBuffer();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_web_canvas_id_capacity")]
        public static extern UIntPtr UnitasWebCanvasIdCapacity();

        // Presents the runtime's frame through the bound canvas.
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_web_present")]
        public static extern int UnitasWebPresent(ulong runtimeHandle);

        // The summed duration of the native spans the capture has completed.
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "unitas_runtime_profiler_total_ms")]
        public static extern double unitas_runtime_profiler_total_ms(ulong runtimeHandle);

        // Starts the native span capture so the profiler total accumulates.
        // The DllImport lives in RuntimeInterop.Profiler.cs.
        public static int StartProfilerCapture()
        {
            return unitas_runtime_profiler_start_capture();
        }

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_raycast(
            ulong runtime,
            double originX,
            double originY,
            double originZ,
            double directionX,
            double directionY,
            double directionZ,
            double maxDistance,
            uint layerMask,
            int includeTriggers);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_linecast(
            ulong runtime,
            double originX,
            double originY,
            double originZ,
            double dirX,
            double dirY,
            double dirZ,
            double maxDistance,
            uint layerMask,
            int includeTriggers);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_sphere_cast(
            ulong runtime,
            double originX,
            double originY,
            double originZ,
            double dirX,
            double dirY,
            double dirZ,
            double radius,
            double maxDistance,
            uint layerMask,
            int includeTriggers);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_box_cast(
            ulong runtime,
            double originX,
            double originY,
            double originZ,
            double dirX,
            double dirY,
            double dirZ,
            double halfX,
            double halfY,
            double halfZ,
            double maxDistance,
            uint layerMask,
            int includeTriggers);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_overlap_sphere(
            ulong runtime,
            double centerX,
            double centerY,
            double centerZ,
            double radius,
            uint layerMask,
            int includeTriggers);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr unitas_runtime_query_buffer(ulong runtime, uint capacity);

        public static int unitas_runtime_destroy(ulong runtime)
        {
            int result = unitas_runtime_destroy_native(runtime);
            TimeScaleHostImpl.Detach(runtime);
            QualityHostInstance.Detach(runtime);
            return result;
        }

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body_position(ulong runtime, ulong entity, IntPtr outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body_velocity(ulong runtime, ulong entity, IntPtr outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_set_body_position(ulong runtime, ulong entity, IntPtr inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_set_body_rotation(ulong runtime, ulong entity, IntPtr inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_teleport_body_position(ulong runtime, ulong entity, IntPtr inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_teleport_body_rotation(ulong runtime, ulong entity, IntPtr inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_set_body_velocity(ulong runtime, ulong entity, IntPtr inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body_set_collision_detection_mode(ulong runtime, ulong entity, int mode);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_add_body_force(ulong runtime, ulong entity, IntPtr inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collision_summary(ulong a, ulong b, out AbiCollisionSummary summary);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collision_contact(ulong a, ulong b, uint index, out AbiCollisionContactPoint contact);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_move_body_position(ulong entity, float x, float y, float z);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics2d_clear(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_create(ulong runtime, ulong entity, float positionX, float positionY, float rotation, float mass, float gravityScale, uint bodyType, uint layer, uint simulated, uint interpolation, uint collisionDetectionMode);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collider2d_create(ulong runtime, ulong entity, ulong attachedBody, uint shape, float offsetX, float offsetY, float sizeX, float sizeY, float radius, uint isTrigger, uint layer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_velocity(ulong runtime, ulong entity, IntPtr outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_set_velocity(ulong runtime, ulong entity, float x, float y);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_move_position(ulong runtime, ulong entity, float x, float y);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_set_simulated(ulong runtime, ulong entity, int simulated);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_set_body_type(ulong runtime, ulong entity, int bodyType);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_set_interpolation(ulong runtime, ulong entity, int interpolation);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_set_collision_detection_mode(ulong runtime, ulong entity, int mode);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_body2d_set_constraints(ulong runtime, ulong entity, uint constraints);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collider2d_create_capsule(ulong runtime, ulong entity, float radius, float height, uint direction, float offsetX, float offsetY, int isTrigger, uint layer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collider2d_create_polygon(ulong runtime, ulong entity, ulong attachedBody, IntPtr points, uint pointCount, float offsetX, float offsetY, uint isTrigger, uint layer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collider2d_create_edge(ulong runtime, ulong entity, ulong attachedBody, IntPtr points, uint pointCount, float offsetX, float offsetY, uint isTrigger, uint layer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collider2d_set_composite(ulong runtime, ulong entity, ulong compositeEntity, uint geometryType);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_tilemap_collider2d_build(ulong runtime, ulong entity, ulong compositeEntity, IntPtr tilemapPath, uint pathLen);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collider2d_set_material(ulong runtime, ulong entity, float friction, float bounciness);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics2d_apply_settings(ulong runtime, float gravityX, float gravityY, uint velocityIterations, uint positionIterations, uint queriesHitTriggers);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics2d_set_layer_collision(ulong runtime, uint layerA, uint layerB, uint enabled);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_physics2d_get_layer_collision(ulong runtime, uint layerA, uint layerB);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collider2d_set_platform_effector(ulong runtime, ulong entity, int useOneWay, float surfaceArc, float rotationalOffset, float sideArc, int useSideFriction, int useSideBounce);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collider2d_set_surface_effector(ulong runtime, ulong entity, float speed, float forceScale, int useFriction, int useBounce);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_raycast2d(ulong runtime, float originX, float originY, float directionX, float directionY, float maxDistance, uint layerMask, int includeTriggers);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_overlap_point2d(ulong runtime, float x, float y, uint layerMask);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_overlap_circle2d(ulong runtime, float x, float y, float radius, uint layerMask);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_overlap_box2d(ulong runtime, float x, float y, float halfX, float halfY, float angle, uint layerMask);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_box_cast2d(ulong runtime, float originX, float originY, float halfX, float halfY, float angle, float directionX, float directionY, float distance, int useTriggers, uint layerMask, int useDepth, float minDepth, float maxDepth, int useNormalAngle, float minNormalAngle, float maxNormalAngle);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr unitas_runtime_query_buffer_2d(ulong runtime, uint capacity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collision_summary_2d(ulong a, ulong b, out AbiCollisionSummary2D summary);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_collision_contact_2d(ulong a, ulong b, uint index, out AbiCollisionContactPoint2D contact);

        [StructLayout(LayoutKind.Sequential)]
        public struct AbiCollisionSummary
        {
            public float Impulse;
            public UnityEngine.Vector3 RelativeVelocity;
            public uint ContactCount;
            public UnityEngine.Vector3 Point;
            public UnityEngine.Vector3 Normal;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct AbiCollisionContactPoint
        {
            public double PointX;
            public double PointY;
            public double PointZ;
            public double NormalX;
            public double NormalY;
            public double NormalZ;
            public float Impulse;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct AbiCollisionSummary2D
        {
            public float Impulse;
            public UnityEngine.Vector2 RelativeVelocity;
            public uint ContactCount;
            public UnityEngine.Vector2 Point;
            public UnityEngine.Vector2 Normal;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct AbiCollisionContactPoint2D
        {
            public UnityEngine.Vector2 Point;
            public UnityEngine.Vector2 Normal;
            public float Impulse;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct AbiCharacterMoveInput
        {
            public ulong EntityId;
            public double PositionX;
            public double PositionY;
            public double PositionZ;
            public double MotionX;
            public double MotionY;
            public double MotionZ;
            public double Radius;
            public double Height;
            public double CenterX;
            public double CenterY;
            public double CenterZ;
            public double SlopeLimitDeg;
            public double StepOffset;
            public double SkinWidth;
            public double MinMoveDistance;
            public double DeltaSeconds;
            public uint LayerMask;
            public byte Enabled;
            public byte Reserved0;
            public byte Reserved1;
            public byte Reserved2;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct AbiCharacterMoveOutput
        {
            public double PositionX;
            public double PositionY;
            public double PositionZ;
            public ulong GroundEntityId;
            public uint CollisionFlags;
            public byte IsGrounded;
            public byte Reserved0;
            public byte Reserved1;
            public byte Reserved2;
        }

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_character_move(
            ulong runtime,
            ref AbiCharacterMoveInput input,
            out AbiCharacterMoveOutput output);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_character_teleport(
            ulong runtime,
            ulong entity,
            IntPtr inBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_character_controller_config(
            ulong runtime,
            ulong entity,
            IntPtr outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_input_key_event(ulong runtime, uint key, uint pressed);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_input_mouse_button_event(ulong runtime, uint btn, uint pressed);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_input_pointer_move(ulong runtime, double x, double y);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_input_scroll(ulong runtime, double x, double y);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_input_axis_event(ulong runtime, IntPtr address, ulong length, double value);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern uint unitas_runtime_input_key_state(ulong runtime, uint key);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern uint unitas_runtime_input_mouse_state(ulong runtime, uint btn);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_input_pointer(ulong runtime, IntPtr outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_input_scroll_state(ulong runtime, IntPtr outBuffer);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern double unitas_runtime_input_axis(ulong runtime, IntPtr address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern double unitas_runtime_input_axis_raw(ulong runtime, IntPtr address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern double unitas_runtime_input_injected_axis(ulong runtime, IntPtr address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_input_button_state(ulong runtime, IntPtr address, ulong length);

        public static QueryHit[] ReadQueryHits(IntPtr buffer, int count)
        {
            if (count <= 0)
            {
                return Array.Empty<QueryHit>();
            }
            byte[] bytes = new byte[count * QueryRecordSize];
            Marshal.Copy(buffer, bytes, 0, bytes.Length);
            QueryHit[] hits = new QueryHit[count];
            for (int index = 0; index < count; index++)
            {
                int offset = index * QueryRecordSize;
                hits[index] = new QueryHit
                {
                    Entity = BitConverter.ToUInt64(bytes, offset),
                    Distance = BitConverter.ToDouble(bytes, offset + 8),
                    X = BitConverter.ToDouble(bytes, offset + 16),
                    Y = BitConverter.ToDouble(bytes, offset + 24),
                    Z = BitConverter.ToDouble(bytes, offset + 32),
                    NX = BitConverter.ToDouble(bytes, offset + 40),
                    NY = BitConverter.ToDouble(bytes, offset + 48),
                    NZ = BitConverter.ToDouble(bytes, offset + 56),
                };
            }
            return hits;
        }

        public static QueryHit2D[] ReadQueryHits2D(IntPtr buffer, int count)
        {
            if (count <= 0)
            {
                return Array.Empty<QueryHit2D>();
            }
            byte[] bytes = new byte[count * QueryRecord2DSize];
            Marshal.Copy(buffer, bytes, 0, bytes.Length);
            QueryHit2D[] hits = new QueryHit2D[count];
            for (int index = 0; index < count; index++)
            {
                int offset = index * QueryRecord2DSize;
                hits[index] = new QueryHit2D
                {
                    Entity = BitConverter.ToUInt64(bytes, offset),
                    Distance = BitConverter.ToSingle(bytes, offset + 8),
                    X = BitConverter.ToSingle(bytes, offset + 12),
                    Y = BitConverter.ToSingle(bytes, offset + 16),
                    NX = BitConverter.ToSingle(bytes, offset + 20),
                    NY = BitConverter.ToSingle(bytes, offset + 24),
                };
            }
            return hits;
        }
    }

    public struct QueryHit2D
    {
        public ulong Entity;
        public float Distance;
        public float X;
        public float Y;
        public float NX;
        public float NY;
    }

    public struct QueryHit
    {
        public ulong Entity;
        public double Distance;
        public double X;
        public double Y;
        public double Z;
        public double NX;
        public double NY;
        public double NZ;
    }
}
