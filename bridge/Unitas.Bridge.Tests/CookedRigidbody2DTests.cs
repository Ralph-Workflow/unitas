using System;
using System.Globalization;
using System.IO;
using System.Text;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// Proves that a cooked scene materializes the managed Rigidbody2D of its 2D
    /// bodies with the authored parameters, the way the YAML path does, and that a
    /// payload cooked before the 2D bodies existed still loads.
    /// </summary>
    public static class CookedRigidbody2DTests
    {
        private const string PlayerName = "Player";
        private const string CrateName = "Crate";

        public static void Run()
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "unitas_cooked_rb2d_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "cooked_rigidbody2d.ucsn");
            File.WriteAllBytes(scenePath, CookedSceneBytes(CookedSceneJson(true)));
            string legacyScenePath = Path.Combine(tempDir, "cooked_without_rigidbodies.ucsn");
            File.WriteAllBytes(legacyScenePath, CookedSceneBytes(CookedSceneJson(false)));

            try
            {
                TestCookedSceneMaterializesRigidbody2D(scenePath);
                TestPayloadWithoutRigidbodies2DStillLoads(legacyScenePath);
            }
            finally
            {
                if (Directory.Exists(tempDir))
                {
                    Directory.Delete(tempDir, true);
                }
            }
        }

        private static void TestCookedSceneMaterializesRigidbody2D(string scenePath)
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

                Rigidbody2D? body = player.GetComponent<Rigidbody2D>();
                Check.That("The cooked player carries a managed Rigidbody2D", body != null);
                if (body == null)
                {
                    return;
                }

                Check.Equal("The cooked body keeps the authored mass", 3.5f, body.mass);
                Check.Equal("The cooked body keeps the authored gravity scale", 0.25f, body.gravityScale);
                Check.Equal("The cooked body keeps the authored body type", (int)RigidbodyType2D.Dynamic, (int)body.bodyType);
                Check.Equal("The cooked body keeps the authored simulation flag", true, body.simulated);
                Check.Equal("The cooked body keeps the authored interpolation", (int)RigidbodyInterpolation2D.Interpolate, (int)body.interpolation);
                Check.Equal("The cooked body keeps the authored collision detection", (int)CollisionDetectionMode2D.Continuous, (int)body.collisionDetectionMode);
                Check.Equal(
                    "The cooked body keeps the authored constraints",
                    (int)(RigidbodyConstraints2D.FreezePositionX | RigidbodyConstraints2D.FreezeRotation),
                    (int)body.constraints);

                GameObject? crate = GameObject.Find(CrateName);
                Check.That("The cooked scene materializes the crate", crate != null);
                if (crate == null)
                {
                    return;
                }

                Rigidbody2D? crateBody = crate.GetComponent<Rigidbody2D>();
                Check.That("The cooked crate carries a managed Rigidbody2D", crateBody != null);
                if (crateBody == null)
                {
                    return;
                }

                Check.Equal("The cooked crate keeps the authored mass", 1.5f, crateBody.mass);
                Check.Equal("The cooked crate keeps the authored gravity scale", 0f, crateBody.gravityScale);
                Check.Equal("The cooked crate keeps the authored body type", (int)RigidbodyType2D.Kinematic, (int)crateBody.bodyType);
                Check.Equal("The cooked crate keeps the authored simulation flag", false, crateBody.simulated);
                Check.Equal("The cooked crate keeps the authored interpolation", (int)RigidbodyInterpolation2D.Extrapolate, (int)crateBody.interpolation);
                Check.Equal("The cooked crate keeps the authored collision detection", (int)CollisionDetectionMode2D.Discrete, (int)crateBody.collisionDetectionMode);
                Check.Equal("The cooked crate keeps the authored constraints", (int)RigidbodyConstraints2D.FreezeRotation, (int)crateBody.constraints);

                host.Shutdown();
            }
        }

        /// <summary>
        /// A payload cooked before the 2D bodies existed carries no section, and it
        /// still loads.
        /// </summary>
        private static void TestPayloadWithoutRigidbodies2DStillLoads(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject? player = GameObject.Find(PlayerName);
                Check.That("The payload without 2D bodies still materializes the player", player != null);
                if (player == null)
                {
                    return;
                }

                Check.That(
                    "The payload without 2D bodies has no managed Rigidbody2D",
                    player.GetComponent<Rigidbody2D>() == null);

                host.Shutdown();
            }
        }

        /// <summary>
        /// The cooked scene of a platformer: a falling player and a kinematic crate,
        /// each with its own authored 2D body.
        /// </summary>
        private static string CookedSceneJson(bool withRigidbodies2D)
        {
            StringBuilder json = new StringBuilder();
            json.Append("{\"scene_name\":\"CookedRigidbody2D\",\"digest\":0,\"nodes\":[");
            json.Append(Node(0, PlayerName, 0.0, 1.0, 0.0));
            json.Append(',');
            json.Append(Node(1, CrateName, 2.0, 1.0, 0.0));
            json.Append("],\"scripts\":[],\"bodies\":[],");
            if (withRigidbodies2D)
            {
                json.Append("\"rigidbodies_2d\":[");
                json.Append(Rigidbody2DRecord(0, 0, true, 3.5, 0.25, 1, 1, 5));
                json.Append(',');
                json.Append(Rigidbody2DRecord(1, 1, false, 1.5, 0.0, 2, 0, 4));
                json.Append("],");
            }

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

        private static string Node(long id, string name, double x, double y, double z)
        {
            return "{\"id\":" + id.ToString(CultureInfo.InvariantCulture)
                + ",\"name\":\"" + name + "\""
                + ",\"translation\":[" + Number(x) + "," + Number(y) + "," + Number(z) + "]"
                + ",\"rotation\":[0.0,0.0,0.0,1.0]"
                + ",\"scale\":[1.0,1.0,1.0]"
                + ",\"parent\":null}";
        }

        private static string Rigidbody2DRecord(
            long entity,
            int bodyType,
            bool simulated,
            double mass,
            double gravityScale,
            int interpolation,
            int collisionDetection,
            int constraints)
        {
            return "{\"entity\":" + entity.ToString(CultureInfo.InvariantCulture)
                + ",\"body_type\":" + bodyType.ToString(CultureInfo.InvariantCulture)
                + ",\"simulated\":" + (simulated ? "true" : "false")
                + ",\"mass\":" + Number(mass)
                + ",\"gravity_scale\":" + Number(gravityScale)
                + ",\"linear_drag\":0.0,\"angular_drag\":0.05"
                + ",\"interpolation\":" + interpolation.ToString(CultureInfo.InvariantCulture)
                + ",\"collision_detection\":" + collisionDetection.ToString(CultureInfo.InvariantCulture)
                + ",\"sleep_mode\":1"
                + ",\"constraints\":" + constraints.ToString(CultureInfo.InvariantCulture) + "}";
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
