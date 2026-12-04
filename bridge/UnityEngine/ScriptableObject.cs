using System;

namespace UnityEngine
{
    /// <summary>
    /// Marks a ScriptableObject type as one the editor offers under the
    /// Assets/Create menu.
    /// </summary>
    [AttributeUsage(AttributeTargets.Class, Inherited = false)]
    public sealed class CreateAssetMenuAttribute : Attribute
    {
        /// <summary>The menu path the editor lists the type under.</summary>
        public string menuName { get; set; } = string.Empty;

        /// <summary>The file name the editor gives a new asset of the type.</summary>
        public string fileName { get; set; } = string.Empty;

        /// <summary>The order the editor sorts the menu entry by.</summary>
        public int order { get; set; }
    }

    /// <summary>
    /// Creates and destroys the ScriptableObject instances the native runtime world holds.
    /// </summary>
    public interface IScriptableObjectProvider
    {
        ulong CreateInstance(string name);

        void DestroyInstance(ulong instance);

        bool IsAlive(ulong instance);

        /// <summary>
        /// Loads a ScriptableObject asset file into an instance of the script
        /// type the asset names. The failure names the asset and the field at
        /// fault.
        /// </summary>
        bool TryLoadAsset(string assetPath, out ScriptableObject? asset, out string? error);
    }

    /// <summary>
    /// A data object the runtime world owns instead of a scene, with the Unity
    /// lifecycle callbacks and the fake-null identity every Unity object has.
    /// </summary>
    public class ScriptableObject : Object
    {
        public static IScriptableObjectProvider? Provider { get; set; }

        private ulong _nativeInstance;
        private bool _destroyDispatched;

        /// <summary>
        /// The native world instance that holds this object, or zero when the
        /// runtime holds none.
        /// </summary>
        public ulong NativeInstanceId => _nativeInstance;

        public static ScriptableObject CreateInstance(Type type)
        {
            ScriptableObject instance = CreateInstanceCore(type);

            instance.Awake();
            instance.OnEnable();
            instance.OnValidate();
            return instance;
        }

        /// <summary>
        /// Creates an instance of a ScriptableObject type, lets the caller fill
        /// the fields the asset holds, and then runs the lifecycle callbacks
        /// over the filled instance. The callbacks see the authored values.
        /// </summary>
        public static ScriptableObject CreateInstance(Type type, Action<ScriptableObject> fillFields)
        {
            if (fillFields == null)
            {
                throw new ArgumentNullException(nameof(fillFields));
            }

            ScriptableObject instance = CreateInstanceCore(type);
            fillFields(instance);

            instance.OnValidate();
            instance.Awake();
            instance.OnEnable();
            return instance;
        }

        /// <summary>
        /// Loads the ScriptableObject asset at a path. The instance holds the
        /// values the asset authors, and its OnValidate, Awake and OnEnable
        /// callbacks have run.
        /// </summary>
        public static ScriptableObject? LoadAsset(string assetPath)
        {
            IScriptableObjectProvider? provider = Provider;
            if (provider == null)
            {
                Debug.LogError("ScriptableObject.LoadAsset needs a scriptable object provider.");
                return null;
            }

            if (!provider.TryLoadAsset(assetPath, out ScriptableObject? asset, out string? error))
            {
                Debug.LogError(error ?? ("the asset " + assetPath + " cannot be loaded."));
                return null;
            }

            return asset;
        }

        private static ScriptableObject CreateInstanceCore(Type type)
        {
            if (type == null)
            {
                throw new ArgumentNullException(nameof(type));
            }

            if (!typeof(ScriptableObject).IsAssignableFrom(type))
            {
                throw new ArgumentException(
                    "Type must derive from UnityEngine.ScriptableObject.",
                    nameof(type));
            }

            ScriptableObject instance = (ScriptableObject)Activator.CreateInstance(type)!;
            instance.name = type.Name;
            IScriptableObjectProvider? provider = Provider;
            if (provider != null)
            {
                ulong native = provider.CreateInstance(type.Name);
                if (native != 0UL)
                {
                    instance._nativeInstance = native;
                }
            }

            return instance;
        }

        public static T CreateInstance<T>() where T : ScriptableObject
        {
            return (T)CreateInstance(typeof(T));
        }

        /// <summary>
        /// Destroys a ScriptableObject, dispatching OnDisable and then OnDestroy
        /// before the native world drops the instance. The base
        /// <see cref="Object.Destroy"/> routes a ScriptableObject here as well,
        /// so every destroy spelling reaches the same teardown.
        /// </summary>
        public new static void Destroy(Object? obj)
        {
            if (obj is ScriptableObject instance)
            {
                instance.DestroyInstance();
                return;
            }

            Object.Destroy(obj);
        }

        public virtual void Awake()
        {
        }

        public virtual void OnEnable()
        {
        }

        public virtual void OnValidate()
        {
        }

        public virtual void OnDisable()
        {
        }

        public virtual void OnDestroy()
        {
        }

        internal void DestroyInstance()
        {
            if (IsDestroyed || _destroyDispatched)
            {
                return;
            }

            _destroyDispatched = true;
            OnDisable();
            OnDestroy();
            ReleaseNativeInstance();
            Object.Destroy(this);
        }

        private void ReleaseNativeInstance()
        {
            if (_nativeInstance == 0UL)
            {
                return;
            }

            ulong instance = _nativeInstance;
            _nativeInstance = 0UL;
            Provider?.DestroyInstance(instance);
        }
    }
}
