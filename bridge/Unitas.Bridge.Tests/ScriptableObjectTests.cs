using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public sealed class ScriptableObjectProbe : ScriptableObject
    {
        private readonly List<string> _events = new List<string>();

        public IReadOnlyList<string> Events => _events;

        public string ObservedOrder => string.Join(", ", _events);

        public override void Awake()
        {
            _events.Add("Awake");
        }

        public override void OnEnable()
        {
            _events.Add("OnEnable");
        }

        public override void OnValidate()
        {
            _events.Add("OnValidate");
        }

        public override void OnDisable()
        {
            _events.Add("OnDisable");
        }

        public override void OnDestroy()
        {
            _events.Add("OnDestroy");
        }
    }

    /// <summary>
    /// A ScriptableObject type with the fields a ScriptableObject asset holds.
    /// </summary>
    public sealed class ScriptableObjectConfigProbe : ScriptableObject
    {
        public enum BossMode
        {
            Easy = 0,
            Normal = 1,
            Hard = 2,
        }

        public int maxHealth = 100;
        public float speed = 1f;
        public bool invincible;
        public string title = "none";
        public Vector2 spawn;
        public Vector3 offset;
        public Color tint;
        public List<int> phases = new List<int>();
        public BossMode mode = BossMode.Easy;

        private readonly List<string> _events = new List<string>();

        public IReadOnlyList<string> Events => _events;

        public string ObservedOrder => string.Join(", ", _events);

        public override void Awake()
        {
            _events.Add("Awake");
        }

        public override void OnEnable()
        {
            _events.Add("OnEnable");
        }

        public override void OnValidate()
        {
            _events.Add("OnValidate");
            if (maxHealth > 50)
            {
                maxHealth = 50;
            }
        }
    }

    /// <summary>
    /// A ScriptableObject type the editor offers under the create menu.
    /// </summary>
    [CreateAssetMenu(menuName = "Assets/Create/Boss Config", fileName = "BossConfig", order = 10)]
    public sealed class ScriptableObjectMenuProbe : ScriptableObject
    {
    }

    public static class ScriptableObjectTests
    {
        private const string AssetGuid = "0123456789abcdef0123456789abcdef";
        private const string ScriptGuid = "fedcba9876543210fedcba9876543210";

        private const string AssetYaml = "%YAML 1.1\n"
            + "%TAG !u! tag:unity3d.com,2011:\n"
            + "--- !u!114 &11400000\n"
            + "MonoBehaviour:\n"
            + "  m_ObjectHideFlags: 0\n"
            + "  m_CorrespondingSourceObject: {fileID: 0}\n"
            + "  m_PrefabInstance: {fileID: 0}\n"
            + "  m_PrefabAsset: {fileID: 0}\n"
            + "  m_GameObject: {fileID: 0}\n"
            + "  m_Enabled: 1\n"
            + "  m_EditorHideFlags: 0\n"
            + "  m_Script: {fileID: 11500000, guid: " + ScriptGuid + ", type: 3}\n"
            + "  m_Name: BossConfig\n"
            + "  m_EditorClassIdentifier:\n"
            + "  maxHealth: 100\n"
            + "  speed: 2.5\n"
            + "  invincible: 1\n"
            + "  title: Boss\n"
            + "  spawn: {x: 1, y: 2}\n"
            + "  offset: {x: 1, y: 2, z: 3}\n"
            + "  tint: {r: 1, g: 0.5, b: 0.25, a: 1}\n"
            + "  phases:\n"
            + "  - 1\n"
            + "  - 2\n"
            + "  mode: 2\n";

        private const string MalformedAssetYaml = "%YAML 1.1\n"
            + "%TAG !u! tag:unity3d.com,2011:\n"
            + "--- !u!114 &11400000\n"
            + "MonoBehaviour:\n"
            + "  m_Script: {fileID: 11500000, guid: " + ScriptGuid + ", type: 3}\n"
            + "  m_Name: BrokenConfig\n"
            + "  maxHealth: many\n";

        public static int Run()
        {
            int failuresBefore = Check.FailureCount;
            TestScriptableObjectCreateInstanceLifecycle();
            TestScriptableObjectDestroyFakeNullAndDoubleDestroy();
            TestScriptableObjectDestroyThroughObjectReference();
            TestScriptableObjectAssetLoadsItsFields();
            TestScriptableObjectAssetReportsTheFieldAtFault();
            TestCreateAssetMenuAttribute();
            return Check.FailureCount - failuresBefore;
        }

        private static void TestScriptableObjectCreateInstanceLifecycle()
        {
            using (BridgeHost host = new BridgeHost())
            {
                ScriptableObject.Provider = new ScriptableObjectProvider(host.Handle);
                ScriptableObjectProbe probe = ScriptableObject.CreateInstance<ScriptableObjectProbe>();

                Check.That("ScriptableObject create returns a live instance", probe != null);
                Check.Equal("ScriptableObject instance keeps its type name", "ScriptableObjectProbe", probe!.name);
                Check.Equal(
                    "ScriptableObject receives Awake, OnEnable, and OnValidate in order",
                    "Awake, OnEnable, OnValidate",
                    probe!.ObservedOrder);
                Check.That("ScriptableObject instance is held by the native world", probe!.NativeInstanceId != 0UL);

                ScriptableObject.Destroy(probe);
                ScriptableObject.Provider = null;
                host.Shutdown();
            }
        }

        private static void TestScriptableObjectDestroyThroughObjectReference()
        {
            using (BridgeHost host = new BridgeHost())
            {
                ScriptableObjectProvider provider = new ScriptableObjectProvider(host.Handle);
                ScriptableObject.Provider = provider;

                ScriptableObjectProbe probe = ScriptableObject.CreateInstance<ScriptableObjectProbe>();
                ulong native = probe!.NativeInstanceId;

                UnityEngine.Object reference = probe;
                UnityEngine.Object.Destroy(reference);

                Check.Equal(
                    "A ScriptableObject destroyed through Object.Destroy receives OnDisable and then OnDestroy",
                    "Awake, OnEnable, OnValidate, OnDisable, OnDestroy",
                    probe!.ObservedOrder);
                Check.That(
                    "A ScriptableObject destroyed through Object.Destroy compares equal to null",
                    probe == null);
                Check.That(
                    "Object.Destroy releases the native ScriptableObject instance",
                    !provider.IsAlive(native));

                ScriptableObject.Provider = null;
                host.Shutdown();
            }
        }

        private static void TestScriptableObjectDestroyFakeNullAndDoubleDestroy()
        {
            using (BridgeHost host = new BridgeHost())
            {
                ScriptableObjectProvider provider = new ScriptableObjectProvider(host.Handle);
                ScriptableObject.Provider = provider;

                ScriptableObjectProbe probe = ScriptableObject.CreateInstance<ScriptableObjectProbe>();
                ulong native = probe!.NativeInstanceId;
                Check.That("ScriptableObject instance is held by the native world", native != 0UL);
                Check.That("The native world holds the ScriptableObject instance", provider.IsAlive(native));

                ScriptableObject.Destroy(probe);

                Check.Equal(
                    "Destroyed ScriptableObject receives OnDisable and then OnDestroy",
                    "Awake, OnEnable, OnValidate, OnDisable, OnDestroy",
                    probe!.ObservedOrder);
                Check.That("Destroyed ScriptableObject compares equal to null", probe == null);
                Check.That("Destroyed ScriptableObject does not compare unequal to null", !(probe != null));
                Check.That("Destroyed ScriptableObject does not convert to true", !(bool)probe);
                Check.That("Destroyed ScriptableObject keeps its managed reference", probe is not null);
                Check.That("The native world drops the destroyed ScriptableObject instance", !provider.IsAlive(native));

                ScriptableObject.Destroy(probe);
                Check.Equal(
                    "A second ScriptableObject destroy does not repeat the destroy callbacks",
                    "Awake, OnEnable, OnValidate, OnDisable, OnDestroy",
                    probe!.ObservedOrder);

                ScriptableObject.Provider = null;
                host.Shutdown();
            }
        }

        private static void TestScriptableObjectAssetLoadsItsFields()
        {
            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas_scriptable_object_" + Guid.NewGuid().ToString("N", CultureInfo.InvariantCulture));
            Directory.CreateDirectory(directory);
            try
            {
                string assetPath = Path.Combine(directory, "BossConfig.asset");
                File.WriteAllText(assetPath, AssetYaml);
                File.WriteAllText(assetPath + ".meta", "fileFormatVersion: 2\nguid: " + AssetGuid + "\n");

                FakeScriptableObjectProvider provider = new FakeScriptableObjectProvider();
                provider.RegisterScriptType(ScriptGuid, typeof(ScriptableObjectConfigProbe));
                ScriptableObject.Provider = provider;

                ScriptableObject? loaded = ScriptableObject.LoadAsset(assetPath);
                Check.That("A ScriptableObject asset loads as an instance of its script type", loaded is ScriptableObjectConfigProbe);

                ScriptableObjectConfigProbe config = (ScriptableObjectConfigProbe)loaded!;
                Check.Equal("The loaded asset keeps the name the asset authors", "BossConfig", config.name);
                Check.Equal("The loaded asset keeps the number the asset authors", 50, config.maxHealth);
                Check.Equal("The loaded asset keeps the decimal the asset authors", 2.5f, config.speed);
                Check.Equal("The loaded asset keeps the flag the asset authors", true, config.invincible);
                Check.Equal("The loaded asset keeps the text the asset authors", "Boss", config.title);
                Check.Equal("The loaded asset keeps the vector the asset authors", 1f, config.spawn.x);
                Check.Equal("The loaded asset keeps the vector the asset authors", 2f, config.spawn.y);
                Check.Equal("The loaded asset keeps the vector the asset authors", 1f, config.offset.x);
                Check.Equal("The loaded asset keeps the vector the asset authors", 2f, config.offset.y);
                Check.Equal("The loaded asset keeps the vector the asset authors", 3f, config.offset.z);
                Check.Equal("The loaded asset keeps the color the asset authors", 1f, config.tint.r);
                Check.Equal("The loaded asset keeps the color the asset authors", 0.5f, config.tint.g);
                Check.Equal("The loaded asset keeps the color the asset authors", 0.25f, config.tint.b);
                Check.Equal("The loaded asset keeps the color the asset authors", 1f, config.tint.a);
                Check.Equal("The loaded asset keeps the list the asset authors", 2, config.phases.Count);
                Check.Equal("The loaded asset keeps the list the asset authors", 1, config.phases[0]);
                Check.Equal("The loaded asset keeps the list the asset authors", 2, config.phases[1]);
                Check.Equal("The loaded asset keeps the enum the asset authors", 2, (int)config.mode);
                Check.Equal(
                    "The loaded asset runs OnValidate, Awake, and OnEnable over the values it holds",
                    "OnValidate, Awake, OnEnable",
                    config.ObservedOrder);

                ScriptableObject.Destroy(config);
                ScriptableObject.Provider = null;
            }
            finally
            {
                ScriptableObject.Provider = null;
                Directory.Delete(directory, true);
            }
        }

        private static void TestScriptableObjectAssetReportsTheFieldAtFault()
        {
            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas_scriptable_object_broken_" + Guid.NewGuid().ToString("N", CultureInfo.InvariantCulture));
            Directory.CreateDirectory(directory);
            try
            {
                string assetPath = Path.Combine(directory, "BrokenConfig.asset");
                File.WriteAllText(assetPath, MalformedAssetYaml);
                File.WriteAllText(assetPath + ".meta", "fileFormatVersion: 2\nguid: " + AssetGuid + "\n");

                FakeScriptableObjectProvider provider = new FakeScriptableObjectProvider();
                provider.RegisterScriptType(ScriptGuid, typeof(ScriptableObjectConfigProbe));

                bool loaded = provider.TryLoadAsset(assetPath, out ScriptableObject? asset, out string? error);
                Check.That("A ScriptableObject asset with a malformed field does not load", !loaded);
                Check.That("A ScriptableObject asset with a malformed field loads no instance", asset == null);
                Check.That("The failure names the asset", error != null && error.Contains(assetPath, StringComparison.Ordinal));
                Check.That("The failure names the guid of the asset", error != null && error.Contains(AssetGuid, StringComparison.Ordinal));
                Check.That("The failure names the field at fault", error != null && error.Contains("maxHealth", StringComparison.Ordinal));
            }
            finally
            {
                Directory.Delete(directory, true);
            }
        }

        private static void TestCreateAssetMenuAttribute()
        {
            object[] usages = typeof(CreateAssetMenuAttribute).GetCustomAttributes(typeof(AttributeUsageAttribute), false);
            Check.That("The create asset menu attribute is declared on a class", usages.Length == 1);
            Check.That(
                "The create asset menu attribute applies to a class",
                usages.Length == 1 && ((AttributeUsageAttribute)usages[0]).ValidOn == AttributeTargets.Class);

            CreateAssetMenuAttribute? attribute = (CreateAssetMenuAttribute?)Attribute.GetCustomAttribute(
                typeof(ScriptableObjectMenuProbe),
                typeof(CreateAssetMenuAttribute));
            Check.That("A ScriptableObject type carries the create asset menu attribute", attribute != null);
            Check.Equal(
                "The create asset menu attribute names the menu path",
                "Assets/Create/Boss Config",
                attribute!.menuName);
            Check.Equal(
                "The create asset menu attribute names the file name",
                "BossConfig",
                attribute.fileName);
            Check.Equal("The create asset menu attribute names the order", 10, attribute.order);
        }

        /// <summary>
        /// A provider that holds no native runtime, so the asset path runs
        /// without one.
        /// </summary>
        private sealed class FakeScriptableObjectProvider : IScriptableObjectProvider
        {
            private readonly ScriptableObjectProvider _assets = new ScriptableObjectProvider(0UL);
            private ulong _nextInstance = 1UL;

            public void RegisterScriptType(string scriptGuidHex, Type scriptType)
            {
                _assets.RegisterScriptType(scriptGuidHex, scriptType);
            }

            public ulong CreateInstance(string name)
            {
                return _nextInstance++;
            }

            public void DestroyInstance(ulong instance)
            {
            }

            public bool IsAlive(ulong instance)
            {
                return instance != 0UL && instance < _nextInstance;
            }

            public bool TryLoadAsset(string assetPath, out ScriptableObject? asset, out string? error)
            {
                return _assets.TryLoadAsset(assetPath, out asset, out error);
            }
        }
    }
}
