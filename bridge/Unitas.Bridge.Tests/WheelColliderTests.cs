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
        private const string FrontLeftWheelName = "WheelFL";
        private const int TickCount = 20;
        private const float TickDelta = 0.02f;

        public static void Run()
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "unitas_wheel_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "wheel_scene.ucsn");
            File.WriteAllBytes(scenePath, CookedSceneBytes(CookedSceneJson()));

            try
            {
                TestCookedSceneMaterializesWheels(scenePath);
                TestDrivenWheelReadsTheGroundedState(scenePath);
                TestWheelReadsItsWorldPose(scenePath);
                TestGroundedWheelReportsItsGroundHit(scenePath);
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

        /// <summary>
        /// A driven wheel reads the state the native wheel holds: it keeps its ground
        /// contact and it spins on the motor torque the managed side pushed.
        /// </summary>
        private static void TestDrivenWheelReadsTheGroundedState(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The driven wheel of the round-trip scene exists", false);
                    return;
                }

                wheel.motorTorque = 500f;
                wheel.steerAngle = 12f;
                Check.Equal("The motor torque round-trips", 500f, wheel.motorTorque);
                Check.Equal("The steer angle round-trips", 12f, wheel.steerAngle);
                Tick(host, TickCount);

                Check.That("The driven wheel reads a grounded state", wheel.isGrounded);
                Check.That("The driven wheel spins on its motor torque", wheel.rpm > 0f);

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The native wheel holds the state of the driven wheel",
                    provider.TryReadWheelState(wheel.VehicleEntity, wheel.WheelIndex, out WheelState native));
                Check.Equal("The driven wheel is grounded in the native wheel", native.isGrounded, wheel.isGrounded);
                Check.Equal("The driven wheel spins like the native wheel", native.rpm, wheel.rpm);

                host.Shutdown();
            }
        }

        /// <summary>The wheel reads the world pose the native wheel holds.</summary>
        private static void TestWheelReadsItsWorldPose(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The wheel of the pose scene exists", false);
                    return;
                }

                Tick(host, TickCount);

                Check.That("The wheel reads its world pose", wheel.GetWorldPose(out Vector3 position, out Quaternion rotation));

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The native wheel holds the pose of the wheel",
                    provider.TryReadWheelPose(wheel.VehicleEntity, wheel.WheelIndex, out Vector3 nativePosition, out Quaternion nativeRotation));
                Check.That("The wheel pose matches the native pose", Near(position, nativePosition));
                Check.That("The wheel rotation matches the native rotation", Near(rotation, nativeRotation));

                // The wheel hangs under the kart, so the pose keeps the offset of the
                // cooked wheel and the suspension travel of the grounded wheel.
                Check.That("The wheel pose keeps the cooked wheel offset", Near(position, -0.8, 0.35, 0.6));
                Check.That("The wheel pose keeps the kart rotation", Near(rotation, 0.0, 0.0, 0.0, 1.0));

                host.Shutdown();
            }
        }

        /// <summary>
        /// A grounded wheel reports the contact the native wheel holds: the point, the
        /// normal, the contact directions and the slips of the native buffer.
        /// </summary>
        private static void TestGroundedWheelReportsItsGroundHit(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The wheel of the ground hit scene exists", false);
                    return;
                }

                Tick(host, TickCount);

                Check.That("The grounded wheel reports its ground hit", wheel.GetGroundHit(out WheelHit hit));

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The native wheel holds the contact of the wheel",
                    provider.TryReadWheelHit(wheel.VehicleEntity, wheel.WheelIndex, out WheelHit native));
                Check.That("The ground hit point matches the native point", Near(hit.point, native.point));
                Check.That("The ground hit normal matches the native normal", Near(hit.normal, native.normal));
                Check.That("The ground hit forward direction matches the native direction", Near(hit.forwardDir, native.forwardDir));
                Check.That("The ground hit sideways direction matches the native direction", Near(hit.sidewaysDir, native.sidewaysDir));
                Check.Equal("The ground hit forward slip matches the native slip", native.forwardSlip, hit.forwardSlip);
                Check.Equal("The ground hit sideways slip matches the native slip", native.sidewaysSlip, hit.sidewaysSlip);

                // The kart stands on the ground of the scene, so the contact sits on
                // the top of the ground and points up, forward and to the side.
                Check.That("The ground hit sits on the ground", Near(hit.point, -0.8, 0.0, 0.6));
                Check.That("The ground hit normal points up", Near(hit.normal, 0.0, 1.0, 0.0));
                Check.That("The ground hit forward direction follows the kart", Near(hit.forwardDir, 0.0, 0.0, 1.0));
                Check.That("The ground hit sideways direction crosses the normal", Near(hit.sidewaysDir, 1.0, 0.0, 0.0));

                host.Shutdown();
            }
        }

        /// <summary>
        /// A wheel attached at runtime joins the native wheel vehicle: it is bound to
        /// a native wheel and the vehicle grows a wheel.
        /// </summary>
        private static void TestDynamicAttachGrowsTheVehicle(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject vehicle = new GameObject("LiveVehicle");
                vehicle.transform.position = new Vector3(0f, 0.9f, 4f);
                Rigidbody body = vehicle.AddComponent<Rigidbody>();
                body.mass = 100f;
                body.AddForce(Vector3.zero, ForceMode.Force);
                vehicle.AddComponent<BoxCollider>();

                GameObject wheelObject = new GameObject("LiveWheel");
                wheelObject.transform.SetParent(vehicle.transform, false);
                wheelObject.transform.localPosition = new Vector3(0f, -0.35f, 0f);

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                int before = provider.TryReadWheelCount(vehicle.NativeEntityId, out int countBefore) ? countBefore : 0;
                Check.Equal("A vehicle without wheels has no native wheel", 0, before);

                WheelCollider appended = wheelObject.AddComponent<WheelCollider>();

                Check.That("The attached wheel is bound to a native wheel", appended.WheelIndex >= 0);
                Check.Equal("The attached wheel belongs to the vehicle", vehicle.NativeEntityId, appended.VehicleEntity);

                int after = provider.TryReadWheelCount(vehicle.NativeEntityId, out int countAfter) ? countAfter : 0;
                Check.Equal("The attached wheel grows the wheel count", 1, after);

                WheelCollider onVehicle = vehicle.AddComponent<WheelCollider>();
                Check.Equal("The second attached wheel takes the next wheel index", 1, onVehicle.WheelIndex);
                int grown = provider.TryReadWheelCount(vehicle.NativeEntityId, out int countGrown) ? countGrown : 0;
                Check.Equal("The second attached wheel grows the wheel count again", 2, grown);

                appended.motorTorque = 500f;
                Check.Equal("The attached wheel keeps its motor torque", 500f, appended.motorTorque);

                Tick(host, TickCount);

                Check.That("The attached wheel reads a grounded state", appended.isGrounded);
                Check.That(
                    "The native wheel holds the state of the attached wheel",
                    provider.TryReadWheelState(appended.VehicleEntity, appended.WheelIndex, out WheelState native));
                Check.Equal("The attached wheel is grounded in the native wheel", native.isGrounded, appended.isGrounded);

                host.Shutdown();
            }
        }

        /// <summary>The front left wheel of the cooked kart.</summary>
        private static WheelCollider? FrontLeftWheel()
        {
            GameObject? owner = GameObject.Find(FrontLeftWheelName);
            return owner?.GetComponent<WheelCollider>();
        }

        private static void Tick(BridgeHost host, int count)
        {
            for (int step = 0; step < count; step++)
            {
                host.Tick(TickDelta);
            }
        }

        private static bool Near(Vector3 value, double x, double y, double z)
        {
            return Math.Abs(value.x - x) < 0.01
                && Math.Abs(value.y - y) < 0.01
                && Math.Abs(value.z - z) < 0.01;
        }

        private static bool Near(Vector3 value, Vector3 other)
        {
            return Near(value, other.x, other.y, other.z);
        }

        private static bool Near(Quaternion value, double x, double y, double z, double w)
        {
            return Math.Abs(value.x - x) < 0.01
                && Math.Abs(value.y - y) < 0.01
                && Math.Abs(value.z - z) < 0.01
                && Math.Abs(value.w - w) < 0.01;
        }

        private static bool Near(Quaternion value, Quaternion other)
        {
            return Near(value, other.x, other.y, other.z, other.w);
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
            json.Append(Node(0, GroundName, 0.0, 0.0, 0.0, null));
            json.Append(',');
            json.Append(Node(1, KartName, 0.0, 0.9, 0.0, null));
            json.Append(',');
            json.Append(Node(2, "WheelFL", -0.8, -0.35, 0.6, 1));
            json.Append(',');
            json.Append(Node(3, "WheelFR", 0.8, -0.35, 0.6, 1));
            json.Append(',');
            json.Append(Node(4, "WheelRL", -0.8, -0.35, -0.6, 1));
            json.Append(',');
            json.Append(Node(5, "WheelRR", 0.8, -0.35, -0.6, 1));
            json.Append("],\"scripts\":[],\"bodies\":[");
            json.Append(Body(0, null, BoxCollider(20.0, 1.0, 20.0, 0.0, -0.5, 0.0), null));
            json.Append(',');
            json.Append(Body(1, Rigidbody(100.0), BoxCollider(0.4, 0.4, 0.4, 0.0, 0.0, 0.0), null));
            json.Append(',');
            json.Append(Body(2, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(3, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(4, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(5, null, null, Wheel()));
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
                + ",\"use_gravity\":true,\"is_trigger\":false,\"is_kinematic\":true"
                + ",\"interpolation\":0,\"collision_detection\":0"
                + ",\"sleep_threshold\":0.005,\"sleep_angular_threshold\":0.025"
                + ",\"solver_iterations\":null,\"solver_velocity_iterations\":null"
                + ",\"max_angular_velocity\":7.0,\"max_depenetration_velocity\":10.0"
                + ",\"include_layers\":null,\"exclude_layers\":null,\"layer_override_priority\":0}";
        }

        private static string BoxCollider(double x, double y, double z, double cx, double cy, double cz)
        {
            return "[{\"kind\":{\"Box\":{\"size\":[" + Number(x) + "," + Number(y) + "," + Number(z)
                + "],\"center\":[" + Number(cx) + "," + Number(cy) + "," + Number(cz) + "]}}"
                + ",\"is_trigger\":false,\"material\":null"
                + ",\"material_diagnostic\":null,\"geometry_diagnostic\":null}]";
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
