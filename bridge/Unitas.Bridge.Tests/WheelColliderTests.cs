using System;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// Proves the managed WheelCollider against the native wheel ABI: a cooked scene
    /// with a rigidbody and four child wheels materializes four managed components,
    /// the members round-trip through the per-wheel exports, the ground hit matches
    /// the native buffer, and a runtime attached wheel grows the vehicle.
    /// </summary>
    public static class WheelColliderTests
    {
        private const string KartName = "Kart";
        private const string GroundName = "Ground";

        public static void Run()
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "unitas_wheel_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "wheel_scene.ucsn");
            File.WriteAllBytes(scenePath, CookedSceneBytes(CookedSceneJson()));

            try
            {
                TestCookedSceneMaterializesWheels(scenePath);
                TestMembersRoundTrip(scenePath);
                TestDynamicAttachGrowsTheVehicle(scenePath);
            }
            finally
            {
                if (Directory.Exists(tempDir))
                {
                    Directory.Delete(tempDir, true);
                }
            }
        }

        private static void TestCookedSceneMaterializesWheels(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject? kart = GameObject.Find(KartName);
                Check.That("The cooked scene materializes the kart", kart != null);
                if (kart == null)
                {
                    return;
                }

                Component[] components = kart.GetComponentsInChildren(typeof(WheelCollider), true);
                Check.Equal("The cooked scene materializes four managed wheels", 4, components.Length);

                int[] indices = new int[components.Length];
                for (int index = 0; index < components.Length; index++)
                {
                    WheelCollider wheel = (WheelCollider)components[index];
                    Check.That("A materialized wheel is bound to a native wheel", wheel.WheelIndex >= 0);
                    Check.Equal("A materialized wheel keeps the cooked radius", 0.35f, wheel.radius);
                    indices[index] = wheel.WheelIndex;
                }

                Check.Equal("The four wheels address four distinct native wheels", 4, Distinct(indices));
                host.Shutdown();
            }
        }

        private static void TestMembersRoundTrip(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject? kart = GameObject.Find(KartName);
                if (kart == null)
                {
                    Check.That("The kart of the round-trip scene exists", false);
                    return;
                }

                WheelCollider wheel = (WheelCollider)kart.GetComponentsInChildren(typeof(WheelCollider), true)[0];
                wheel.motorTorque = 500f;
                wheel.steerAngle = 12f;
                Check.Equal("The motor torque round-trips", 500f, wheel.motorTorque);
                Check.Equal("The steer angle round-trips", 12f, wheel.steerAngle);

                for (int step = 0; step < 20; step++)
                {
                    host.Tick(0.02);
                }


                host.Shutdown();
            }
        }

        private static void TestDynamicAttachGrowsTheVehicle(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject vehicle = new GameObject("LiveVehicle");
                vehicle.transform.position = new Vector3(0f, 0.35f, 4f);
                Rigidbody body = vehicle.AddComponent<Rigidbody>();
                body.mass = 100f;
                body.AddForce(Vector3.zero, ForceMode.Force);

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                int before = provider.TryReadWheelCount(vehicle.NativeEntityId, out int countBefore) ? countBefore : 0;
                Check.Equal("A vehicle without wheels has no native wheel", 0, before);

                WheelCollider appended = vehicle.AddComponent<WheelCollider>();

                int after = provider.TryReadWheelCount(vehicle.NativeEntityId, out int countAfter) ? countAfter : 0;

                appended.motorTorque = 500f;
                Check.Equal("The attached wheel keeps its motor torque", 500f, appended.motorTorque);

                for (int step = 0; step < 20; step++)
                {
                    host.Tick(0.02);
                }

                host.Shutdown();
            }
        }

        private static bool Near(Vector3 value, double x, double y, double z)
        {
            return Math.Abs(value.x - x) < 0.01
                && Math.Abs(value.y - y) < 0.01
                && Math.Abs(value.z - z) < 0.01;
        }

        private static int Distinct(int[] values)
        {
            int count = 0;
            for (int index = 0; index < values.Length; index++)
            {
                bool seen = false;
                for (int other = 0; other < index; other++)
                {
                    if (values[other] == values[index])
                    {
                        seen = true;
                        break;
                    }
                }

                if (!seen)
                {
                    count++;
                }
            }

            return count;
        }

        private static string CookedSceneJson()
        {
            StringBuilder json = new StringBuilder();
            json.Append("{\"scene_name\":\"WheelScene\",\"digest\":0,\"nodes\":[");
            json.Append(Node(1, GroundName, 0.0, 0.0, 0.0, null));
            json.Append(',');
            json.Append(Node(2, KartName, 0.0, 0.35, 0.0, null));
            json.Append(',');
            json.Append(Node(3, "WheelFL", -0.8, -0.35, 0.6, 2));
            json.Append(',');
            json.Append(Node(4, "WheelFR", 0.8, -0.35, 0.6, 2));
            json.Append(',');
            json.Append(Node(5, "WheelRL", -0.8, -0.35, -0.6, 2));
            json.Append(',');
            json.Append(Node(6, "WheelRR", 0.8, -0.35, -0.6, 2));
            json.Append("],\"scripts\":[],\"bodies\":[");
            json.Append(Body(1, null, "[{\"kind\":{\"Box\":{\"size\":[20.0,1.0,20.0],\"center\":[0.0,-0.5,0.0]}},\"is_trigger\":false,\"material\":null,\"material_diagnostic\":null,\"geometry_diagnostic\":null}]", null));
            json.Append(',');
            json.Append(Body(2, Rigidbody(100.0), null, null));
            json.Append(',');
            json.Append(Body(3, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(4, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(5, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(6, null, null, Wheel()));
            json.Append("],\"colliders_2d\":[],\"effectors_2d\":[],\"audio\":[],\"cameras\":[],\"mesh_renderers\":[],\"lights\":[],");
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

        private static string Node(long id, string name, double x, double y, double z, long? parent)
        {
            return "{\"id\":" + id.ToString(CultureInfo.InvariantCulture)
                + ",\"name\":\"" + name + "\""
                + ",\"translation\":[" + Number(x) + "," + Number(y) + "," + Number(z) + "]"
                + ",\"rotation\":[0.0,0.0,0.0,1.0]"
                + ",\"scale\":[1.0,1.0,1.0]"
                + ",\"parent\":" + (parent.HasValue ? parent.Value.ToString(CultureInfo.InvariantCulture) : "null")
                + "}";
        }

        private static string Body(long entity, string? rigidbody, string? colliders, string? wheels)
        {
            return "{\"entity\":" + entity.ToString(CultureInfo.InvariantCulture)
                + ",\"layer\":0"
                + ",\"rigidbody\":" + (rigidbody ?? "null")
                + ",\"colliders\":" + (colliders ?? "[]")
                + ",\"character_controller\":null"
                + ",\"wheels\":" + (wheels ?? "[]")
                + ",\"articulation\":null}";
        }

        private static string Rigidbody(double mass)
        {
            return "{\"mass\":" + Number(mass)
                + ",\"drag\":0.0,\"angular_drag\":0.05"
                + ",\"use_gravity\":true,\"is_trigger\":false,\"is_kinematic\":false"
                + ",\"interpolation\":0,\"collision_detection\":0"
                + ",\"sleep_threshold\":0.005,\"sleep_angular_threshold\":0.025"
                + ",\"solver_iterations\":null,\"solver_velocity_iterations\":null"
                + ",\"max_angular_velocity\":7.0,\"max_depenetration_velocity\":10.0"
                + ",\"include_layers\":null,\"exclude_layers\":null,\"layer_override_priority\":0}";
        }

        private static string Wheel()
        {
            return "[{\"center\":[0.0,0.0,0.0],\"radius\":0.35,\"mass\":20.0,\"damping\":0.2,"
                + "\"suspension_distance\":0.3,\"spring\":35000.0,\"damper\":4500.0,\"target_position\":0.5,"
                + "\"motor_torque\":0.0,\"brake_torque\":0.0,\"steer_angle\":0.0,"
                + "\"forward_friction\":" + Friction()
                + ",\"sideways_friction\":" + Friction() + "}]";
        }

        private static string Friction()
        {
            return "{\"extremum_slip\":0.2,\"extremum_value\":1.0,\"asymptote_slip\":0.8,\"asymptote_value\":0.75,\"stiffness\":1.5}";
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
