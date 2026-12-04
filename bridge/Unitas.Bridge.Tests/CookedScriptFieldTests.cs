using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using Unitas.Bridge;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// A script that records the field values it saw when the scene created it.
    /// </summary>
    public class CookedScriptFieldProbe : MonoBehaviour
    {
        [SerializeField]
        internal float speedMultiplier = 1f;

        [SerializeField]
        internal bool autopilot;

        public string ObjectName { get; private set; } = string.Empty;

        public float ObservedSpeedMultiplier { get; private set; } = -1f;

        public bool ObservedAutopilot { get; private set; }

        public override void Awake()
        {
            ObjectName = gameObject.name;
            ObservedSpeedMultiplier = speedMultiplier;
            ObservedAutopilot = autopilot;
        }
    }

    /// <summary>
    /// Proves that a cooked payload hands the script the field values it
    /// carries, the way the editor path hands a prefab instance its overrides.
    /// </summary>
    public static class CookedScriptFieldTests
    {
        private const string ProbeGuid = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
        private const string PlainProbeGuid = "0f1e2d3c4b5a69788796a5b4c3d2e1f0";
        private const string KartName = "Kart";
        private const string RivalName = "Rival";

        public static void Run()
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "unitas_cooked_script_fields_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "cooked_script_fields.ucsn");
            File.WriteAllBytes(scenePath, CookedSceneBytes(CookedSceneJson()));

            List<CookedScriptFieldProbe> probes = new List<CookedScriptFieldProbe>();
            try
            {
                ScriptGlueRegistry.Clear();
                ScriptGlueRegistry.Register<CookedScriptFieldProbe>(ProbeGuid, () => NewProbe(probes));
                ScriptGlueRegistry.Register<CookedScriptFieldProbe>(PlainProbeGuid, () => NewProbe(probes));
                RegisterProbeJsonType();

                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.02);
                    host.Shutdown();
                }

                CookedScriptFieldProbe? kart = FindProbe(probes, KartName);
                Check.That("The cooked payload creates the script of the kart", kart != null);
                if (kart != null)
                {
                    Check.Equal("The cooked script keeps the authored speed multiplier", 0.99f, kart.ObservedSpeedMultiplier);
                    Check.Equal("The cooked script keeps the authored autopilot flag", true, kart.ObservedAutopilot);
                }

                CookedScriptFieldProbe? rival = FindProbe(probes, RivalName);
                Check.That("The cooked payload creates the script of the rival", rival != null);
                if (rival != null)
                {
                    Check.Equal("The script without cooked fields keeps the default speed multiplier", 1f, rival.ObservedSpeedMultiplier);
                    Check.Equal("The script without cooked fields keeps the default autopilot flag", false, rival.ObservedAutopilot);
                }
            }
            finally
            {
                ScriptGlueRegistry.Clear();
                if (Directory.Exists(tempDir))
                {
                    Directory.Delete(tempDir, true);
                }
            }
        }

        private static CookedScriptFieldProbe NewProbe(List<CookedScriptFieldProbe> probes)
        {
            CookedScriptFieldProbe probe = new CookedScriptFieldProbe();
            probes.Add(probe);
            return probe;
        }

        private static CookedScriptFieldProbe? FindProbe(List<CookedScriptFieldProbe> probes, string objectName)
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

        /// <summary>
        /// Registers the probe the way the generated glue registers a script, so
        /// the bridge can write the cooked fields into it.
        /// </summary>
        private static void RegisterProbeJsonType()
        {
            JsonUtility.RegisterType<CookedScriptFieldProbe>(
                () => new CookedScriptFieldProbe(),
                (value, writer) =>
                {
                    writer.WriteFloat("speedMultiplier", value.speedMultiplier);
                    writer.WriteBool("autopilot", value.autopilot);
                },
                (ref CookedScriptFieldProbe target, JsonParseNode node) =>
                {
                    target.speedMultiplier = node.ReadFloat("speedMultiplier", target.speedMultiplier);
                    target.autopilot = node.ReadBool("autopilot", target.autopilot);
                });
        }

        /// <summary>
        /// The cooked scene of a kart that carries one field value and one
        /// script that carries none.
        /// </summary>
        private static string CookedSceneJson()
        {
            StringBuilder json = new StringBuilder();
            json.Append("{\"scene_name\":\"CookedScriptFields\",\"digest\":0,\"nodes\":[");
            json.Append(Node(0, KartName));
            json.Append(',');
            json.Append(Node(1, RivalName));
            json.Append("],\"scripts\":[");
            json.Append(ScriptRecord(0, ProbeGuid, "\"autopilot\":\"1\",\"speedMultiplier\":\"0.99\""));
            json.Append(',');
            json.Append(ScriptRecord(1, PlainProbeGuid, string.Empty));
            json.Append("],\"bodies\":[],");
            json.Append("\"colliders_2d\":[],\"effectors_2d\":[],\"audio\":[],\"cameras\":[],\"mesh_renderers\":[],\"lights\":[],");
            json.Append("\"environment\":null,\"sprites\":[],\"particles\":[],\"trails\":[],\"animators\":[],\"nav_agents\":[],");
            json.Append("\"nav_obstacles\":[],\"nav_links\":[],\"nav_surfaces\":[],\"terrains\":[],\"canvases\":[],");
            json.Append("\"rect_transforms\":[],\"ui_elements\":[],\"layout_groups\":[],\"content_size_fitters\":[],\"tilemaps\":[],");
            json.Append("\"project_settings\":{\"fixed_timestep\":0.02,\"gravity\":[0.0,-9.81,0.0],\"axes\":[],");
            json.Append("\"identity\":{\"company_name\":null,\"product_name\":null,\"bundle_version\":null,\"active_color_space\":0},");
            json.Append("\"physics\":null,\"physics_2d\":null,");
            json.Append("\"quality\":{\"current_quality\":0,\"levels\":[],\"per_platform_default_quality\":[]},");
            json.Append("\"graphics\":null,\"pipeline_assets\":[]}}");
            return json.ToString();
        }

        private static string Node(long id, string name)
        {
            return "{\"id\":" + id.ToString(CultureInfo.InvariantCulture)
                + ",\"name\":\"" + name + "\""
                + ",\"translation\":[0.0,0.0,0.0]"
                + ",\"rotation\":[0.0,0.0,0.0,1.0]"
                + ",\"scale\":[1.0,1.0,1.0]"
                + ",\"parent\":null}";
        }

        private static string ScriptRecord(long entity, string guid, string fields)
        {
            return "{\"entity\":" + entity.ToString(CultureInfo.InvariantCulture)
                + ",\"guid\":\"" + guid + "\""
                + ",\"fields\":{" + fields + "}}";
        }

        /// <summary>Encodes the cooked scene header and the payload the native decodes.</summary>
        private static byte[] CookedSceneBytes(string json)
        {
            byte[] payload = Encoding.UTF8.GetBytes(json);
            byte[] bytes = new byte[48 + payload.Length];
            bytes[0] = (byte)'U';
            bytes[1] = (byte)'C';
            bytes[2] = (byte)'S';
            bytes[3] = (byte)'N';
            bytes[4] = 5;
            bytes[5] = 0;
            bytes[6] = 0;
            bytes[7] = 0;
            BitConverter.GetBytes((ulong)payload.Length).CopyTo(bytes, 8);
            BitConverter.GetBytes(Checksum(payload)).CopyTo(bytes, 16);
            payload.CopyTo(bytes, 48);
            return bytes;
        }

        /// <summary>The FNV-1a checksum the cooked scene header carries.</summary>
        private static ulong Checksum(byte[] bytes)
        {
            ulong hash = 0xcbf29ce484222325UL;
            for (int index = 0; index < bytes.Length; index++)
            {
                hash ^= bytes[index];
                hash *= 0x100000001b3UL;
            }

            return hash;
        }
    }
}
