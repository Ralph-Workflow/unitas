using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Unitas.Bridge.Scripting;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost : IDisposable, IPhysicsProvider, IPhysics2DProvider, ICharacterControllerProvider, IInputProvider, ISceneHost, IApplicationHost, IAudioProvider, IRuntimeObjectProvider
    {
        private const uint CollisionPhaseEnter = 0;
        private const int GAME_OBJECT_CLASS = 1;
        private const int TRANSFORM_CLASS = 4;
        private const int AUDIO_SOURCE_CLASS = 82;
        private const int MONO_BEHAVIOUR_CLASS = 114;
        private const int MESH_COLLIDER_CLASS = 64;
        private const int PREFAB_INSTANCE_CLASS = 1001;
        private const int MaxPrefabInstanceDepth = 8;
        private const uint CollisionPhaseStay = 1;
        private const uint CollisionPhaseExit = 2;
        private const uint InputStateDown = 1;
        private const uint InputStatePressed = 2;
        private const uint InputStateReleased = 4;
        private const uint ContactPhase2DFlag = 0x100;
        private const int RIGIDBODY2D_CLASS = 50;
        private const int CIRCLE_COLLIDER2D_CLASS = 58;
        private const int BOX_COLLIDER2D_CLASS = 61;
        private const int PLATFORM_EFFECTOR2D_CLASS = 251;
        private const int SURFACE_EFFECTOR2D_CLASS = 252;

        // Slots of the native script callback table; the runtime indexes its callback table by them.
        private const uint ScriptCallbackSlotCreate = 0;
        private const uint ScriptCallbackSlotAwake = 1;
        private const uint ScriptCallbackSlotOnEnable = 2;
        private const uint ScriptCallbackSlotStart = 3;
        private const uint ScriptCallbackSlotFixedUpdate = 4;
        private const uint ScriptCallbackSlotUpdate = 5;
        private const uint ScriptCallbackSlotLateUpdate = 6;
        private const uint ScriptCallbackSlotOnDisable = 7;
        private const uint ScriptCallbackSlotDestroy = 8;
        private const uint ScriptCallbackSlotCollision = 9;
        private const uint ScriptCallbackSlotTrigger = 10;

        private readonly ulong _runtimeHandle;
        private readonly Dictionary<ulong, MonoBehaviour> _scripts = new Dictionary<ulong, MonoBehaviour>();
        private readonly Dictionary<ulong, ulong> _entityScripts = new Dictionary<ulong, ulong>();
        private readonly Dictionary<ulong, List<ulong>> _entityScriptHandles = new Dictionary<ulong, List<ulong>>();
        private readonly Dictionary<ulong, GameObject> _entityGameObjects = new Dictionary<ulong, GameObject>();
        private readonly Dictionary<ulong, RuntimeBodySnapshot> _runtimeBodySnapshots = new Dictionary<ulong, RuntimeBodySnapshot>();
        private readonly HashSet<ulong> _runtimeCreatedEntities = new HashSet<ulong>();
        private MonoBehaviour? _lastCreatedScript;
        private readonly List<ulong> _materializedSceneEntities = new List<ulong>();
        private readonly List<UnityEngine.Object> _destroyedObjects = new List<UnityEngine.Object>();
        private readonly Dictionary<ulong, string> _sceneObjectNames = new Dictionary<ulong, string>();
        private readonly Dictionary<ulong, int> _sceneObjectLayers = new Dictionary<ulong, int>();
        private readonly Dictionary<ulong, ulong> _sceneParentEntities = new Dictionary<ulong, ulong>();
        private readonly Dictionary<ulong, SceneRigidbodyMetadata> _sceneRigidbodies = new Dictionary<ulong, SceneRigidbodyMetadata>();
        private readonly Dictionary<ulong, SceneSphereColliderMetadata> _sceneSphereColliders = new Dictionary<ulong, SceneSphereColliderMetadata>();
        private readonly Dictionary<ulong, SceneBoxColliderMetadata> _sceneBoxColliders = new Dictionary<ulong, SceneBoxColliderMetadata>();
        private readonly Dictionary<ulong, SceneCapsuleColliderMetadata> _sceneCapsuleColliders = new Dictionary<ulong, SceneCapsuleColliderMetadata>();
        private readonly Dictionary<ulong, SceneMeshColliderMetadata> _sceneMeshColliders = new Dictionary<ulong, SceneMeshColliderMetadata>();
        private readonly Dictionary<ulong, SceneRigidbody2DMetadata> _sceneRigidbodies2D = new Dictionary<ulong, SceneRigidbody2DMetadata>();
        private readonly Dictionary<ulong, SceneBoxCollider2DMetadata> _sceneBoxColliders2D = new Dictionary<ulong, SceneBoxCollider2DMetadata>();
        private readonly Dictionary<ulong, SceneCircleCollider2DMetadata> _sceneCircleColliders2D = new Dictionary<ulong, SceneCircleCollider2DMetadata>();
        private readonly Dictionary<ulong, ScenePlatformEffector2DMetadata> _scenePlatformEffectors2D = new Dictionary<ulong, ScenePlatformEffector2DMetadata>();
        private readonly Dictionary<ulong, SceneSurfaceEffector2DMetadata> _sceneSurfaceEffectors2D = new Dictionary<ulong, SceneSurfaceEffector2DMetadata>();
        private readonly HashSet<ulong> _registeredBodies2D = new HashSet<ulong>();
        private readonly Dictionary<string, Mesh> _sceneMeshes = new Dictionary<string, Mesh>(StringComparer.Ordinal);
        private readonly Dictionary<ulong, SceneTransformMetadata> _sceneTransforms = new Dictionary<ulong, SceneTransformMetadata>();
        private readonly Dictionary<ulong, SceneCameraSettings> _sceneCameras = new Dictionary<ulong, SceneCameraSettings>();
        private readonly Dictionary<ulong, SceneAudioSourceMetadata> _sceneAudioSources = new Dictionary<ulong, SceneAudioSourceMetadata>();
        private readonly Dictionary<(ulong, ScriptGlueRegistry.BuiltInUiComponent), ParsedUiComponentRecord> _sceneUiComponents = new Dictionary<(ulong, ScriptGlueRegistry.BuiltInUiComponent), ParsedUiComponentRecord>();
        private readonly Dictionary<(ulong, ulong), List<ulong>> _sceneScriptOwners = new Dictionary<(ulong, ulong), List<ulong>>();
        private readonly Dictionary<(ulong entity, ulong guidHi, ulong guidLo), string> _sceneScriptFields = new Dictionary<(ulong, ulong, ulong), string>();
        private bool _alignSceneEntityBase;
        private ulong _sceneEntityKeyShift;
        private readonly List<GameObject> _materializedSceneCameras = new List<GameObject>();
        private ulong _nextSceneEntityBase = 1;
        private readonly List<Scene> _loadedScenes = new List<Scene>();
        private readonly Dictionary<string, int> _sceneHandles = new Dictionary<string, int>(StringComparer.Ordinal);
        private readonly LoadedSceneFileProvider _defaultSceneProvider;
        private readonly NativeSceneBackend _defaultSceneBackend;
        private readonly RuntimeAnimationProvider _animationProvider;
        private readonly RuntimeRenderProvider _renderProvider;
        private readonly RuntimeUiProvider _uiProvider;
        private readonly RuntimeUiToolkitProvider? _uiToolkitProvider;
        private readonly RuntimeTrailProvider _trailProvider;
        private readonly RuntimeParticleSystemProvider _particleSystemProvider;
        private readonly RuntimeSpriteProvider _spriteProvider;
        private readonly ScriptableObjectProvider _scriptableObjectProvider;
        private readonly RuntimeCinemachineProvider _cinemachineProvider;
        private readonly RuntimeNavigationProvider _navigationProvider;
        private readonly RuntimeTerrainProvider _terrainProvider;
        private ISceneProvider _sceneProvider;
        private ISceneBackend _sceneBackend;
        private static int _nextSceneHandle = 1;
        private ulong _nextScriptHandle = 1;
        private readonly List<ulong> _fixedUpdatePhaseHandles = new List<ulong>();
        private readonly List<ulong> _updatePhaseHandles = new List<ulong>();
        private readonly List<ulong> _lateUpdatePhaseHandles = new List<ulong>();

        // Reused across dispatches so the phase path does not allocate per call. The runtime
        // dispatches a phase either as one batch or as per-script callbacks, never both, so two
        // dispatches never share this buffer.
        private readonly List<(MonoBehaviour Script, int Order, int Index)> _pendingDispatch =
            new List<(MonoBehaviour Script, int Order, int Index)>();
        private bool _inputSystemUpdatedThisTick;
        private bool _isDisposed;
        private bool _isQuitting;
        private bool _isFocused = true;
        private bool _isPaused;
        private bool _pendingAfterSceneLoadRuntimeInit;
        private bool _deferStartDuringSceneLoad;
        private readonly List<ulong> _deferredStartHandles = new List<ulong>();
        private readonly bool _isDomainReloadDisabled;
        private readonly HashSet<RuntimeInitializeLoadType> _executedRuntimeInitTypes =
            new HashSet<RuntimeInitializeLoadType>();
        private ApplicationBuildKind _buildKind = ApplicationBuildKind.Editor;
        private string _dataPath = string.Empty;
        private string _companyName = string.Empty;
        private string _productName = string.Empty;
        private string _projectVersion = string.Empty;

        public static bool DomainReloadDisabled { get; set; }

        private readonly RuntimeInterop.CreateScriptCallback _createScriptCallback;
        private readonly RuntimeInterop.AwakeCallback _awakeCallback;
        private readonly RuntimeInterop.OnEnableCallback _onEnableCallback;
        private readonly RuntimeInterop.StartCallback _startCallback;
        private readonly RuntimeInterop.FixedUpdateCallback _fixedUpdateCallback;
        private readonly RuntimeInterop.UpdateCallback _updateCallback;
        private readonly RuntimeInterop.LateUpdateCallback _lateUpdateCallback;
        private readonly RuntimeInterop.OnDisableCallback _onDisableCallback;
        private readonly RuntimeInterop.DestroyCallback _destroyCallback;
        private readonly RuntimeInterop.CollisionCallback _collisionCallback;
        private readonly RuntimeInterop.TriggerCallback _triggerCallback;

        // Animator script events; registered separately so the callbacks table ABI stays stable.
        // Follows the script_batch_dispatch precedent: static delegates rooted for the process
        // and a single host slot, since the native runtime keeps the function pointers.
        private static BridgeHost? _animatorScriptEventHost;

        internal static readonly RuntimeInterop.AnimatorStateEventCallback AnimatorStateEventCallbackBridge =
            DispatchAnimatorStateEvent;

        internal static readonly RuntimeInterop.AnimatorIKCallback AnimatorIKCallbackBridge =
            DispatchAnimatorIK;

        internal static readonly RuntimeInterop.AnimatorMoveCallback AnimatorMoveCallbackBridge =
            DispatchAnimatorMove;

        public BridgeHost() : this(CreateRuntimeHandle())
        {
        }

        public BridgeHost(ulong runtimeHandle)
        {
            if (runtimeHandle == 0)
            {
                throw new ArgumentException("Runtime handle must be non-zero.", nameof(runtimeHandle));
            }
            _runtimeHandle = runtimeHandle;
            RuntimeInterop.AttachPlayerLoopHost(runtimeHandle);
            // Routes UnityEngine.Profiling capture calls to the live runtime image this host
            // ticks; without it every capture is empty by construction.
            RuntimeInterop.InstallProfilerHost();

            _defaultSceneProvider = new LoadedSceneFileProvider();
            _defaultSceneBackend = new NativeSceneBackend(runtimeHandle);
            _animationProvider = new RuntimeAnimationProvider(runtimeHandle);
            _renderProvider = new RuntimeRenderProvider(runtimeHandle);
            _uiProvider = new RuntimeUiProvider(runtimeHandle);
            _uiToolkitProvider = new RuntimeUiToolkitProvider(runtimeHandle);
            _trailProvider = new RuntimeTrailProvider(runtimeHandle);
            _particleSystemProvider = new RuntimeParticleSystemProvider(runtimeHandle);
            _spriteProvider = new RuntimeSpriteProvider(runtimeHandle, () => DataPath);
            _scriptableObjectProvider = new ScriptableObjectProvider(runtimeHandle);
            _cinemachineProvider = new RuntimeCinemachineProvider();
            _navigationProvider = new RuntimeNavigationProvider(runtimeHandle);
            _terrainProvider = new RuntimeTerrainProvider(runtimeHandle);
            _sceneProvider = _defaultSceneProvider;
            _sceneBackend = _defaultSceneBackend;

            _createScriptCallback = OnCreateScript;
            _awakeCallback = OnAwake;
            _onEnableCallback = OnOnEnable;
            _startCallback = OnStart;
            _fixedUpdateCallback = OnFixedUpdate;
            _updateCallback = OnUpdate;
            _lateUpdateCallback = OnLateUpdate;
            _onDisableCallback = OnOnDisable;
            _destroyCallback = OnDestroy;
            _collisionCallback = OnCollision;
            _triggerCallback = OnTrigger;

            // Per-slot registration: the runtime keeps one function pointer per script callback
            // slot, so every delegate is handed over as its native address. The delegate fields
            // above keep the marshalled delegates alive for as long as the runtime holds them.
            unsafe
            {
                int result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotCreate, (void*)Marshal.GetFunctionPointerForDelegate(_createScriptCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotCreate, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotAwake, (void*)Marshal.GetFunctionPointerForDelegate(_awakeCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotAwake, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotOnEnable, (void*)Marshal.GetFunctionPointerForDelegate(_onEnableCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotOnEnable, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotStart, (void*)Marshal.GetFunctionPointerForDelegate(_startCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotStart, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotFixedUpdate, (void*)Marshal.GetFunctionPointerForDelegate(_fixedUpdateCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotFixedUpdate, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotUpdate, (void*)Marshal.GetFunctionPointerForDelegate(_updateCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotUpdate, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotLateUpdate, (void*)Marshal.GetFunctionPointerForDelegate(_lateUpdateCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotLateUpdate, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotOnDisable, (void*)Marshal.GetFunctionPointerForDelegate(_onDisableCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotOnDisable, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotDestroy, (void*)Marshal.GetFunctionPointerForDelegate(_destroyCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotDestroy, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotCollision, (void*)Marshal.GetFunctionPointerForDelegate(_collisionCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotCollision, result);
                result = RuntimeInterop.unitas_runtime_set_script_callback(_runtimeHandle, ScriptCallbackSlotTrigger, (void*)Marshal.GetFunctionPointerForDelegate(_triggerCallback));
                ThrowIfScriptCallbackRegistrationFailed(ScriptCallbackSlotTrigger, result);
            }

            RegisterScriptBatchDispatch();
            RegisterAnimatorScriptCallbacks();

            Physics.Provider = this;
            Physics2D.Provider = this;
            CharacterController.Provider = this;
            Input.Provider = this;
            SceneManager.Host = this;
            Application.Host = this;
            string? persistentDataPathOverride = Environment.GetEnvironmentVariable("UNITAS_PERSISTENT_DATA_PATH");
            if (!string.IsNullOrEmpty(persistentDataPathOverride))
            {
                Application.PersistentDataPathOverride = persistentDataPathOverride;
            }
            AudioSource.Provider = this;
            RuntimeObjectProvider.Current = this;
            ClothProvider.Provider = this;
            ArticulationProvider.Provider = this;
            RuntimeObjectProvider.ScriptFactoryRegistrar = ScriptGlueRegistry.RegisterTypeFactory;
            RuntimeObjectProvider.RuntimeObjectRegistrationHandler = RegisterRuntimeGameObject;
            ScriptableObject.Provider = _scriptableObjectProvider;
            Cinemachine.CinemachineProvider.Current = _cinemachineProvider;
            Animator.Provider = _animationProvider;
            Camera.Provider = _renderProvider;
            Mesh.Provider = _renderProvider;
            Material.Provider = _renderProvider;
            MeshFilter.Provider = _renderProvider;
            MeshRenderer.Provider = _renderProvider;
            Light.Provider = _renderProvider;
            UnityEngine.UI.Ui.Provider = _uiProvider;
            UnityEngine.UIElements.UiToolkitProvider.Current = _uiToolkitProvider;
            UnityEngine.Imgui.Provider = ImguiProvider;
            TrailRenderer.Provider = _trailProvider;
            ParticleSystem.Provider = _particleSystemProvider;
            SpriteRenderer.Provider = _spriteProvider;
            UnityEngine.AI.NavMesh.Provider = _navigationProvider;
            Terrain.Provider = _terrainProvider;
            UnityEngine.Playables.PlayableDirector.Provider = this;
            SkinnedMeshRenderer.Provider = this;
            UnityEngine.Rendering.SortingGroup.RegisterDefaultProviderFactory(
                () => RuntimeInterop.ActiveSortingGroupRuntime != 0UL
                    ? RuntimeInterop.SortingGroupHost
                    : null);
            ScriptGlueRegistry.RegisterBuiltInUiComponents();
            Unitas.Bridge.Messaging.MessageDispatcher.EnsureInstalled();
            UnitySynchronizationContext.Install();
            Time.PushTimeScaleToHost();
            ScanProjectResources(DataPath);

            string? glueAssemblyPath = Environment.GetEnvironmentVariable("UNITAS_GLUE_ASSEMBLY");
            if (!string.IsNullOrEmpty(glueAssemblyPath) && File.Exists(glueAssemblyPath))
            {
                ScriptGlueRegistry.LoadGlueAssembly(glueAssemblyPath);
            }

            _isDomainReloadDisabled = DomainReloadDisabled;
            RunPreSceneRuntimeInitialization();
        }

        private void ThrowIfScriptCallbackRegistrationFailed(uint slot, int result)
        {
            if (result == 0)
            {
                return;
            }

            string? error = GetErrorMessage();
            if (string.IsNullOrEmpty(error))
            {
                throw new InvalidOperationException("Failed to set script callback (slot " + slot.ToString(CultureInfo.InvariantCulture) + ") on native runtime (error code " + result.ToString(CultureInfo.InvariantCulture) + ").");
            }
            throw new InvalidOperationException("Failed to set script callback (slot " + slot.ToString(CultureInfo.InvariantCulture) + ") on native runtime (error code " + result.ToString(CultureInfo.InvariantCulture) + "): " + error);
        }

        public void LoadGlueAssembly(string assemblyPath)
        {
            ThrowIfDisposed();
            ScriptGlueRegistry.LoadGlueAssembly(assemblyPath);
            RunPreSceneRuntimeInitialization();
        }

        public bool IsDomainReloadDisabled => _isDomainReloadDisabled;

        public void CompleteRuntimeInitializationForSession()
        {
            ThrowIfDisposed();
            RunPreSceneRuntimeInitialization();
            RunRuntimeInitializeLoadTypeOnce(RuntimeInitializeLoadType.BeforeSceneLoad);
            RunRuntimeInitializeLoadTypeOnce(RuntimeInitializeLoadType.AfterSceneLoad);
        }

        private void RunPreSceneRuntimeInitialization()
        {
            RunRuntimeInitializeLoadTypeOnce(RuntimeInitializeLoadType.SubsystemRegistration);
            RunRuntimeInitializeLoadTypeOnce(RuntimeInitializeLoadType.AfterAssembliesLoaded);
            RunRuntimeInitializeLoadTypeOnce(RuntimeInitializeLoadType.BeforeSplashScreen);
        }

        private void RunRuntimeInitializeLoadTypeOnce(RuntimeInitializeLoadType loadType)
        {
            if (!_executedRuntimeInitTypes.Add(loadType))
            {
                return;
            }

            List<Action> callbacks = RuntimeInitializeOnLoadMethodAttribute.GetCallbacksForLoadType(loadType);
            for (int index = 0; index < callbacks.Count; index++)
            {
                try
                {
                    callbacks[index]();
                }
                catch (Exception ex) when (!(ex is OutOfMemoryException))
                {
                    Debug.LogException(ex);
                }
            }
        }

        public ulong Handle => _runtimeHandle;

        public int ScriptCount => _scripts.Count;

        public bool IsPlaying => !_isDisposed;

        public bool IsFocused => !_isDisposed && _isFocused;

        public bool IsPaused => !_isDisposed && _isPaused;

        public ApplicationBuildKind BuildKind
        {
            get => _buildKind;
            set => _buildKind = value;
        }

        public string DataPath => string.IsNullOrEmpty(_dataPath)
            ? Path.GetFullPath(Path.Combine(Directory.GetCurrentDirectory(), "Assets"))
            : _dataPath;

        public string StreamingAssetsPath => Path.Combine(DataPath, "StreamingAssets");

        public string CompanyName => _companyName;

        public string ProductName => _productName;

        public string Version => _projectVersion;

        public void EndSession()
        {
            Shutdown();
        }

        public void SetFocus(bool hasFocus)
        {
            ThrowIfDisposed();
            _isFocused = hasFocus;
            Application.RaiseFocusChanged(hasFocus);
            DispatchApplicationCallback(script => script.OnApplicationFocus(hasFocus));
        }

        public void SetPaused(bool isPaused)
        {
            ThrowIfDisposed();
            _isPaused = isPaused;
            if (_runtimeHandle != 0)
            {
                RuntimeInterop.unitas_runtime_audio_set_paused(_runtimeHandle, isPaused ? 1U : 0U);
            }
            Application.RaisePauseChanged(isPaused);
            DispatchApplicationCallback(script => script.OnApplicationPause(isPaused));
        }

        public ISceneProvider Provider
        {
            get => _sceneProvider;
            set => _sceneProvider = value ?? throw new ArgumentNullException(nameof(value));
        }

        public ISceneBackend Backend
        {
            get => _sceneBackend;
            set => _sceneBackend = value ?? throw new ArgumentNullException(nameof(value));
        }

        public MonoBehaviour? GetScript(ulong handle)
        {
            if (_scripts.TryGetValue(handle, out MonoBehaviour? script))
            {
                return script;
            }
            return null;
        }

        public void SetFixedTimestep(double seconds)
        {
            ThrowIfDisposed();
            if (!double.IsFinite(seconds) || seconds <= 0.0)
            {
                throw new InvalidOperationException("Fixed timestep must be a positive finite number of seconds.");
            }
            int result = RuntimeInterop.unitas_runtime_set_fixed_timestep(_runtimeHandle, seconds);
            if (result != 0)
            {
                throw new InvalidOperationException("Failed to set the runtime fixed timestep (error code " + result.ToString(CultureInfo.InvariantCulture) + ").");
            }
            Time.SetFixedDeltaTime((float)seconds);
        }

        public void Tick(double deltaSeconds)
        {
            ThrowIfDisposed();
            if (_pendingAfterSceneLoadRuntimeInit)
            {
                _pendingAfterSceneLoadRuntimeInit = false;
                RunRuntimeInitializeLoadTypeOnce(RuntimeInitializeLoadType.AfterSceneLoad);
            }
            if (_deferredStartHandles.Count > 0)
            {
                List<ulong> pendingStarts = new List<ulong>(_deferredStartHandles);
                _deferredStartHandles.Clear();
                SyncSimulatedTransforms();
                for (int i = 0; i < pendingStarts.Count; i++)
                {
                    if (_scripts.TryGetValue(pendingStarts[i], out MonoBehaviour? script) && IsEligible(script))
                    {
                        InvokeWithOrigin(script!, script!.Start);
                    }
                }
            }
            WarnOnLeftoverPhaseHandles();
            _fixedUpdatePhaseHandles.Clear();
            _updatePhaseHandles.Clear();
            _lateUpdatePhaseHandles.Clear();
            _inputSystemUpdatedThisTick = false;
            SyncRuntimeObjectsBeforeTick();
            SyncAudioBeforeTick();
            Time.Advance(deltaSeconds);
            double tickDeltaSeconds = Time.captureFramerate > 0 ? Time.unscaledDeltaTime : deltaSeconds;
            NativeDestroyInterop.unitas_runtime_bind_destroy_channel(_runtimeHandle);
            int result = RuntimeInterop.unitas_runtime_tick(_runtimeHandle, tickDeltaSeconds);
            if (result != 0)
            {
                string? error = GetErrorMessage();
                if (string.IsNullOrEmpty(error))
                {
                    throw new InvalidOperationException("Failed to advance runtime tick (error code " + result.ToString(CultureInfo.InvariantCulture) + ").");
                }
                throw new InvalidOperationException("Failed to advance runtime tick (error code " + result.ToString(CultureInfo.InvariantCulture) + "): " + error);
            }

            // The video players are polled here, after the runtime advanced
            // them, so their events report this frame's state. The poll only
            // reads: the runtime is the only thing that advances a player.
            UnityEngine.Video.VideoPlayer.PollAll();

            EnsureInputSystemUpdatedForTick();

            if (_fixedUpdatePhaseHandles.Count > 0)
            {
                DispatchPhaseInExecutionOrder(_fixedUpdatePhaseHandles, script => script.FixedUpdate());
                _fixedUpdatePhaseHandles.Clear();
                PumpFixedSafely();
            }
            if (_updatePhaseHandles.Count > 0)
            {
                DispatchPhaseInExecutionOrder(_updatePhaseHandles, script => script.Update());
                _updatePhaseHandles.Clear();
            }
            PumpFiredAnimationEvents();
            if (_lateUpdatePhaseHandles.Count > 0)
            {
                DispatchPhaseInExecutionOrder(_lateUpdatePhaseHandles, script => script.LateUpdate());
                _lateUpdatePhaseHandles.Clear();
                PumpFrameSafely();
            }

            FlushDestroyedObjects();
            SyncSimulatedTransforms();
            SyncAudioSourceTransforms();
            // The first frame renders no audio (the runtime opens its player
            // loop on the second tick), so the output rate is declared once
            // the frame is done: the clips registered by the scene are
            // resampled to it before the first mix, and the managed clips
            // built for that scene keep the rate of their asset.
            DeclareAudioOutputSampleRate();
            SceneManager.PumpAsyncOperations();
            if (_scripts.Count == 0)
            {
                UnitySynchronizationContext.PumpFrame();
            }

            // The pointer events the runtime queued this frame reach the
            // managed components here, the point the packaged player pumps
            // them at.
            UnityEngine.UI.Ui.PumpPointerEvents();
            UnityEngine.UIElements.UiToolkitEvents.PumpPendingClicks();
        }

        private void PumpFiredAnimationEvents()
        {
            if (_isDisposed || _runtimeHandle == 0)
            {
                return;
            }

            List<RuntimeAnimationProvider.FiredAnimatorEvent> events = _animationProvider.DrainFiredEvents();
            for (int index = 0; index < events.Count; index++)
            {
                RuntimeAnimationProvider.FiredAnimatorEvent fired = events[index];
                GameObject? owner = ResolveGameObjectByEntity(fired.EntityId);
                if (owner == null || owner.IsDestroyed || !owner.activeInHierarchy)
                {
                    continue;
                }

                if (!string.IsNullOrEmpty(fired.StringParameter))
                {
                    owner.SendMessage(fired.FunctionName, fired.StringParameter, SendMessageOptions.DontRequireReceiver);
                }
                else if (fired.FloatParameter != 0f)
                {
                    owner.SendMessage(fired.FunctionName, fired.FloatParameter, SendMessageOptions.DontRequireReceiver);
                }
                else if (fired.IntParameter != 0)
                {
                    owner.SendMessage(fired.FunctionName, fired.IntParameter, SendMessageOptions.DontRequireReceiver);
                }
                else
                {
                    owner.SendMessage(fired.FunctionName, SendMessageOptions.DontRequireReceiver);
                }
            }
        }

        private void SyncAudioSourceTransforms()
        {
            if (_isDisposed || _runtimeHandle == 0)
            {
                return;
            }

            AudioSource[] sources = UnityEngine.Object.FindObjectsOfType<AudioSource>();
            for (int index = 0; index < sources.Length; index++)
            {
                AudioSource source = sources[index];
                if (source != null && source.isActiveAndEnabled && source.TryGetEntityId(out ulong entityId) && entityId != 0UL)
                {
                    Vector3 pos = source.transform.position;
                    RuntimeInterop.unitas_runtime_audio_set_position(_runtimeHandle, entityId, pos.x, pos.y, pos.z);
                }
            }
        }

        public void Shutdown()
        {
            if (!_isDisposed && !_isQuitting)
            {
                _isQuitting = true;
                Application.RaiseQuitting();
                DispatchApplicationCallback(script => script.OnApplicationQuit());
                _isDisposed = true;
                int result = 0;
                if (_runtimeHandle != 0)
                {
                    RuntimeInterop.DetachPlayerLoopHost(_runtimeHandle);
                    result = RuntimeInterop.unitas_runtime_destroy(_runtimeHandle);
                }
                _fixedUpdatePhaseHandles.Clear();
                _updatePhaseHandles.Clear();
                _lateUpdatePhaseHandles.Clear();
                _scripts.Clear();
                _entityScripts.Clear();
                _entityScriptHandles.Clear();
                _entityGameObjects.Clear();
                ClearDirectorState();
                ClearSkinnedMeshState();
                _runtimeBodySnapshots.Clear();
                _runtimeCreatedEntities.Clear();
                _lastCreatedScript = null;
                if (ReferenceEquals(_scriptBatchDispatchHost, this))
                {
                    _scriptBatchDispatchHost = null;
                }
                if (ReferenceEquals(_animatorScriptEventHost, this))
                {
                    _animatorScriptEventHost = null;
                }
                _materializedSceneEntities.Clear();
                DropMaterializedSceneCameras();
                _sceneObjectNames.Clear();
                _sceneObjectLayers.Clear();
                _sceneParentEntities.Clear();
                _sceneRigidbodies.Clear();
                _sceneSphereColliders.Clear();
                _sceneBoxColliders.Clear();
                _sceneCapsuleColliders.Clear();
                _sceneMeshColliders.Clear();
                _sceneRigidbodies2D.Clear();
                _sceneBoxColliders2D.Clear();
                _sceneCircleColliders2D.Clear();
                _sceneCapsuleColliders2D.Clear();
                _scenePolygonColliders2D.Clear();
                _sceneEdgeColliders2D.Clear();
                _sceneCompositeColliders2D.Clear();
                _sceneTilemapColliders2D.Clear();
                _scenePlatformEffectors2D.Clear();
                _sceneSurfaceEffectors2D.Clear();
                _registeredBodies2D.Clear();
                _sceneTransforms.Clear();
                _sceneCameras.Clear();
                _sceneAudioSources.Clear();
                _sceneUiComponents.Clear();
                UnityEngine.Object.DestroyPendingDestroys();
                StopAllSafely();
                if (ReferenceEquals(Physics.Provider, this))
                {
                    Physics.Provider = null;
                }
                if (ReferenceEquals(Physics2D.Provider, this))
                {
                    Physics2D.Provider = null;
                }
                if (ReferenceEquals(CharacterController.Provider, this))
                {
                    CharacterController.Provider = null;
                }
                if (ReferenceEquals(Input.Provider, this))
                {
                    Input.Provider = null;
                }
                if (ReferenceEquals(SceneManager.Host, this))
                {
                    SceneManager.Host = null;
                }
                if (ReferenceEquals(Application.Host, this))
                {
                    Application.Host = null;
                }
                if (ReferenceEquals(AudioSource.Provider, this))
                {
                    AudioSource.Provider = null;
                }
                if (ReferenceEquals(RuntimeObjectProvider.Current, this))
                {
                    RuntimeObjectProvider.Current = null;
                    RuntimeObjectProvider.RuntimeObjectRegistrationHandler = null;
                }
                if (ReferenceEquals(ClothProvider.Provider, this))
                {
                    ClothProvider.Provider = null;
                }
                if (ReferenceEquals(ArticulationProvider.Provider, this))
                {
                    ArticulationProvider.Provider = null;
                }
                if (ReferenceEquals(ScriptableObject.Provider, _scriptableObjectProvider))
                {
                    ScriptableObject.Provider = null;
                }
                if (ReferenceEquals(Cinemachine.CinemachineProvider.Current, _cinemachineProvider))
                {
                    Cinemachine.CinemachineProvider.Current = null;
                }
                if (ReferenceEquals(Animator.Provider, _animationProvider))
                {
                    Animator.Provider = null;
                }
                if (ReferenceEquals(UnityEngine.UI.Ui.Provider, _uiProvider))
                {
                    UnityEngine.UI.Ui.Provider = null;
                }
                if (ReferenceEquals(UnityEngine.UIElements.UiToolkitProvider.Current, _uiToolkitProvider))
                {
                    UnityEngine.UIElements.UiToolkitProvider.Current = null;
                }
                if (ReferenceEquals(UnityEngine.Imgui.Provider, _imguiProvider))
                {
                    UnityEngine.Imgui.Provider = null;
                }
                if (ReferenceEquals(TrailRenderer.Provider, _trailProvider))
                {
                    TrailRenderer.Provider = null;
                }
                if (ReferenceEquals(ParticleSystem.Provider, _particleSystemProvider))
                {
                    ParticleSystem.Provider = null;
                }
                if (ReferenceEquals(SpriteRenderer.Provider, _spriteProvider))
                {
                    SpriteRenderer.Provider = null;
                }
                if (ReferenceEquals(UnityEngine.AI.NavMesh.Provider, _navigationProvider))
                {
                    UnityEngine.AI.NavMesh.Provider = null;
                }
                if (ReferenceEquals(Terrain.Provider, _terrainProvider))
                {
                    Terrain.Provider = null;
                }

                if (ReferenceEquals(UnityEngine.Playables.PlayableDirector.Provider, this))
                {
                    UnityEngine.Playables.PlayableDirector.Provider = null;
                }

                if (ReferenceEquals(SkinnedMeshRenderer.Provider, this))
                {
                    SkinnedMeshRenderer.Provider = null;
                }
                if (result != 0)
                {
                    string? error = GetErrorMessage();
                    if (string.IsNullOrEmpty(error))
                    {
                        throw new InvalidOperationException("Failed to destroy native runtime (error code " + result.ToString(CultureInfo.InvariantCulture) + ").");
                    }
                    throw new InvalidOperationException("Failed to destroy native runtime (error code " + result.ToString(CultureInfo.InvariantCulture) + "): " + error);
                }
            }
        }

        private void ThrowIfDisposed()
        {
            ObjectDisposedException.ThrowIf(_isDisposed, this);
        }

        private void DispatchApplicationCallback(Action<MonoBehaviour> action)
        {
            if (_scripts.Count == 0)
            {
                return;
            }

            List<ulong> handles = new List<ulong>(_scripts.Keys);
            handles.Sort();
            for (int index = 0; index < handles.Count; index++)
            {
                if (_scripts.TryGetValue(handles[index], out MonoBehaviour? script) && IsEligible(script))
                {
                    MonoBehaviour target = script!;
                    InvokeWithOrigin(target, action);
                }
            }
        }

        private void UpdateProjectMetadata(string scenePath)
        {
            string? projectRoot = null;
            if (File.Exists(scenePath))
            {
                projectRoot = ResolveProjectRoot(scenePath, out string resolvedDataPath);
                _dataPath = resolvedDataPath;
            }
            else
            {
                string fullScenePath = Path.Combine(Directory.GetCurrentDirectory(), scenePath);
                string? sceneDir = Path.GetDirectoryName(fullScenePath);
                _dataPath = string.IsNullOrEmpty(sceneDir)
                    ? Path.GetFullPath(Path.Combine(Directory.GetCurrentDirectory(), "Assets"))
                    : sceneDir;
            }

            ExecutionOrderSettings.LoadProject(projectRoot);

            if (!TryReadNativeIdentity(RuntimeInterop.unitas_runtime_company_name, out string company))
            {
                company = string.Empty;
            }

            if (!TryReadNativeIdentity(RuntimeInterop.unitas_runtime_product_name, out string product))
            {
                product = string.Empty;
            }

            if (!TryReadNativeIdentity(RuntimeInterop.unitas_runtime_project_version, out string version))
            {
                version = string.Empty;
            }

            if (string.IsNullOrEmpty(product))
            {
                if (!string.IsNullOrEmpty(projectRoot))
                {
                    string folderName = Path.GetFileName(projectRoot.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar));
                    product = string.IsNullOrEmpty(folderName) ? "UnitasProduct" : folderName;
                }
                else
                {
                    product = "UnitasProduct";
                }
            }

            _companyName = string.IsNullOrEmpty(company) ? "DefaultCompany" : company;
            _productName = product;
            _projectVersion = string.IsNullOrEmpty(version) ? "0.1" : version;
            ScanProjectResources(!string.IsNullOrEmpty(projectRoot) ? projectRoot : _dataPath);
        }

        public int ScanProjectResources(string projectOrAssetsRoot)
        {
            ThrowIfDisposed();
            if (string.IsNullOrEmpty(projectOrAssetsRoot) || !Directory.Exists(projectOrAssetsRoot))
            {
                return 0;
            }

            string fullRoot = Path.GetFullPath(projectOrAssetsRoot);
            if (!TryWriteStringToPathBuffer(fullRoot, out IntPtr buffer, out ulong length))
            {
                return 0;
            }

            int byteLength;
            try
            {
                byteLength = RuntimeInterop.unitas_runtime_resources_scan(_runtimeHandle, buffer, length);
            }
            catch (EntryPointNotFoundException)
            {
                return 0;
            }
            catch (DllNotFoundException)
            {
                return 0;
            }

            if (byteLength <= 0)
            {
                return 0;
            }

            IntPtr manifestBuffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)byteLength);
            if (manifestBuffer == IntPtr.Zero)
            {
                return 0;
            }

            string? manifest = Marshal.PtrToStringUTF8(manifestBuffer, byteLength);
            if (string.IsNullOrEmpty(manifest))
            {
                return 0;
            }

            int discoveredCount = 0;
            string[] lines = manifest.Split('\n', StringSplitOptions.RemoveEmptyEntries);
            for (int index = 0; index < lines.Length; index++)
            {
                string line = lines[index].TrimEnd('\r');
                string[] columns = line.Split('\t');
                if (columns.Length < 3)
                {
                    continue;
                }

                string resourcePath = columns[1];
                string filePath = columns[2];
                string? resourcesRoot = ExtractResourcesRootDirectory(filePath, resourcePath);
                if (!string.IsNullOrEmpty(resourcesRoot))
                {
                    Resources.AddSearchRoot(resourcesRoot);
                }

                discoveredCount++;
            }

            return discoveredCount;
        }

        private static string? ExtractResourcesRootDirectory(string filePath, string resourcePath)
        {
            if (string.IsNullOrEmpty(filePath) || string.IsNullOrEmpty(resourcePath))
            {
                return null;
            }

            string[] segments = resourcePath.Split('/', StringSplitOptions.RemoveEmptyEntries);
            if (segments.Length == 0)
            {
                return null;
            }

            string? current = filePath;
            for (int index = 0; index < segments.Length; index++)
            {
                current = Path.GetDirectoryName(current);
                if (string.IsNullOrEmpty(current))
                {
                    return null;
                }
            }

            string leaf = Path.GetFileName(current.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar));
            if (string.Equals(leaf, "Resources", StringComparison.OrdinalIgnoreCase))
            {
                return current;
            }

            return null;
        }

        private bool TryReadNativeIdentity(Func<ulong, int> nativeQuery, out string value)
        {
            value = string.Empty;
            int byteLength;
            try
            {
                byteLength = nativeQuery(_runtimeHandle);
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }

            if (byteLength <= 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)byteLength);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            string? decoded = Marshal.PtrToStringUTF8(buffer, byteLength);
            if (string.IsNullOrEmpty(decoded))
            {
                return false;
            }

            value = decoded;
            return true;
        }

        private static string? ResolveProjectRoot(string scenePath, out string dataPath)
        {
            string fullScenePath = File.Exists(scenePath)
                ? Path.GetFullPath(scenePath)
                : Path.Combine(Directory.GetCurrentDirectory(), scenePath);
            string? current = Path.GetDirectoryName(fullScenePath);
            string? assetsDirectory = null;

            while (!string.IsNullOrEmpty(current))
            {
                string dirName = Path.GetFileName(current);
                if (string.Equals(dirName, "Assets", StringComparison.OrdinalIgnoreCase))
                {
                    assetsDirectory = current;
                }

                string settingsCandidate = Path.Combine(current, "ProjectSettings");
                if (Directory.Exists(settingsCandidate))
                {
                    string candidateAssets = Path.Combine(current, "Assets");
                    dataPath = Directory.Exists(candidateAssets) ? candidateAssets : current;
                    return current;
                }

                current = Path.GetDirectoryName(current);
            }

            if (!string.IsNullOrEmpty(assetsDirectory))
            {
                dataPath = assetsDirectory;
                return Path.GetDirectoryName(assetsDirectory);
            }

            string? sceneDir = Path.GetDirectoryName(fullScenePath);
            dataPath = string.IsNullOrEmpty(sceneDir)
                ? Path.GetFullPath(Path.Combine(Directory.GetCurrentDirectory(), "Assets"))
                : sceneDir;
            return null;
        }

        public void Dispose()
        {
            Shutdown();
            GC.SuppressFinalize(this);
        }

        public string? GetErrorMessage()
        {
            IntPtr errorPtr = RuntimeInterop.unitas_runtime_error_message(_runtimeHandle);
            if (errorPtr == IntPtr.Zero)
            {
                return null;
            }
            return Marshal.PtrToStringUTF8(errorPtr);
        }

        private bool TryWriteStringToPathBuffer(string text, out IntPtr buffer, out ulong length)
        {
            buffer = IntPtr.Zero;
            length = 0;
            if (string.IsNullOrEmpty(text))
            {
                return false;
            }
            byte[] utf8Bytes = Encoding.UTF8.GetBytes(text);
            buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)utf8Bytes.Length);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }
            Marshal.Copy(utf8Bytes, 0, buffer, utf8Bytes.Length);
            length = (ulong)utf8Bytes.Length;
            return true;
        }

        private void ThrowRuntimeError(string prefix, int errorCode)
        {
            string? error = GetErrorMessage();
            string codeStr = errorCode.ToString(CultureInfo.InvariantCulture);
            if (string.IsNullOrEmpty(error))
            {
                throw new InvalidOperationException(prefix + " (error code " + codeStr + ").");
            }
            throw new InvalidOperationException(prefix + " (error code " + codeStr + "): " + error);
        }

        private const int RuntimeCreateStackSizeBytes = 8 * 1024 * 1024;

        private static readonly ThreadLocal<bool> CreatingRuntimeOnIsolatedStack =
            new ThreadLocal<bool>(() => false);

        private static ulong CreateRuntimeHandle()
        {
            if (CreatingRuntimeOnIsolatedStack.Value)
            {
                return CreateRuntimeHandleCore();
            }

            ulong handle = 0;
            Exception? error = null;
            Thread worker = new Thread(
                () =>
                {
                    CreatingRuntimeOnIsolatedStack.Value = true;
                    try
                    {
                        handle = CreateRuntimeHandleCore();
                    }
                    catch (Exception thrown)
                    {
                        error = thrown;
                    }
                },
                RuntimeCreateStackSizeBytes)
            {
                IsBackground = true,
                Name = "Unitas.Bridge.CreateRuntimeHandle",
            };
            worker.Start();
            worker.Join();
            if (error != null)
            {
                ExceptionDispatchInfo.Capture(error).Throw();
            }

            return handle;
        }

        private static ulong CreateRuntimeHandleCore()
        {
            ulong handle = RuntimeInterop.unitas_runtime_new();
            if (handle == 0)
            {
                throw new InvalidOperationException("Failed to create native runtime instance.");
            }
            return handle;
        }

        private ulong OnCreateScript(ulong entity, ulong guidHi, ulong guidLo)
        {
            AlignSceneEntityBase(entity, guidHi, guidLo);
            if (!ScriptGlueRegistry.TryCreate(guidHi, guidLo, out MonoBehaviour? script, out IUnitasMessageHandler? _) || script is null)
            {
                return 0;
            }
            if (_sceneScriptFields.TryGetValue((entity, guidHi, guidLo), out string? fieldsJson)
                && !string.IsNullOrEmpty(fieldsJson))
            {
                ScriptGlueRegistry.TryApplySceneFields(guidHi, guidLo, script, fieldsJson);
            }
            _lastCreatedScript = script;
            ulong handle = _nextScriptHandle++;
            _scripts[handle] = script;
            _entityScripts[entity] = handle;
            if (!_entityScriptHandles.TryGetValue(entity, out List<ulong>? handleList))
            {
                handleList = new List<ulong>();
                _entityScriptHandles[entity] = handleList;
            }
            handleList.Add(handle);
            GameObject? owner = script.gameObject;
            if (owner == null || owner.IsDestroyed)
            {
                if (!_entityGameObjects.TryGetValue(entity, out owner) || owner == null || owner.IsDestroyed)
                {
                    string objectName = string.IsNullOrEmpty(script.name)
                        ? (_sceneObjectNames.TryGetValue(entity, out string? parsedName) && !string.IsNullOrEmpty(parsedName)
                            ? parsedName
                            : "GameObject")
                        : script.name;
                    using (GameObject.SuppressRuntimeCreation())
                    {
                        owner = new GameObject(objectName);
                    }
                }
                owner.AttachComponent(script, script.AttachedRuntimeType ?? typeof(MonoBehaviour));
            }
            _entityGameObjects[entity] = owner;
            owner.AssignNativeEntityId(entity);
            if (IsSceneEntity(entity) && !_materializedSceneEntities.Contains(entity))
            {
                _materializedSceneEntities.Add(entity);
            }
            ApplySceneTransform(entity, owner);
            WireSceneParent(entity, owner);
            ApplyScenePhysicsComponents(entity, owner);
            if (TryGetConfig(entity, out CharacterControllerConfig ccConfig))
            {
                CharacterController controller = owner.GetComponent<CharacterController>() ?? owner.AddComponent<CharacterController>();
                controller.radius = ccConfig.Radius;
                controller.height = ccConfig.Height;
                controller.center = ccConfig.Center;
                controller.slopeLimit = ccConfig.SlopeLimit;
                controller.stepOffset = ccConfig.StepOffset;
                controller.skinWidth = ccConfig.SkinWidth;
                controller.minMoveDistance = ccConfig.MinMoveDistance;
                controller.enabled = ccConfig.Enabled;
            }
            ApplySceneAudioSourceComponent(entity, owner);
            SyncSimulatedTransform(owner);
            ApplySceneUiComponent(entity, guidHi, guidLo, script);
            return handle;
        }

        /// <summary>Reads the high and low half of a script GUID without failing on a malformed one.</summary>
        private static bool TryParseScriptGuid(string guidHex, out ulong guidHi, out ulong guidLo)
        {
            guidHi = 0;
            guidLo = 0;
            if (guidHex.Length != 32)
            {
                return false;
            }

            if (!ulong.TryParse(guidHex.AsSpan(0, 16), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out guidHi))
            {
                return false;
            }

            return ulong.TryParse(guidHex.AsSpan(16, 16), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out guidLo);
        }

        private void OnAwake(ulong scriptHandle)
        {
            SyncSimulatedTransforms();
            if (_scripts.TryGetValue(scriptHandle, out MonoBehaviour? script))
            {
                InvokeWithOrigin(script, script.Awake);
            }
        }

        private void OnOnEnable(ulong scriptHandle)
        {
            if (_scripts.TryGetValue(scriptHandle, out MonoBehaviour? script) && IsEligible(script))
            {
                InvokeWithOrigin(script!, script!.OnEnable);
            }
        }

        private void OnStart(ulong scriptHandle)
        {
            if (_pendingAfterSceneLoadRuntimeInit)
            {
                _pendingAfterSceneLoadRuntimeInit = false;
                RunRuntimeInitializeLoadTypeOnce(RuntimeInitializeLoadType.AfterSceneLoad);
            }
            if (_deferStartDuringSceneLoad)
            {
                _deferredStartHandles.Add(scriptHandle);
                return;
            }
            SyncSimulatedTransforms();
            if (_scripts.TryGetValue(scriptHandle, out MonoBehaviour? script) && IsEligible(script))
            {
                InvokeWithOrigin(script!, script!.Start);
            }
        }

        private void OnFixedUpdate(ulong scriptHandle, double fixedDeltaSeconds)
        {
            DispatchImgui();
            EnsureInputSystemUpdatedForTick();
            SyncSimulatedTransforms();
            _fixedUpdatePhaseHandles.Add(scriptHandle);
            if (_scripts.Count > 0 && _fixedUpdatePhaseHandles.Count >= _scripts.Count)
            {
                DispatchPhaseInExecutionOrder(_fixedUpdatePhaseHandles, script => script.FixedUpdate());
                _fixedUpdatePhaseHandles.Clear();
                PumpFixedSafely();
            }
        }

        private void OnUpdate(ulong scriptHandle, double deltaSeconds)
        {
            DispatchImgui();
            EnsureInputSystemUpdatedForTick();
            SyncSimulatedTransforms();
            _updatePhaseHandles.Add(scriptHandle);
            if (_scripts.Count > 0 && _updatePhaseHandles.Count >= _scripts.Count)
            {
                DispatchPhaseInExecutionOrder(_updatePhaseHandles, script => script.Update());
                _updatePhaseHandles.Clear();
            }
        }

        private void OnLateUpdate(ulong scriptHandle, double deltaSeconds)
        {
            EnsureInputSystemUpdatedForTick();
            SyncSimulatedTransforms();
            _lateUpdatePhaseHandles.Add(scriptHandle);
            if (_scripts.Count > 0 && _lateUpdatePhaseHandles.Count >= _scripts.Count)
            {
                DispatchPhaseInExecutionOrder(_lateUpdatePhaseHandles, script => script.LateUpdate());
                _lateUpdatePhaseHandles.Clear();
                PumpFrameSafely();
            }
        }

        private void EnsureInputSystemUpdatedForTick()
        {
            if (_inputSystemUpdatedThisTick)
            {
                return;
            }
            _inputSystemUpdatedThisTick = true;
            UnityEngine.InputSystem.InputSystem.Update();
        }

        private void DispatchPhaseInExecutionOrder(List<ulong> phaseHandles, Action<MonoBehaviour> callback)
        {
            List<(MonoBehaviour Script, int Order, int Index)> pending = _pendingDispatch;
            pending.Clear();
            for (int i = 0; i < phaseHandles.Count; i++)
            {
                if (_scripts.TryGetValue(phaseHandles[i], out MonoBehaviour? script) && IsEligible(script))
                {
                    pending.Add((script!, MonoBehaviour.GetEffectiveExecutionOrder(script!), i));
                }
            }
            pending.Sort((left, right) =>
            {
                int cmp = left.Order.CompareTo(right.Order);
                return cmp != 0 ? cmp : left.Index.CompareTo(right.Index);
            });
            for (int i = 0; i < pending.Count; i++)
            {
                MonoBehaviour script = pending[i].Script;
                if (!IsEligible(script))
                {
                    continue;
                }
                InvokeWithOrigin(script, callback);
            }
        }

        private void WarnOnLeftoverPhaseHandles()
        {
            if (_fixedUpdatePhaseHandles.Count + _updatePhaseHandles.Count + _lateUpdatePhaseHandles.Count > 0)
            {
                Debug.LogWarning("BridgeHost: dropping incomplete script phase from the previous tick");
            }
        }

        private void OnOnDisable(ulong scriptHandle)
        {
            if (_scripts.TryGetValue(scriptHandle, out MonoBehaviour? script) && IsEligible(script))
            {
                InvokeWithOrigin(script!, script!.OnDisable);
            }
        }

        private void OnDestroy(ulong scriptHandle)
        {
            if (!_scripts.TryGetValue(scriptHandle, out MonoBehaviour? script))
            {
                return;
            }

            ulong entity = EntityForScript(scriptHandle);
            if (entity != 0 && _entityScriptHandles.TryGetValue(entity, out List<ulong>? list))
            {
                list.Remove(scriptHandle);
                if (list.Count == 0)
                {
                    _entityScriptHandles.Remove(entity);
                }
            }

            if (script == null)
            {
                OwnerDestroyedSafely(script!);
                _scripts.Remove(scriptHandle);
                return;
            }

            InvokeWithOrigin(script, script.OnDestroy);
            OwnerDestroyedSafely(script);
            _scripts.Remove(scriptHandle);
        }

        private void OnCollision(ulong entityA, ulong entityB, uint phase)
        {
            SyncSimulatedTransforms();
            bool is2d = (phase & ContactPhase2DFlag) != 0;
            uint phaseCode = phase & ~ContactPhase2DFlag;
            if (is2d)
            {
                DispatchCollision2DToRecipient(entityA, entityB, phaseCode);
                return;
            }
            GameObject? otherB = ResolveGameObjectByEntity(entityB);
            GameObject? otherA = ResolveGameObjectByEntity(entityA);

            if (_entityScriptHandles.TryGetValue(entityA, out List<ulong>? handlesA))
            {
                List<ulong> snapshotA = new List<ulong>(handlesA);
                for (int i = 0; i < snapshotA.Count; i++)
                {
                    if (_scripts.TryGetValue(snapshotA[i], out MonoBehaviour? scriptA) && IsEligible(scriptA))
                    {
                        DispatchCollision(scriptA!, new Collision(otherB, entityA, entityB), phaseCode);
                    }
                }
            }
            else
            {
                MonoBehaviour? scriptA = FindScriptByEntity(entityA);
                if (IsEligible(scriptA))
                {
                    DispatchCollision(scriptA!, new Collision(otherB, entityA, entityB), phaseCode);
                }
            }

            if (entityB != entityA)
            {
                if (_entityScriptHandles.TryGetValue(entityB, out List<ulong>? handlesB))
                {
                    List<ulong> snapshotB = new List<ulong>(handlesB);
                    for (int i = 0; i < snapshotB.Count; i++)
                    {
                        if (_scripts.TryGetValue(snapshotB[i], out MonoBehaviour? scriptB) && IsEligible(scriptB))
                        {
                            DispatchCollision(scriptB!, new Collision(otherA, entityA, entityB), phaseCode);
                        }
                    }
                }
                else
                {
                    MonoBehaviour? scriptB = FindScriptByEntity(entityB);
                    if (IsEligible(scriptB))
                    {
                        DispatchCollision(scriptB!, new Collision(otherA, entityA, entityB), phaseCode);
                    }
                }
            }
        }

        private void OnTrigger(ulong entityA, ulong entityB, uint phase)
        {
            SyncSimulatedTransforms();
            bool is2d = (phase & ContactPhase2DFlag) != 0;
            uint phaseCode = phase & ~ContactPhase2DFlag;
            if (is2d)
            {
                DispatchTrigger2DToRecipient(entityA, entityB, phaseCode);
                return;
            }
            Collider? colliderB = ResolveColliderByEntity(entityB);
            Collider? colliderA = ResolveColliderByEntity(entityA);

            if (_entityScriptHandles.TryGetValue(entityA, out List<ulong>? handlesA))
            {
                List<ulong> snapshotA = new List<ulong>(handlesA);
                for (int i = 0; i < snapshotA.Count; i++)
                {
                    if (_scripts.TryGetValue(snapshotA[i], out MonoBehaviour? scriptA) && IsEligible(scriptA))
                    {
                        DispatchTrigger(scriptA!, colliderB, phaseCode);
                    }
                }
            }
            else
            {
                MonoBehaviour? scriptA = FindScriptByEntity(entityA);
                if (IsEligible(scriptA))
                {
                    DispatchTrigger(scriptA!, colliderB, phaseCode);
                }
            }

            if (entityB != entityA)
            {
                if (_entityScriptHandles.TryGetValue(entityB, out List<ulong>? handlesB))
                {
                    List<ulong> snapshotB = new List<ulong>(handlesB);
                    for (int i = 0; i < snapshotB.Count; i++)
                    {
                        if (_scripts.TryGetValue(snapshotB[i], out MonoBehaviour? scriptB) && IsEligible(scriptB))
                        {
                            DispatchTrigger(scriptB!, colliderA, phaseCode);
                        }
                    }
                }
                else
                {
                    MonoBehaviour? scriptB = FindScriptByEntity(entityB);
                    if (IsEligible(scriptB))
                    {
                        DispatchTrigger(scriptB!, colliderA, phaseCode);
                    }
                }
            }
        }


        private void SyncNavigationAgentTransforms()
        {
            if (UnityEngine.AI.NavMesh.Provider == null || _entityGameObjects.Count == 0)
            {
                return;
            }

            foreach (KeyValuePair<ulong, GameObject> entry in _entityGameObjects)
            {
                GameObject? owner = entry.Value;
                if (owner == null || owner.IsDestroyed || owner.NativeEntityId == 0)
                {
                    continue;
                }

                UnityEngine.AI.NavMeshAgent? agent = owner.GetComponent<UnityEngine.AI.NavMeshAgent>();
                if (agent != null)
                {
                    agent.ApplySimulatedPositionToTransform();
                }
            }
        }

        private void SyncSimulatedTransforms()
        {
            foreach (KeyValuePair<ulong, MonoBehaviour> entry in _scripts)
            {
                MonoBehaviour? script = entry.Value;
                GameObject? owner = script == null ? null : script.gameObject;
                if (owner != null)
                {
                    SyncSimulatedTransform(owner);
                }
            }
            SyncNavigationAgentTransforms();
            SyncPlayableTransforms();
        }

        private void SyncSimulatedTransform(GameObject owner)
        {
            if (owner.IsDestroyed || owner.NativeEntityId == 0)
            {
                return;
            }
            Rigidbody? body = owner.GetComponent<Rigidbody>();
            bool hasDynamicBody = body != null && !body.isKinematic;
            bool hasDynamicMetadata = _sceneRigidbodies.TryGetValue(owner.NativeEntityId, out SceneRigidbodyMetadata metadata) && !metadata.IsKinematic;
            Rigidbody2D? body2D = owner.GetComponent<Rigidbody2D>();
            bool hasSimulatedBody2D = body2D != null && body2D.bodyType != RigidbodyType2D.Static;
            bool hasSimulatedMetadata2D = _sceneRigidbodies2D.TryGetValue(owner.NativeEntityId, out SceneRigidbody2DMetadata metadata2D) && metadata2D.BodyType != RigidbodyType2D.Static;
            if (!hasDynamicBody && !hasDynamicMetadata && !hasSimulatedBody2D && !hasSimulatedMetadata2D)
            {
                return;
            }
            if (body != null && body.isKinematic && !hasSimulatedBody2D && !hasSimulatedMetadata2D)
            {
                return;
            }
            if (TryGetBodyPosition(owner.NativeEntityId, out Vector3 simulatedPosition))
            {
                owner.transform.SeedPositionFromNative(simulatedPosition);
            }
        }

        private MonoBehaviour? FindScriptByEntity(ulong entity)
        {
            if (_entityScripts.TryGetValue(entity, out ulong scriptHandle) && _scripts.TryGetValue(scriptHandle, out MonoBehaviour? script))
            {
                return script;
            }
            return null;
        }

        private static void DispatchCollision(MonoBehaviour script, Collision collision, uint phase)
        {
            switch (phase)
            {
                case CollisionPhaseEnter:
                    InvokeWithOrigin(script, () => script.OnCollisionEnter(collision));
                    break;
                case CollisionPhaseStay:
                    InvokeWithOrigin(script, () => script.OnCollisionStay(collision));
                    break;
                case CollisionPhaseExit:
                    InvokeWithOrigin(script, () => script.OnCollisionExit(collision));
                    break;
                default:
                    break;
            }
        }

        private void DispatchCollision2DToRecipient(ulong entityA, ulong entityB, uint phase)
        {
            GameObject? other = ResolveGameObjectByEntity(entityB);
            if (_entityScriptHandles.TryGetValue(entityA, out List<ulong>? handles))
            {
                List<ulong> snapshot = new List<ulong>(handles);
                for (int index = 0; index < snapshot.Count; index++)
                {
                    if (_scripts.TryGetValue(snapshot[index], out MonoBehaviour? script) && IsEligible(script))
                    {
                        DispatchCollision2D(script!, new Collision2D(other, entityA, entityB), phase);
                    }
                }
                return;
            }
            MonoBehaviour? scriptA = FindScriptByEntity(entityA);
            if (IsEligible(scriptA))
            {
                DispatchCollision2D(scriptA!, new Collision2D(other, entityA, entityB), phase);
            }
        }

        private static void DispatchCollision2D(MonoBehaviour script, Collision2D collision, uint phase)
        {
            switch (phase)
            {
                case CollisionPhaseEnter:
                    InvokeWithOrigin(script, () => script.OnCollisionEnter2D(collision));
                    break;
                case CollisionPhaseStay:
                    InvokeWithOrigin(script, () => script.OnCollisionStay2D(collision));
                    break;
                case CollisionPhaseExit:
                    InvokeWithOrigin(script, () => script.OnCollisionExit2D(collision));
                    break;
                default:
                    break;
            }
        }

        private static void DispatchTrigger(MonoBehaviour script, Collider? other, uint phase)
        {
            switch (phase)
            {
                case CollisionPhaseEnter:
                    InvokeWithOrigin(script, () => script.OnTriggerEnter(other));
                    break;
                case CollisionPhaseStay:
                    InvokeWithOrigin(script, () => script.OnTriggerStay(other));
                    break;
                case CollisionPhaseExit:
                    InvokeWithOrigin(script, () => script.OnTriggerExit(other));
                    break;
                default:
                    break;
            }
        }

        private void DispatchTrigger2DToRecipient(ulong entityA, ulong entityB, uint phase)
        {
            Collider2D? other = ResolveCollider2DByEntity(entityB);
            if (_entityScriptHandles.TryGetValue(entityA, out List<ulong>? handles))
            {
                List<ulong> snapshot = new List<ulong>(handles);
                for (int index = 0; index < snapshot.Count; index++)
                {
                    if (_scripts.TryGetValue(snapshot[index], out MonoBehaviour? script) && IsEligible(script))
                    {
                        DispatchTrigger2D(script!, other, phase);
                    }
                }
                return;
            }
            MonoBehaviour? scriptA = FindScriptByEntity(entityA);
            if (IsEligible(scriptA))
            {
                DispatchTrigger2D(scriptA!, other, phase);
            }
        }

        private static void DispatchTrigger2D(MonoBehaviour script, Collider2D? other, uint phase)
        {
            switch (phase)
            {
                case CollisionPhaseEnter:
                    InvokeWithOrigin(script, () => script.OnTriggerEnter2D(other));
                    break;
                case CollisionPhaseStay:
                    InvokeWithOrigin(script, () => script.OnTriggerStay2D(other));
                    break;
                case CollisionPhaseExit:
                    InvokeWithOrigin(script, () => script.OnTriggerExit2D(other));
                    break;
                default:
                    break;
            }
        }

        // Animator script-event dispatch (mirrors OnCollision's entity -> script resolution).
        // The state_event callback has no layer argument; every layer the runtime drives today
        // is the default layer, so layerIndex is reported as 0.
        private const uint AnimatorStateEventKindEnter = 0;
        private const uint AnimatorStateEventKindUpdate = 1;
        private const uint AnimatorStateEventKindExit = 2;
        private const uint AnimatorStateEventKindMachineEnter = 5;
        private const uint AnimatorStateEventKindMachineExit = 6;

        private void RegisterAnimatorScriptCallbacks()
        {
            _animatorScriptEventHost = this;
            try
            {
                RuntimeInterop.unitas_runtime_set_animator_script_callbacks(
                    _runtimeHandle,
                    AnimatorStateEventCallbackBridge,
                    AnimatorIKCallbackBridge,
                    AnimatorMoveCallbackBridge);
            }
            catch (EntryPointNotFoundException)
            {
            }
            catch (DllNotFoundException)
            {
            }
        }

        private static void DispatchAnimatorStateEvent(ulong handle, ulong entity, uint kind, uint stateIndex, IntPtr stateName, uint stateNameLength, IntPtr machineName, uint machineNameLength)
        {
            try
            {
                _animatorScriptEventHost?.HandleAnimatorStateEvent(kind, entity, stateIndex, stateName, stateNameLength, machineName, machineNameLength);
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex);
            }
        }

        private static void DispatchAnimatorIK(ulong handle, ulong entity, uint layerIndex)
        {
            try
            {
                _animatorScriptEventHost?.HandleAnimatorIK(entity, layerIndex);
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex);
            }
        }

        private static uint DispatchAnimatorMove(ulong handle, ulong entity, IntPtr deltaPosition, IntPtr deltaRotation)
        {
            try
            {
                return _animatorScriptEventHost?.HandleAnimatorMove(entity, deltaPosition, deltaRotation) ?? 0U;
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex);
                return 0U;
            }
        }

        private void HandleAnimatorStateEvent(uint kind, ulong entity, uint stateIndex, IntPtr stateNamePointer, uint stateNameLength, IntPtr machineNamePointer, uint machineNameLength)
        {
            string stateName = DecodeUtf8(stateNamePointer, stateNameLength);
            string machineName = DecodeUtf8(machineNamePointer, machineNameLength);
            foreach (MonoBehaviour script in EnumerateEntityScripts(entity))
            {
                IUnitasAnimatorMessageHandler? handler = ResolveAnimatorHandler(script);
                if (handler == null || script.GetComponent<Animator>() == null)
                {
                    continue;
                }

                AnimatorStateInfo stateInfo = new AnimatorStateInfo(
                    stateName,
                    checked((int)stateIndex),
                    0f,
                    0f,
                    1f,
                    1f,
                    false,
                    Vector3.zero);
                int layer = 0;
                switch (kind)
                {
                    case AnimatorStateEventKindEnter:
                        InvokeWithOrigin(script, () => handler.DispatchAnimatorState("OnStateEnter", script.GetComponent<Animator>()!, stateInfo, layer));
                        break;
                    case AnimatorStateEventKindUpdate:
                        InvokeWithOrigin(script, () => handler.DispatchAnimatorState("OnStateUpdate", script.GetComponent<Animator>()!, stateInfo, layer));
                        break;
                    case AnimatorStateEventKindExit:
                        InvokeWithOrigin(script, () => handler.DispatchAnimatorState("OnStateExit", script.GetComponent<Animator>()!, stateInfo, layer));
                        break;
                    case AnimatorStateEventKindMachineEnter:
                        InvokeWithOrigin(script, () => handler.DispatchAnimatorMachine("OnStateMachineEnter", machineName, layer));
                        break;
                    case AnimatorStateEventKindMachineExit:
                        InvokeWithOrigin(script, () => handler.DispatchAnimatorMachine("OnStateMachineExit", machineName, layer));
                        break;
                }
            }
        }

        private void HandleAnimatorIK(ulong entity, uint layerIndex)
        {
            foreach (MonoBehaviour script in EnumerateEntityScripts(entity))
            {
                IUnitasAnimatorMessageHandler? handler = ResolveAnimatorHandler(script);
                if (handler == null || script.GetComponent<Animator>() == null)
                {
                    continue;
                }

                int capturedLayer = checked((int)layerIndex);
                InvokeWithOrigin(script, () => handler.DispatchAnimatorIK("OnAnimatorIK", capturedLayer));
            }
        }

        private uint HandleAnimatorMove(ulong entity, IntPtr deltaPositionPointer, IntPtr deltaRotationPointer)
        {
            float[] values = new float[7];
            Marshal.Copy(deltaPositionPointer, values, 0, 3);
            Marshal.Copy(deltaRotationPointer, values, 3, 4);
            Vector3 deltaPosition = new Vector3(values[0], values[1], values[2]);
            Quaternion deltaRotation = new Quaternion(values[3], values[4], values[5], values[6]);
            _animationProvider.StageRootMotion(entity, deltaPosition, deltaRotation);

            uint consumed = 0;
            foreach (MonoBehaviour script in EnumerateEntityScripts(entity))
            {
                IUnitasAnimatorMessageHandler? handler = ResolveAnimatorHandler(script);
                if (handler == null || script.GetComponent<Animator>() == null)
                {
                    continue;
                }

                bool handled = false;
                InvokeWithOrigin(script, () => handled = handler.DispatchAnimatorMove("OnAnimatorMove"));
                if (handled)
                {
                    consumed = 1;
                }
            }

            return consumed;
        }

        private IEnumerable<MonoBehaviour> EnumerateEntityScripts(ulong entity)
        {
            if (_entityScriptHandles.TryGetValue(entity, out List<ulong>? handles))
            {
                List<ulong> snapshot = new List<ulong>(handles);
                for (int i = 0; i < snapshot.Count; i++)
                {
                    if (_scripts.TryGetValue(snapshot[i], out MonoBehaviour? script) && IsEligible(script))
                    {
                        yield return script!;
                    }
                }

                yield break;
            }

            MonoBehaviour? single = FindScriptByEntity(entity);
            if (IsEligible(single))
            {
                yield return single!;
            }
        }

        private static string DecodeUtf8(IntPtr pointer, uint length)
        {
            if (pointer == IntPtr.Zero || length == 0)
            {
                return string.Empty;
            }

            return Marshal.PtrToStringUTF8(pointer, checked((int)length)) ?? string.Empty;
        }

        // The generated glue dispatches animator callbacks through the typed
        // interface; adapters registered in the animator registry keep working
        // through the same surface.
        private static IUnitasAnimatorMessageHandler? ResolveAnimatorHandler(MonoBehaviour script)
        {
            IUnitasAnimatorMessageHandler? handler = GameObject.ResolveAnimatorMessageHandler(script);
            if (handler != null)
            {
                return handler;
            }

            if (AnimatorMessages.TryGetHandler(script, out IUnitasAnimatorMessages? messages) && messages != null)
            {
                return new AnimatorMessagesDispatch(messages);
            }

            return null;
        }

        private sealed class AnimatorMessagesDispatch : IUnitasAnimatorMessageHandler
        {
            private readonly IUnitasAnimatorMessages _messages;

            public AnimatorMessagesDispatch(IUnitasAnimatorMessages messages)
            {
                _messages = messages;
            }

            public bool DispatchAnimatorState(string message, Animator animator, AnimatorStateInfo stateInfo, int layerIndex)
            {
                switch (message)
                {
                    case "OnStateEnter":
                        return _messages.OnStateEnter(animator, stateInfo, layerIndex);
                    case "OnStateUpdate":
                        return _messages.OnStateUpdate(animator, stateInfo, layerIndex);
                    case "OnStateExit":
                        return _messages.OnStateExit(animator, stateInfo, layerIndex);
                    default:
                        return false;
                }
            }

            public bool DispatchAnimatorMachine(string message, string stateMachineName, int layerIndex)
            {
                switch (message)
                {
                    case "OnStateMachineEnter":
                        return _messages.OnStateMachineEnter(stateMachineName, layerIndex);
                    case "OnStateMachineExit":
                        return _messages.OnStateMachineExit(stateMachineName, layerIndex);
                    default:
                        return false;
                }
            }

            public bool DispatchAnimatorIK(string message, int layerIndex)
            {
                return message == "OnAnimatorIK" && _messages.OnAnimatorIK(layerIndex);
            }

            public bool DispatchAnimatorMove(string message)
            {
                return message == "OnAnimatorMove" && _messages.OnAnimatorMove();
            }
        }

        // Managed-dispatch helpers for unit tests; mirrors RegisterScriptForManagedDispatch.
        internal void BindAnimatorScriptEventHostForManagedDispatch()
        {
            _animatorScriptEventHost = this;
        }

        internal ulong RegisterEntityScriptForManagedDispatch(ulong entity, MonoBehaviour script)
        {
            ulong handle = _nextScriptHandle++;
            _scripts[handle] = script;
            _entityScripts[entity] = handle;
            if (!_entityScriptHandles.TryGetValue(entity, out List<ulong>? handleList))
            {
                handleList = new List<ulong>();
                _entityScriptHandles[entity] = handleList;
            }

            handleList.Add(handle);
            return handle;
        }

        private static bool IsEligible(MonoBehaviour? script)
        {
            if (script == null || !script.isActiveAndEnabled)
            {
                return false;
            }

            return true;
        }

        private static void InvokeWithOrigin(MonoBehaviour script, Action callback)
        {
            InvokeWithOrigin(script, callback, null);
        }

        private static void InvokeWithOrigin(MonoBehaviour script, Action<MonoBehaviour> callback)
        {
            InvokeWithOrigin(script, null, callback);
        }

        // Fault isolation wrapper: the callback runs with the script as the log origin and a
        // throwing script never stops the rest of the phase.
        private static void InvokeWithOrigin(MonoBehaviour script, Action? callback, Action<MonoBehaviour>? scriptCallback)
        {
            try
            {
                ScriptLifecycle.InvokeWithOrigin(script, callback, scriptCallback);
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex, script);
            }
        }

        private static void PumpFixedSafely()
        {
            // With no coroutine and no pending continuation the pumps change nothing but still
            // allocate a snapshot per call, so the warmed dispatch path skips them.
            if (CoroutineScheduler.ActiveCount == 0 && UnitySynchronizationContext.PendingContinuationCount == 0)
            {
                return;
            }

            SceneManager.EnterCallbackScope();
            try
            {
                CoroutineScheduler.PumpFixed();
                UnitySynchronizationContext.PumpFixed();
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex);
            }
            finally
            {
                SceneManager.ExitCallbackScope();
            }
        }

        private static void PumpFrameSafely()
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
                CoroutineScheduler.PumpFrame();
                InvokeScheduler.PumpFrame();
                UnitySynchronizationContext.PumpFrame();
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex);
            }
            finally
            {
                SceneManager.ExitCallbackScope();
            }
        }

        private static void OwnerDestroyedSafely(MonoBehaviour script)
        {
            try
            {
                CoroutineScheduler.OwnerDestroyed(script);
                InvokeScheduler.OwnerDestroyed(script);
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex, script);
            }
        }

        private static void StopAllSafely(MonoBehaviour script)
        {
            try
            {
                CoroutineScheduler.StopAll(script);
                InvokeScheduler.CancelAll(script);
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex, script);
            }
        }

        private static void StopAllSafely()
        {
            try
            {
                CoroutineScheduler.StopAll();
                InvokeScheduler.StopAll();
                UnitySynchronizationContext.ReportAndClearSession();
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.LogException(ex);
            }
            finally
            {
                SceneManager.ExitCallbackScope();
            }
        }

        private void FlushDestroyedObjects()
        {
            _destroyedObjects.Clear();
            UnityEngine.Object.FlushPendingDestroys(_destroyedObjects);
            for (int index = 0; index < _destroyedObjects.Count; index++)
            {
                UnityEngine.Object destroyed = _destroyedObjects[index];
                if (destroyed is MonoBehaviour destroyedScript)
                {
                    RemoveDestroyedScriptInstance(destroyedScript);
                }
                else if (destroyed is GameObject destroyedGo)
                {
                    IReadOnlyList<Component> comps = destroyedGo.Components;
                    for (int c = 0; c < comps.Count; c++)
                    {
                        if (comps[c] is MonoBehaviour goScript)
                        {
                            RemoveDestroyedScriptInstance(goScript);
                        }
                    }
                }
                ulong entity = UnityEngine.Object.NativeEntityIdOf(destroyed);
                if (entity != 0 && OwnsDestroyedEntity(entity, destroyed))
                {
                    NativeDestroyInterop.unitas_runtime_mark_destroyed(_runtimeHandle, entity);
                    if (destroyed is GameObject)
                    {
                        _entityGameObjects.Remove(entity);
                        _entityScripts.Remove(entity);
                        _entityScriptHandles.Remove(entity);
                        _runtimeBodySnapshots.Remove(entity);
                        _runtimeCreatedEntities.Remove(entity);
                    }
                }
            }
        }

        private void RemoveDestroyedScriptInstance(MonoBehaviour destroyedScript)
        {
            ulong matchedHandle = 0;
            foreach (KeyValuePair<ulong, MonoBehaviour> entry in _scripts)
            {
                if (ReferenceEquals(entry.Value, destroyedScript))
                {
                    matchedHandle = entry.Key;
                    break;
                }
            }
            if (matchedHandle == 0)
            {
                return;
            }
            ulong entity = EntityForScript(matchedHandle);
            _scripts.Remove(matchedHandle);
            if (entity != 0)
            {
                if (_entityScriptHandles.TryGetValue(entity, out List<ulong>? list))
                {
                    list.Remove(matchedHandle);
                    if (list.Count == 0)
                    {
                        _entityScriptHandles.Remove(entity);
                    }
                }
                if (_entityScripts.TryGetValue(entity, out ulong primary) && primary == matchedHandle)
                {
                    _entityScripts.Remove(entity);
                }
            }
        }

        private bool OwnsDestroyedEntity(ulong entity, UnityEngine.Object destroyed)
        {
            if (!_entityGameObjects.TryGetValue(entity, out GameObject? current) || current == null)
            {
                return false;
            }

            if (ReferenceEquals(current, destroyed))
            {
                return true;
            }

            return destroyed is Component component && ReferenceEquals(component.OwnerOrNull, current);
        }

        private void RegisterRuntimeGameObject(ulong entity, GameObject gameObject)
        {
            if (entity == 0 || gameObject == null)
            {
                return;
            }

            _entityGameObjects[entity] = gameObject;
            _runtimeCreatedEntities.Add(entity);
        }

        public ulong CreateRuntimeObject(string name)
        {
            if (_isDisposed || _runtimeHandle == 0 || !ReferenceEquals(_sceneBackend, _defaultSceneBackend))
            {
                return 0;
            }

            string effectiveName = string.IsNullOrEmpty(name) ? "GameObject" : name;
            if (!TryWriteStringToPathBuffer(effectiveName, out IntPtr buffer, out ulong length))
            {
                return 0;
            }

            return RuntimeInterop.unitas_runtime_object_create(_runtimeHandle, (ulong)buffer.ToInt64(), length);
        }

        public Component? CreateRuntimeScript(ulong entity, Type scriptType)
        {
            if (_isDisposed || _runtimeHandle == 0 || entity == 0 || scriptType == null)
            {
                return null;
            }

            if (!ScriptGlueRegistry.TryGetOrRegisterGuidForType(scriptType, out ulong guidHi, out ulong guidLo))
            {
                return null;
            }

            _lastCreatedScript = null;
            int status = RuntimeInterop.unitas_runtime_object_attach_script(_runtimeHandle, entity, guidHi, guidLo);
            if (status != 0)
            {
                return null;
            }

            MonoBehaviour? created = _lastCreatedScript;
            _lastCreatedScript = null;
            return created;
        }

        public bool SetRuntimeTransform(ulong entity, Vector3 position, Quaternion rotation, Vector3 scale)
        {
            if (_isDisposed || _runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_object_set_transform(
                _runtimeHandle,
                entity,
                position.x,
                position.y,
                position.z,
                rotation.x,
                rotation.y,
                rotation.z,
                rotation.w,
                scale.x,
                scale.y,
                scale.z) == 0;
        }

        public bool SetRuntimeParent(ulong child, ulong parent)
        {
            if (_isDisposed || _runtimeHandle == 0 || child == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_object_set_parent(_runtimeHandle, child, parent) == 0;
        }

        public ulong GetRuntimeParent(ulong child)
        {
            if (_isDisposed || _runtimeHandle == 0 || child == 0)
            {
                return 0;
            }

            return RuntimeInterop.unitas_runtime_object_parent(_runtimeHandle, child);
        }

        public bool CreateRuntimeBody(
            ulong entity,
            RuntimeColliderShape shape,
            float radius,
            Vector3 halfExtents,
            float height,
            bool isTrigger)
        {
            if (_isDisposed || _runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            RuntimeBodySnapshot snapshot = new RuntimeBodySnapshot(
                shape,
                radius,
                halfExtents,
                height,
                isTrigger);
            bool ok = RuntimeInterop.unitas_runtime_object_create_body(
                _runtimeHandle,
                entity,
                (uint)shape,
                radius,
                halfExtents.x,
                halfExtents.y,
                halfExtents.z,
                height,
                isTrigger ? 1U : 0U) == 0;
            if (ok)
            {
                _runtimeBodySnapshots[entity] = snapshot;
            }

            return ok;
        }

        public bool DestroyRuntimeObject(ulong entity)
        {
            if (_isDisposed || _runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            NativeDestroyInterop.unitas_runtime_bind_destroy_channel(_runtimeHandle);
            return NativeDestroyInterop.unitas_runtime_mark_destroyed(_runtimeHandle, entity) == 0;
        }

        private void SyncRuntimeObjectsBeforeTick()
        {
            if (_isDisposed || _runtimeHandle == 0 || _runtimeCreatedEntities.Count == 0)
            {
                return;
            }

            List<ulong> entities = new List<ulong>(_runtimeCreatedEntities);
            for (int i = 0; i < entities.Count; i++)
            {
                ulong entity = entities[i];
                if (!_entityGameObjects.TryGetValue(entity, out GameObject? go) || go == null || go.IsDestroyed)
                {
                    continue;
                }

                // A playable output drives the pose of its entity, so the managed
                // transform must not overwrite the pose the runtime wrote.
                if (!_playableBoundEntities.Contains(entity))
                {
                    Transform t = go.transform;
                    SetRuntimeTransform(entity, t.position, t.rotation, t.lossyScale);
                }

                SphereCollider? sphere = go.GetComponent<SphereCollider>();
                if (sphere != null)
                {
                    SyncRuntimeColliderSnapshot(
                        entity,
                        new RuntimeBodySnapshot(
                            RuntimeColliderShape.Sphere,
                            sphere.radius,
                            Vector3.zero,
                            0f,
                            sphere.isTrigger));
                    continue;
                }

                BoxCollider? box = go.GetComponent<BoxCollider>();
                if (box != null)
                {
                    SyncRuntimeColliderSnapshot(
                        entity,
                        new RuntimeBodySnapshot(
                            RuntimeColliderShape.Box,
                            0f,
                            box.size * 0.5f,
                            0f,
                            box.isTrigger));
                    continue;
                }

                CapsuleCollider? capsule = go.GetComponent<CapsuleCollider>();
                if (capsule != null)
                {
                    SyncRuntimeColliderSnapshot(
                        entity,
                        new RuntimeBodySnapshot(
                            RuntimeColliderShape.Capsule,
                            capsule.radius,
                            Vector3.zero,
                            capsule.height,
                            capsule.isTrigger));
                }
            }
        }

        private void SyncRuntimeColliderSnapshot(ulong entity, RuntimeBodySnapshot desired)
        {
            if (_runtimeBodySnapshots.TryGetValue(entity, out RuntimeBodySnapshot existing)
                && existing.Matches(desired))
            {
                return;
            }

            CreateRuntimeBody(
                entity,
                desired.Shape,
                desired.Radius,
                desired.HalfExtents,
                desired.Height,
                desired.IsTrigger);
        }

        private readonly struct RuntimeBodySnapshot
        {
            public RuntimeBodySnapshot(
                RuntimeColliderShape shape,
                float radius,
                Vector3 halfExtents,
                float height,
                bool isTrigger)
            {
                Shape = shape;
                Radius = radius;
                HalfExtents = halfExtents;
                Height = height;
                IsTrigger = isTrigger;
            }

            public RuntimeColliderShape Shape { get; }

            public float Radius { get; }

            public Vector3 HalfExtents { get; }

            public float Height { get; }

            public bool IsTrigger { get; }

            public bool Matches(RuntimeBodySnapshot other)
            {
                return Shape == other.Shape
                    && Radius == other.Radius
                    && HalfExtents == other.HalfExtents
                    && Height == other.Height
                    && IsTrigger == other.IsTrigger;
            }
        }

        private static class NativeDestroyInterop
        {
            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_bind_destroy_channel(ulong runtime);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_mark_destroyed(ulong runtime, ulong entity);
        }
    }

    internal sealed class RuntimeUiToolkitProvider : UnityEngine.UIElements.IUiToolkitProvider
    {
        private const int LayoutRectValueCount = 4;
        private const uint NativeVisualElementKind = 0;
        private const uint NativeLabelKind = 1;
        private const uint NativeButtonKind = 2;
        private const uint NativeAnyElementKind = 4;

        private readonly ulong _runtimeHandle;
        private readonly float[] _rectValues = new float[LayoutRectValueCount];

        internal RuntimeUiToolkitProvider(ulong runtimeHandle)
        {
            _runtimeHandle = runtimeHandle;
        }

        public ulong CreateDocument(ulong entityId, int sortingOrder)
        {
            return RuntimeInterop.unitas_runtime_uitk_document_create(
                _runtimeHandle,
                entityId,
                sortingOrder);
        }

        public ulong DocumentRoot(ulong docId)
        {
            return RuntimeInterop.unitas_runtime_uitk_document_root(_runtimeHandle, docId);
        }

        public int LoadCookedUxml(ulong docId, byte[] bytes)
        {
            IntPtr buffer = WriteBytesToPathBuffer(bytes, out ulong length);
            return RuntimeInterop.unitas_runtime_uitk_document_load_cooked_uxml(
                _runtimeHandle,
                docId,
                (ulong)buffer.ToInt64(),
                length);
        }

        public int AddCookedUss(ulong docId, byte[] bytes)
        {
            IntPtr buffer = WriteBytesToPathBuffer(bytes, out ulong length);
            return RuntimeInterop.unitas_runtime_uitk_document_add_cooked_uss(
                _runtimeHandle,
                docId,
                (ulong)buffer.ToInt64(),
                length);
        }

        public ulong CreateElement(ulong docId, ulong parentId, uint kind, string name)
        {
            IntPtr buffer = WriteStringToPathBuffer(name, out ulong length);
            return RuntimeInterop.unitas_runtime_uitk_element_create(
                _runtimeHandle,
                docId,
                parentId,
                NativeElementKind(kind),
                (ulong)buffer.ToInt64(),
                length);
        }

        public ulong QueryElement(ulong rootId, string name, string className, uint kindFilter)
        {
            byte[] nameBytes = EncodeText(name);
            byte[] classBytes = EncodeText(className);
            int capacity = nameBytes.Length + classBytes.Length;
            IntPtr buffer = IntPtr.Zero;
            ulong nameLength = 0;
            ulong classLength = 0;
            ulong classOffset = 0;
            if (capacity > 0)
            {
                buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)capacity);
                if (buffer == IntPtr.Zero)
                {
                    return 0;
                }

                Marshal.Copy(nameBytes, 0, buffer, nameBytes.Length);
                if (classBytes.Length > 0)
                {
                    Marshal.Copy(classBytes, 0, buffer + nameBytes.Length, classBytes.Length);
                }

                nameLength = (ulong)nameBytes.Length;
                classLength = (ulong)classBytes.Length;
                classOffset = (ulong)buffer.ToInt64() + nameLength;
            }

            uint nativeFilter = kindFilter == (uint)UnityEngine.UIElements.UiElementKind.None
                ? NativeAnyElementKind
                : NativeElementKind(kindFilter);
            return RuntimeInterop.unitas_runtime_uitk_element_query(
                _runtimeHandle,
                rootId,
                (ulong)buffer.ToInt64(),
                nameLength,
                classOffset,
                classLength,
                nativeFilter);
        }

        public int SetText(ulong elementId, string text)
        {
            IntPtr buffer = WriteStringToPathBuffer(text, out ulong length);
            return RuntimeInterop.unitas_runtime_uitk_element_set_text(
                _runtimeHandle,
                elementId,
                (ulong)buffer.ToInt64(),
                length);
        }

        public int GetText(ulong elementId, out string text)
        {
            text = string.Empty;
            int byteLength = RuntimeInterop.unitas_runtime_uitk_element_get_text(_runtimeHandle, elementId);
            if (byteLength <= 0)
            {
                return byteLength;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)byteLength);
            if (buffer == IntPtr.Zero)
            {
                return -2;
            }

            byte[] bytes = new byte[byteLength];
            Marshal.Copy(buffer, bytes, 0, byteLength);
            text = Encoding.UTF8.GetString(bytes);
            return 0;
        }

        public int SetStyleF32(ulong elementId, uint propertyId, float value)
        {
            return RuntimeInterop.unitas_runtime_uitk_element_set_style_f32(
                _runtimeHandle,
                elementId,
                propertyId,
                value);
        }

        public int SetStyleColor(ulong elementId, uint propertyId, float r, float g, float b, float a)
        {
            return RuntimeInterop.unitas_runtime_uitk_element_set_style_color(
                _runtimeHandle,
                elementId,
                propertyId,
                r,
                g,
                b,
                a);
        }

        public int AddClass(ulong elementId, string className)
        {
            IntPtr buffer = WriteStringToPathBuffer(className, out ulong length);
            return RuntimeInterop.unitas_runtime_uitk_element_add_class(
                _runtimeHandle,
                elementId,
                (ulong)buffer.ToInt64(),
                length);
        }

        public int GetLayoutRect(
            ulong elementId,
            out float x,
            out float y,
            out float width,
            out float height)
        {
            x = 0f;
            y = 0f;
            width = 0f;
            height = 0f;

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(
                _runtimeHandle,
                LayoutRectValueCount * sizeof(float));
            if (buffer == IntPtr.Zero)
            {
                return -2;
            }

            int status = RuntimeInterop.unitas_runtime_uitk_element_layout_rect(
                _runtimeHandle,
                elementId,
                (ulong)buffer.ToInt64());
            if (status != 0)
            {
                return status;
            }

            Marshal.Copy(buffer, _rectValues, 0, LayoutRectValueCount);
            x = _rectValues[0];
            y = _rectValues[1];
            width = _rectValues[2];
            height = _rectValues[3];
            return 0;
        }

        public int DispatchClick(float x, float y, ulong[] results)
        {
            ulong[] ids = results ?? Array.Empty<ulong>();
            int slotCount = ids.Length > 0 ? ids.Length : 1;
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(
                _runtimeHandle,
                (ulong)(slotCount * sizeof(ulong)));
            if (buffer == IntPtr.Zero)
            {
                return -2;
            }

            int written = RuntimeInterop.unitas_runtime_uitk_dispatch_click(
                _runtimeHandle,
                x,
                y,
                (ulong)buffer.ToInt64(),
                (uint)ids.Length);
            if (written <= 0)
            {
                return 0;
            }

            byte[] raw = new byte[written * sizeof(ulong)];
            Marshal.Copy(buffer, raw, 0, raw.Length);
            for (int index = 0; index < written; index++)
            {
                ids[index] = BitConverter.ToUInt64(raw, index * sizeof(ulong));
            }

            return written;
        }

        public int TakePendingClicks(ulong[] results)
        {
            ulong[] ids = results ?? Array.Empty<ulong>();
            int slotCount = ids.Length > 0 ? ids.Length : 1;
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(
                _runtimeHandle,
                (ulong)(slotCount * sizeof(ulong)));
            if (buffer == IntPtr.Zero)
            {
                return -2;
            }

            int written = RuntimeInterop.unitas_runtime_uitk_take_clicked(
                _runtimeHandle,
                (ulong)buffer.ToInt64(),
                (uint)ids.Length);
            if (written <= 0)
            {
                return 0;
            }

            byte[] raw = new byte[written * sizeof(ulong)];
            Marshal.Copy(buffer, raw, 0, raw.Length);
            for (int index = 0; index < written; index++)
            {
                ids[index] = BitConverter.ToUInt64(raw, index * sizeof(ulong));
            }

            return written;
        }

        private static uint NativeElementKind(uint kind)
        {
            switch ((UnityEngine.UIElements.UiElementKind)kind)
            {
                case UnityEngine.UIElements.UiElementKind.TextElement:
                case UnityEngine.UIElements.UiElementKind.Label:
                    return NativeLabelKind;
                case UnityEngine.UIElements.UiElementKind.Button:
                    return NativeButtonKind;
                default:
                    return NativeVisualElementKind;
            }
        }

        private IntPtr WriteStringToPathBuffer(string text, out ulong length)
        {
            return WriteBytesToPathBuffer(EncodeText(text), out length);
        }

        private IntPtr WriteBytesToPathBuffer(byte[] bytes, out ulong length)
        {
            length = 0;
            if (bytes == null || bytes.Length == 0)
            {
                return IntPtr.Zero;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)bytes.Length);
            if (buffer == IntPtr.Zero)
            {
                return IntPtr.Zero;
            }

            Marshal.Copy(bytes, 0, buffer, bytes.Length);
            length = (ulong)bytes.Length;
            return buffer;
        }

        private static byte[] EncodeText(string text)
        {
            return string.IsNullOrEmpty(text) ? Array.Empty<byte>() : Encoding.UTF8.GetBytes(text);
        }
    }
}
