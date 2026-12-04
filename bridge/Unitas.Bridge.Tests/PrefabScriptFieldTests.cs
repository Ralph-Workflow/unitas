using System;
using System.Collections.Generic;
using System.IO;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The script the prefab fixture carries. A prefab instance overrides
    /// <c>autopilot</c> and <c>speedMultiplier</c>; the probe records what it
    /// saw when its Awake ran, so the test can tell an authored value from the
    /// C# default.
    /// </summary>
    public class PrefabScriptFieldProbe : MonoBehaviour
    {
        [SerializeField]
        private bool autopilot;

        [SerializeField]
        private float speedMultiplier = 1f;

        public string ObjectName { get; private set; } = string.Empty;

        public bool AwakeAutopilot { get; private set; }

        public float AwakeSpeedMultiplier { get; private set; } = -1f;

        public override void Awake()
        {
            ObjectName = gameObject.name;
            AwakeAutopilot = autopilot;
            AwakeSpeedMultiplier = speedMultiplier;
        }

        internal static void WriteJson(PrefabScriptFieldProbe value, JsonSerializeWriter writer)
        {
            writer.WriteBool("autopilot", value.autopilot);
            writer.WriteFloat("speedMultiplier", value.speedMultiplier);
        }

        internal static void ReadJson(ref PrefabScriptFieldProbe target, JsonParseNode node)
        {
            target.autopilot = node.ReadBool("autopilot", target.autopilot);
            target.speedMultiplier = node.ReadFloat("speedMultiplier", target.speedMultiplier);
        }
    }

    /// <summary>
    /// The script the own-field fixtures carry. The prefab authors a float, a
    /// bool, an object reference and a nested block; the probe records what it
    /// saw when its Awake ran, so the test can tell an authored value from the
    /// C# default.
    /// </summary>
    public class OwnFieldScriptProbe : MonoBehaviour
    {
        [SerializeField]
        private bool autopilot;

        [SerializeField]
        private float speedMultiplier = 1f;

        [SerializeField]
        private int nestedValue = 42;

        public string ObjectName { get; private set; } = string.Empty;

        public bool AwakeAutopilot { get; private set; }

        public float AwakeSpeedMultiplier { get; private set; } = -1f;

        public int AwakeNestedValue { get; private set; }

        public override void Awake()
        {
            ObjectName = gameObject.name;
            AwakeAutopilot = autopilot;
            AwakeSpeedMultiplier = speedMultiplier;
            AwakeNestedValue = nestedValue;
        }

        internal static void WriteJson(OwnFieldScriptProbe value, JsonSerializeWriter writer)
        {
            writer.WriteBool("autopilot", value.autopilot);
            writer.WriteFloat("speedMultiplier", value.speedMultiplier);
        }

        internal static void ReadJson(ref OwnFieldScriptProbe target, JsonParseNode node)
        {
            target.autopilot = node.ReadBool("autopilot", target.autopilot);
            target.speedMultiplier = node.ReadFloat("speedMultiplier", target.speedMultiplier);
            target.nestedValue = node.ReadInt("nestedValue", target.nestedValue);
        }
    }

    /// <summary>
    /// Proves that a prefab instance's MonoBehaviour field overrides reach the
    /// script instance before its Awake, and that an instance without an
    /// override keeps the C# default.
    /// </summary>
    public static class PrefabScriptFieldTests
    {
        internal const string ProbeScriptGuid = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
        internal const string PrefabAssetGuid = "f1e2d3c4b5a6978877665544332211ff";
        internal const string SceneFixture = "bridge/Unitas.Bridge.Tests/Fixtures/scene_prefab_script_fields.unity";
        internal const string PrefabFixture = "bridge/Unitas.Bridge.Tests/Fixtures/prefab_script_probe.prefab";
        internal const string OwnFieldPrefabScriptGuid = "1b2c3d4e5f60718293a4b5c6d7e8f9a0";
        internal const string OwnFieldPlainScriptGuid = "0a1b2c3d4e5f60718293a4b5c6d7e8f9";
        internal const string OwnFieldPrefabAssetGuid = "e2d3c4b5a6978877665544332211ffee";
        internal const string OwnFieldSceneFixture = "bridge/Unitas.Bridge.Tests/Fixtures/scene_prefab_script_own_fields.unity";
        internal const string OwnFieldPrefabFixture = "bridge/Unitas.Bridge.Tests/Fixtures/prefab_script_own_fields.prefab";

        public static void Run()
        {
            RunInstanceOverrideCase();
            RunOwnFieldCase();
        }

        private static void RunInstanceOverrideCase()
        {
            string tempRoot = Path.Combine(Path.GetTempPath(), "unitas_prefab_script_fields_" + Guid.NewGuid().ToString("N"));
            string assetsDirectory = Path.Combine(tempRoot, "Assets");
            Directory.CreateDirectory(Path.Combine(tempRoot, "ProjectSettings"));
            Directory.CreateDirectory(assetsDirectory);
            string scenePath = Path.Combine(assetsDirectory, "scene_prefab_script_fields.unity");
            string prefabPath = Path.Combine(assetsDirectory, "prefab_script_probe.prefab");
            File.Copy(PrefabInstanceSceneTests.ResolveFixture(SceneFixture), scenePath);
            File.Copy(PrefabInstanceSceneTests.ResolveFixture(PrefabFixture), prefabPath);
            File.WriteAllText(prefabPath + ".meta", PrefabMetaFile());

            List<PrefabScriptFieldProbe> probes = new List<PrefabScriptFieldProbe>();
            ScriptGlueRegistry.Clear();
            JsonUtility.RegisterType<PrefabScriptFieldProbe>(
                () => new PrefabScriptFieldProbe(),
                PrefabScriptFieldProbe.WriteJson,
                PrefabScriptFieldProbe.ReadJson);
            ScriptGlueRegistry.Register<PrefabScriptFieldProbe>(ProbeScriptGuid, () =>
            {
                PrefabScriptFieldProbe probe = new PrefabScriptFieldProbe();
                probes.Add(probe);
                return probe;
            });

            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.02);

                    PrefabScriptFieldProbe? overridden = FindProbe(probes, "ProbeOverride");
                    PrefabScriptFieldProbe? plain = FindProbe(probes, "ProbeDefault");
                    Check.That("prefab instance with a field override exists", overridden != null);
                    Check.That("prefab instance without a field override exists", plain != null);
                    if (overridden != null)
                    {
                        Check.Equal("overridden instance reads the authored bool in Awake", true, overridden.AwakeAutopilot);
                        Check.Equal("overridden instance reads the authored float in Awake", 0.99f, overridden.AwakeSpeedMultiplier);
                    }

                    if (plain != null)
                    {
                        Check.Equal("instance without an override keeps the C# bool default", false, plain.AwakeAutopilot);
                        Check.Equal("instance without an override keeps the C# float default", 1f, plain.AwakeSpeedMultiplier);
                    }

                    host.Shutdown();
                }
            }
            finally
            {
                ScriptGlueRegistry.Clear();
                if (Directory.Exists(tempRoot))
                {
                    Directory.Delete(tempRoot, true);
                }
            }
        }

        /// <summary>
        /// Proves that the fields a MonoBehaviour authors itself reach the script
        /// on the editor path: the prefab's own values reach an instance that
        /// overrides nothing, an instance override still wins over the prefab's
        /// own value, and a plain scene script reads the values its own
        /// document carries.
        /// </summary>
        private static void RunOwnFieldCase()
        {
            string tempRoot = Path.Combine(Path.GetTempPath(), "unitas_prefab_script_own_fields_" + Guid.NewGuid().ToString("N"));
            string assetsDirectory = Path.Combine(tempRoot, "Assets");
            Directory.CreateDirectory(Path.Combine(tempRoot, "ProjectSettings"));
            Directory.CreateDirectory(assetsDirectory);
            string scenePath = Path.Combine(assetsDirectory, "scene_prefab_script_own_fields.unity");
            string prefabPath = Path.Combine(assetsDirectory, "prefab_script_own_fields.prefab");
            File.Copy(PrefabInstanceSceneTests.ResolveFixture(OwnFieldSceneFixture), scenePath);
            File.Copy(PrefabInstanceSceneTests.ResolveFixture(OwnFieldPrefabFixture), prefabPath);
            File.WriteAllText(prefabPath + ".meta", PrefabMetaFile(OwnFieldPrefabAssetGuid));

            List<OwnFieldScriptProbe> probes = new List<OwnFieldScriptProbe>();
            ScriptGlueRegistry.Clear();
            JsonUtility.RegisterType<OwnFieldScriptProbe>(
                () => new OwnFieldScriptProbe(),
                OwnFieldScriptProbe.WriteJson,
                OwnFieldScriptProbe.ReadJson);
            ScriptGlueRegistry.Register<OwnFieldScriptProbe>(OwnFieldPrefabScriptGuid, () =>
            {
                OwnFieldScriptProbe probe = new OwnFieldScriptProbe();
                probes.Add(probe);
                return probe;
            });
            ScriptGlueRegistry.Register<OwnFieldScriptProbe>(OwnFieldPlainScriptGuid, () =>
            {
                OwnFieldScriptProbe probe = new OwnFieldScriptProbe();
                probes.Add(probe);
                return probe;
            });

            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.02);

                    OwnFieldScriptProbe? own = FindOwnProbe(probes, "OwnDefault");
                    OwnFieldScriptProbe? overridden = FindOwnProbe(probes, "OwnOverride");
                    OwnFieldScriptProbe? plain = FindOwnProbe(probes, "PlainOwnProbe");
                    Check.That("prefab instance without an override exists", own != null);
                    Check.That("prefab instance with an override exists", overridden != null);
                    Check.That("plain scene script exists", plain != null);
                    if (own != null)
                    {
                        Check.Equal("prefab instance without an override reads the prefab's own float", 0.95f, own.AwakeSpeedMultiplier);
                        Check.Equal("prefab instance without an override reads the prefab's own bool", true, own.AwakeAutopilot);
                        Check.Equal("the nested block of the prefab does not reach the script", 42, own.AwakeNestedValue);
                    }

                    if (overridden != null)
                    {
                        Check.Equal("the instance override wins over the prefab's own float", 0.5f, overridden.AwakeSpeedMultiplier);
                        Check.Equal("the instance override wins over the prefab's own bool", false, overridden.AwakeAutopilot);
                        Check.Equal("the nested block of the prefab does not reach the overridden script", 42, overridden.AwakeNestedValue);
                    }

                    if (plain != null)
                    {
                        Check.Equal("the plain scene script reads its own authored float", 0.75f, plain.AwakeSpeedMultiplier);
                        Check.Equal("the plain scene script reads its own authored bool", true, plain.AwakeAutopilot);
                        Check.Equal("the nested block of the scene document does not reach the script", 42, plain.AwakeNestedValue);
                    }

                    host.Shutdown();
                }
            }
            finally
            {
                ScriptGlueRegistry.Clear();
                if (Directory.Exists(tempRoot))
                {
                    Directory.Delete(tempRoot, true);
                }
            }
        }

        private static OwnFieldScriptProbe? FindOwnProbe(List<OwnFieldScriptProbe> probes, string objectName)
        {
            for (int index = 0; index < probes.Count; index++)
            {
                if (string.Equals(probes[index].ObjectName, objectName, StringComparison.Ordinal))
                {
                    return probes[index];
                }
            }

            return null;
        }

        private static PrefabScriptFieldProbe? FindProbe(List<PrefabScriptFieldProbe> probes, string objectName)
        {
            for (int index = 0; index < probes.Count; index++)
            {
                if (string.Equals(probes[index].ObjectName, objectName, StringComparison.Ordinal))
                {
                    return probes[index];
                }
            }

            return null;
        }

        /// <summary>The meta file that gives the prefab fixture its asset guid.</summary>
        private static string PrefabMetaFile() => PrefabMetaFile(PrefabAssetGuid);

        private static string PrefabMetaFile(string assetGuid)
        {
            return "fileFormatVersion: 2\n"
                + "guid: " + assetGuid + "\n"
                + "NativeFormatImporter:\n"
                + "  externalObjects: {}\n"
                + "  mainObjectFileID: 100100000\n"
                + "  userData:\n"
                + "  assetBundleName:\n"
                + "  assetBundleVariant:\n";
        }
    }
}
