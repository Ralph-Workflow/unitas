using System;
using System.Globalization;
using System.IO;
using System.Text;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// Proves that a cooked scene materializes the managed 2D colliders of its
    /// payload, the way the YAML path does, and that a payload without 2D colliders
    /// still loads.
    /// </summary>
    public static class CookedCollider2DTests
    {
        private const string PlayerName = "Player";
        private const string EmberName = "Ember";

        public static void Run()
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "unitas_cooked_col2d_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "cooked_collider2d.ucsn");
            File.WriteAllBytes(scenePath, CookedSceneBytes(CookedSceneJson(true)));
            string legacyScenePath = Path.Combine(tempDir, "cooked_without_colliders.ucsn");
            File.WriteAllBytes(legacyScenePath, CookedSceneBytes(CookedSceneJson(false)));

            try
            {
                TestCookedSceneMaterializesCollider2D(scenePath);
                TestPayloadWithoutColliders2DStillLoads(legacyScenePath);
            }
            finally
            {
                if (Directory.Exists(tempDir))
                {
                    Directory.Delete(tempDir, true);
                }
            }
        }

        private static void TestCookedSceneMaterializesCollider2D(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject? player = GameObject.Find(PlayerName);
                Check.That("The cooked scene materializes the player", player != null);
                if (player == null)
                {
                    return;
                }

                BoxCollider2D? box = player.GetComponent<BoxCollider2D>();
                Check.That("The cooked player carries a managed BoxCollider2D", box != null);
                if (box == null)
                {
                    return;
                }

                Check.Equal("The cooked box keeps the authored width", 1.5f, box.size.x);
                Check.Equal("The cooked box keeps the authored height", 2.5f, box.size.y);
                Check.Equal("The cooked box keeps the authored offset x", 0.25f, box.offset.x);
                Check.Equal("The cooked box keeps the authored offset y", -0.5f, box.offset.y);
                Check.Equal("The cooked box keeps the authored trigger flag", true, box.isTrigger);

                GameObject? ember = GameObject.Find(EmberName);
                Check.That("The cooked scene materializes the ember", ember != null);
                if (ember == null)
                {
                    return;
                }

                CircleCollider2D? circle = ember.GetComponent<CircleCollider2D>();
                Check.That("The cooked ember carries a managed CircleCollider2D", circle != null);
                if (circle == null)
                {
                    return;
                }

                Check.Equal("The cooked circle keeps the authored radius", 0.75f, circle.radius);
                Check.Equal("The cooked circle keeps the authored trigger flag", true, circle.isTrigger);

                host.Shutdown();
            }
        }

        /// <summary>
        /// A payload cooked before the 2D colliders existed carries no section, and
        /// it still loads.
        /// </summary>
        private static void TestPayloadWithoutColliders2DStillLoads(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject? player = GameObject.Find(PlayerName);
                Check.That("The payload without 2D colliders still materializes the player", player != null);
                if (player == null)
                {
                    return;
                }

                Check.That(
                    "The payload without 2D colliders has no managed BoxCollider2D",
                    player.GetComponent<BoxCollider2D>() == null);

                host.Shutdown();
            }
        }

        /// <summary>
        /// The cooked scene of a platformer: a player with a box collider and an
        /// ember with a circle collider, both of them triggers.
        /// </summary>
        private static string CookedSceneJson(bool withColliders2D)
        {
            StringBuilder json = new StringBuilder();
            json.Append("{\"scene_name\":\"CookedCollider2D\",\"digest\":0,\"nodes\":[");
            json.Append(Node(0, PlayerName, 0.0, 1.0, 0.0));
            json.Append(',');
            json.Append(Node(1, EmberName, 2.0, 1.0, 0.0));
            json.Append("],\"scripts\":[],\"bodies\":[],\"rigidbodies_2d\":[],");
            if (withColliders2D)
            {
                json.Append("\"colliders_2d\":[");
                json.Append(Collider2DRecord(0, 7, true, true, false, false, 0.25, -0.5, "\"Box\":{\"size\":[1.5,2.5]}"));
                json.Append(',');
                json.Append(Collider2DRecord(1, 10, true, true, false, false, 0.0, 0.0, "\"Circle\":{\"radius\":0.75}"));
                json.Append("],");
            }

            json.Append("\"effectors_2d\":[],\"audio\":[],\"cameras\":[],\"mesh_renderers\":[],\"lights\":[],");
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

        private static string Node(long id, string name, double x, double y, double z)
        {
            return "{\"id\":" + id.ToString(CultureInfo.InvariantCulture)
                + ",\"name\":\"" + name + "\""
                + ",\"translation\":[" + Number(x) + "," + Number(y) + "," + Number(z) + "]"
                + ",\"rotation\":[0.0,0.0,0.0,1.0]"
                + ",\"scale\":[1.0,1.0,1.0]"
                + ",\"parent\":null}";
        }

        private static string Collider2DRecord(
            long entity,
            int layer,
            bool enabled,
            bool isTrigger,
            bool usedByEffector,
            bool usedByComposite,
            double offsetX,
            double offsetY,
            string shape)
        {
            return "{\"entity\":" + entity.ToString(CultureInfo.InvariantCulture)
                + ",\"layer\":" + layer.ToString(CultureInfo.InvariantCulture)
                + ",\"enabled\":" + (enabled ? "true" : "false")
                + ",\"is_trigger\":" + (isTrigger ? "true" : "false")
                + ",\"used_by_effector\":" + (usedByEffector ? "true" : "false")
                + ",\"used_by_composite\":" + (usedByComposite ? "true" : "false")
                + ",\"offset\":[" + Number(offsetX) + "," + Number(offsetY) + "]"
                + ",\"shape\":{" + shape + "}}";
        }

        private static string Number(double value)
        {
            return value.ToString("0.0####", CultureInfo.InvariantCulture);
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
