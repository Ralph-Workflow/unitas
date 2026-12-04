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
    /// the native buffer, a runtime attached wheel grows the vehicle, and the motor
    /// torque, the brake torque and the steer angle of a cooked wheel reach the
    /// native wheel and come back from it.
    /// </summary>
    public static class WheelColliderTests
    {
        private const string KartName = "Kart";
        private const string GroundName = "Ground";
        private const string FrontLeftWheelName = "WheelFL";
        private const string TwinKartName = "TwinKart";
        private const int TickCount = 20;
        private const float TickDelta = 0.02f;

        /// <summary>The four wheels of the twin kart, in the body order of the scene.</summary>
        private static readonly string[] TwinWheelNames =
        {
            "TwinWheelA",
            "TwinWheelB",
            "TwinWheelC",
            "TwinWheelD",
        };

        public static void Run()
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "unitas_wheel_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "wheel_scene.ucsn");
            File.WriteAllBytes(scenePath, CookedSceneBytes(CookedSceneJson()));
            string twinScenePath = Path.Combine(tempDir, "twin_scene.ucsn");
            File.WriteAllBytes(twinScenePath, CookedSceneBytes(TwinSceneJson()));
            string stagedScenePath = Path.Combine(tempDir, "Cooked", "scene-0000000000000001.ucsn");
            Directory.CreateDirectory(Path.GetDirectoryName(stagedScenePath)!);
            File.WriteAllBytes(stagedScenePath, CookedSceneBytes(CookedSceneJson()));
            string masslessScenePath = Path.Combine(tempDir, "massless_scene.ucsn");
            File.WriteAllBytes(masslessScenePath, CookedSceneBytes(CookedSceneJson(0.0)));

            try
            {
                TestCookedSceneMaterializesWheels(scenePath);
                TestCoincidentWheelsBindToDistinctNativeWheels(twinScenePath);
                TestCoincidentWheelsDriveOnlyTheirOwnNativeWheel(twinScenePath);
                TestDrivenWheelReadsTheGroundedState(scenePath);
                TestWheelReadsItsWorldPose(scenePath);
                TestGroundedWheelReportsItsGroundHit(scenePath);
                TestDynamicAttachGrowsTheVehicle(scenePath);
                TestNestedRigidbodyOwnsItsWheel(scenePath);
                TestWheelSettingsReachTheNativeWheel(scenePath);
                TestCookedWheelFrictionReachesTheNativeWheel(scenePath);
                TestWheelCrossingsDoNotAllocate(scenePath);
                TestStagedSceneDrivesItsWheels(stagedScenePath);
                TestZeroReleaseClearsTheNativeWheel(scenePath);
                TestCookedWheelControlReachesTheNativeWheel(scenePath);
                TestCookedWheelControlZeroClearsTheNativeWheel(scenePath);
                TestRejectedControlIsNotReportedAsAccepted(scenePath);
                TestRejectedControlKeepsThePushedValueWithoutANativeVehicle(masslessScenePath);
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
        /// The wheels of a vehicle that stand at the same place keep their own native
        /// wheel: the binding is ordinal, so the Nth wheel of the vehicle is the Nth
        /// native wheel of that vehicle.
        /// </summary>
        private static void TestCoincidentWheelsBindToDistinctNativeWheels(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject? kart = GameObject.Find(TwinKartName);
                Check.That("The cooked scene materializes the twin kart", kart != null);
                if (kart == null)
                {
                    return;
                }

                Component[] components = kart.GetComponentsInChildren(typeof(WheelCollider), true);
                Check.Equal("The twin kart materializes four managed wheels", 4, components.Length);

                for (int index = 0; index < TwinWheelNames.Length; index++)
                {
                    WheelCollider? wheel = TwinWheel(TwinWheelNames[index]);
                    Check.That("The twin kart materializes the wheel " + TwinWheelNames[index], wheel != null);
                    if (wheel == null)
                    {
                        continue;
                    }

                    Check.Equal(
                        "The wheel " + TwinWheelNames[index] + " binds the native wheel of its body order",
                        index,
                        wheel.WheelIndex);
                }

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The twin kart owns four native wheels",
                    provider.TryReadWheelCount(kart.NativeEntityId, out int count) && count == 4);

                host.Shutdown();
            }
        }

        /// <summary>
        /// The wheels of a vehicle that stand at the same place drive independently:
        /// the motor torque of one wheel reaches its own native wheel only.
        /// </summary>
        private static void TestCoincidentWheelsDriveOnlyTheirOwnNativeWheel(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? driven = TwinWheel(TwinWheelNames[1]);
                Check.That("The driven wheel of the twin kart exists", driven != null);
                if (driven == null)
                {
                    return;
                }

                driven.motorTorque = 500f;
                Tick(host, TickCount);

                Check.That("The driven twin wheel spins on its motor torque", driven.rpm > 0f);

                for (int index = 0; index < TwinWheelNames.Length; index++)
                {
                    if (index == 1)
                    {
                        continue;
                    }

                    WheelCollider? idle = TwinWheel(TwinWheelNames[index]);
                    Check.That("The undriven twin wheel " + TwinWheelNames[index] + " exists", idle != null);
                    if (idle == null)
                    {
                        continue;
                    }

                    Check.Equal("The undriven twin wheel " + TwinWheelNames[index] + " stays still", 0f, idle.rpm);
                }

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The native wheel of the driven twin wheel spins",
                    provider.TryReadWheelState(driven.VehicleEntity, driven.WheelIndex, out WheelState drivenState)
                        && drivenState.rpm > 0f);

                for (int index = 0; index < TwinWheelNames.Length; index++)
                {
                    if (index == 1)
                    {
                        continue;
                    }

                    Check.That(
                        "The native wheel " + index.ToString(CultureInfo.InvariantCulture) + " of the twin kart stays still",
                        provider.TryReadWheelState(driven.VehicleEntity, index, out WheelState idleState)
                            && idleState.rpm == 0f);
                }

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

                wheel.GetWorldPose(out Vector3 position, out Quaternion rotation);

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
                Check.That("The attached wheel spins on its motor torque", appended.rpm > 0f);

                host.Shutdown();
            }
        }

        /// <summary>
        /// A wheel that stands on a rigidbody of its own belongs to that rigidbody,
        /// not to the rigidbody of an ancestor: the owner of the wheel is resolved
        /// from the wheel itself outwards.
        /// </summary>
        private static void TestNestedRigidbodyOwnsItsWheel(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject outer = new GameObject("OuterBody");
                outer.AddComponent<Rigidbody>().mass = 100f;

                GameObject inner = new GameObject("InnerBody");
                inner.transform.SetParent(outer.transform, false);
                inner.AddComponent<Rigidbody>().mass = 50f;

                WheelCollider wheel = inner.AddComponent<WheelCollider>();

                Check.Equal(
                    "The wheel belongs to the rigidbody of its own object",
                    inner.NativeEntityId,
                    wheel.VehicleEntity);
                Check.That("The wheel is bound to a native wheel", wheel.WheelIndex >= 0);

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The rigidbody of the ancestor owns no wheel",
                    !provider.TryReadWheelCount(outer.NativeEntityId, out _));
                Check.That(
                    "The rigidbody of the wheel holds the wheel",
                    provider.TryReadWheelCount(inner.NativeEntityId, out int innerCount) && innerCount == 1);

                host.Shutdown();
            }
        }

        /// <summary>
        /// The settings a game writes reach the native wheel: the description the
        /// native wheel holds carries them, and the component reads them back from
        /// the native wheel.
        /// </summary>
        private static void TestWheelSettingsReachTheNativeWheel(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                GameObject vehicle = new GameObject("ConfiguredVehicle");
                vehicle.transform.position = new Vector3(0f, 0.9f, 8f);
                Rigidbody body = vehicle.AddComponent<Rigidbody>();
                body.mass = 100f;
                vehicle.AddComponent<BoxCollider>();

                GameObject wheelObject = new GameObject("ConfiguredWheel");
                wheelObject.transform.SetParent(vehicle.transform, false);
                WheelCollider wheel = wheelObject.AddComponent<WheelCollider>();

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The native wheel holds the description of the wheel",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out WheelSpec desc));
                Check.Equal("The native wheel holds the wheel mass", 20f, desc.mass);

                wheel.motorTorque = 500f;
                wheel.brakeTorque = 100f;
                wheel.steerAngle = 12f;
                wheel.radius = 0.5f;

                Check.That(
                    "The native wheel holds the settings of the wheel",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out WheelSpec changed));
                Check.Equal("The native wheel holds the motor torque", 500f, changed.motorTorque);
                Check.Equal("The native wheel holds the brake torque", 100f, changed.brakeTorque);
                Check.Equal("The native wheel holds the steer angle", 12f, changed.steerAngle);
                Check.Equal("The native wheel holds the radius", 0.5f, changed.radius);
                Check.Equal("The component reads the motor torque from the native wheel", 500f, wheel.motorTorque);
                Check.Equal("The component reads the steer angle from the native wheel", 12f, wheel.steerAngle);
                Check.Equal("The component reads the radius from the native wheel", 0.5f, wheel.radius);

                host.Shutdown();
            }
        }

        /// <summary>
        /// The friction curve a cooked wheel authored reaches the native wheel:
        /// the description the native wheel holds carries the authored curve.
        /// </summary>
        private static void TestCookedWheelFrictionReachesTheNativeWheel(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The wheel of the cooked scene exists", false);
                    return;
                }

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The native wheel holds the description of the wheel",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out WheelSpec desc));
                CheckFriction("The native wheel holds the authored forward friction", desc.forwardFriction, 0.2f, 1f, 0.8f, 0.75f, 1.5f);
                CheckFriction("The native wheel holds the authored sideways friction", desc.sidewaysFriction, 0.2f, 1f, 0.8f, 0.75f, 1.5f);
                CheckFriction("The component reads the forward friction from the native wheel", wheel.forwardFriction, 0.2f, 1f, 0.8f, 0.75f, 1.5f);
                CheckFriction("The component reads the sideways friction from the native wheel", wheel.sidewaysFriction, 0.2f, 1f, 0.8f, 0.75f, 1.5f);

                host.Shutdown();
            }
        }

        /// <summary>The curve of a wheel in the order the native wheel holds it.</summary>
        private static void CheckFriction(
            string name,
            WheelFrictionCurve curve,
            float extremumSlip,
            float extremumValue,
            float asymptoteSlip,
            float asymptoteValue,
            float stiffness)
        {
            Check.Equal(name + " carries the authored extremum slip", extremumSlip, curve.extremumSlip);
            Check.Equal(name + " carries the authored extremum value", extremumValue, curve.extremumValue);
            Check.Equal(name + " carries the authored asymptote slip", asymptoteSlip, curve.asymptoteSlip);
            Check.Equal(name + " carries the authored asymptote value", asymptoteValue, curve.asymptoteValue);
            Check.Equal(name + " carries the authored stiffness", stiffness, curve.stiffness);
        }

        /// <summary>
        /// The wheel crossings hand their values to the native buffer without a
        /// managed array, so a wheel that is read every frame allocates nothing.
        /// </summary>
        private static void TestWheelCrossingsDoNotAllocate(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The wheel of the allocation scene exists", false);
                    return;
                }

                // Warm up: the first crossing pays the one-time costs of the call path.
                wheel.motorTorque = 100f;
                Check.That("The wheel reads its state", wheel.rpm >= 0f);

                long before = GC.GetAllocatedBytesForCurrentThread();
                for (int step = 0; step < 32; step++)
                {
                    wheel.motorTorque = 100f + step;
                    float rpm = wheel.rpm;
                    wheel.steerAngle = 5f;
                    float radius = wheel.radius;
                    if (rpm < 0f || radius < 0f)
                    {
                        break;
                    }
                }
                long delta = GC.GetAllocatedBytesForCurrentThread() - before;

                Check.That(
                    "The wheel crossings allocate no managed memory (delta " + delta.ToString(CultureInfo.InvariantCulture) + " bytes)",
                    delta == 0);

                host.Shutdown();
            }
        }

        /// <summary>
        /// The staged payload of a bundle carries the cooked scene the player loads:
        /// the player host reads the same bytes the editor cooks, so the managed
        /// wheels of a staged scene exist and can be driven.
        /// </summary>
        private static void TestStagedSceneDrivesItsWheels(string stagedScenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(stagedScenePath);

                GameObject? kart = GameObject.Find(KartName);
                Check.That("The staged scene materializes the kart", kart != null);
                if (kart == null)
                {
                    return;
                }

                Component[] components = kart.GetComponentsInChildren(typeof(WheelCollider), true);
                Check.Equal("The staged scene materializes four managed wheels", 4, components.Length);

                WheelCollider? wheel = FrontLeftWheel();
                Check.That("The staged scene materializes the driven wheel", wheel != null);
                if (wheel == null)
                {
                    return;
                }

                wheel.motorTorque = 500f;
                Tick(host, TickCount);

                Check.That("The staged wheel spins on its motor torque", wheel.rpm > 0f);

                host.Shutdown();
            }
        }

        /// <summary>
        /// The controls a game sets are pushed to the native wheel on every set, so
        /// the native wheel releases the motor torque, the brake torque and the
        /// steer angle the managed side clears.
        /// </summary>
        private static void TestZeroReleaseClearsTheNativeWheel(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The wheel of the release scene exists", false);
                    return;
                }

                wheel.motorTorque = 500f;
                wheel.brakeTorque = 100f;
                wheel.steerAngle = 30f;
                Tick(host, TickCount);

                Check.That("The released wheel spins on its motor torque", wheel.rpm > 0f);
                Check.That("The steered wheel reports its ground hit", wheel.GetGroundHit(out WheelHit steered));
                Check.That("The steered wheel points its contact along the steer", Near(steered.forwardDir, 0.5, 0.0, 0.866));

                wheel.motorTorque = 0f;
                wheel.brakeTorque = 0f;
                wheel.steerAngle = 0f;
                Tick(host, TickCount);

                Check.Equal("The native wheel clears the motor torque", 0f, wheel.rpm);
                Check.That("The released wheel reports its ground hit", wheel.GetGroundHit(out WheelHit released));
                Check.That("The released wheel points its contact along the kart", Near(released.forwardDir, 0.0, 0.0, 1.0));

                host.Shutdown();
            }
        }

        /// <summary>
        /// The controls a game writes on a cooked kart reach the native wheel: the
        /// description the native wheel holds carries the motor torque, the brake
        /// torque and the steer angle, and the component reads the three controls
        /// back from the native wheel.
        /// </summary>
        private static void TestCookedWheelControlReachesTheNativeWheel(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The driven wheel of the cooked kart exists", false);
                    return;
                }

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                wheel.motorTorque = 500f;
                wheel.brakeTorque = 100f;
                wheel.steerAngle = 12f;

                Check.That(
                    "The native wheel holds the controls of the cooked wheel",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out WheelSpec desc));
                Check.Equal("The native wheel holds the motor torque", 500f, desc.motorTorque);
                Check.Equal("The native wheel holds the brake torque", 100f, desc.brakeTorque);
                Check.Equal("The native wheel holds the steer angle", 12f, desc.steerAngle);

                Check.Equal("The wheel reads the motor torque from the native wheel", 500f, wheel.motorTorque);
                Check.Equal("The wheel reads the brake torque from the native wheel", 100f, wheel.brakeTorque);
                Check.Equal("The wheel reads the steer angle from the native wheel", 12f, wheel.steerAngle);

                host.Shutdown();
            }
        }

        /// <summary>
        /// Clearing a control of a cooked kart reaches the native wheel: the
        /// description the native wheel holds shows the cleared control and keeps
        /// the controls that were not cleared, so a cleared control never stays on
        /// the native wheel.
        /// </summary>
        private static void TestCookedWheelControlZeroClearsTheNativeWheel(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The wheel of the clear scene exists", false);
                    return;
                }

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                wheel.motorTorque = 500f;
                wheel.brakeTorque = 100f;
                wheel.steerAngle = 30f;

                wheel.motorTorque = 0f;
                Check.That(
                    "The native wheel holds the description of the cleared motor torque",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out WheelSpec motorCleared));
                Check.Equal("The native wheel clears the motor torque", 0f, motorCleared.motorTorque);
                Check.Equal("The native wheel keeps the brake torque", 100f, motorCleared.brakeTorque);
                Check.Equal("The native wheel keeps the steer angle", 30f, motorCleared.steerAngle);

                wheel.brakeTorque = 0f;
                Check.That(
                    "The native wheel holds the description of the cleared brake torque",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out WheelSpec brakeCleared));
                Check.Equal("The native wheel clears the brake torque", 0f, brakeCleared.brakeTorque);
                Check.Equal("The native wheel keeps the steer angle", 30f, brakeCleared.steerAngle);

                wheel.steerAngle = 0f;
                Check.That(
                    "The native wheel holds the description of the cleared steer angle",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out WheelSpec steerCleared));
                Check.Equal("The native wheel clears the steer angle", 0f, steerCleared.steerAngle);

                Check.Equal("The wheel reads the cleared motor torque", 0f, wheel.motorTorque);
                Check.Equal("The wheel reads the cleared brake torque", 0f, wheel.brakeTorque);
                Check.Equal("The wheel reads the cleared steer angle", 0f, wheel.steerAngle);

                host.Shutdown();
            }
        }

        /// <summary>
        /// The native rejects a control its description does not accept, so the
        /// wheel keeps the controls the native wheel holds: a rejected steer angle
        /// is never reported as the steer angle of the wheel.
        /// </summary>
        private static void TestRejectedControlIsNotReportedAsAccepted(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The wheel of the reject scene exists", false);
                    return;
                }

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                wheel.motorTorque = 500f;
                wheel.brakeTorque = 100f;
                wheel.steerAngle = 12f;

                // The native validates the whole description of the push, so a steer
                // angle that is not a number is rejected and the wheel keeps the
                // controls the native wheel holds.
                wheel.steerAngle = float.NaN;

                Check.That(
                    "The native wheel holds the controls of the rejected push",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out WheelSpec desc));
                Check.Equal("The native wheel keeps the accepted motor torque", 500f, desc.motorTorque);
                Check.Equal("The native wheel keeps the accepted brake torque", 100f, desc.brakeTorque);
                Check.Equal("The native wheel keeps the accepted steer angle", 12f, desc.steerAngle);

                Check.That("The rejected steer angle is no number on the wheel", !float.IsNaN(wheel.steerAngle));
                Check.Equal("The wheel reads the last accepted steer angle", 12f, wheel.steerAngle);
                Check.Equal("The wheel reads the last accepted motor torque", 500f, wheel.motorTorque);
                Check.Equal("The wheel reads the last accepted brake torque", 100f, wheel.brakeTorque);

                host.Shutdown();
            }
        }

        /// <summary>
        /// A kart the native gives no vehicle to has no native wheel to read the
        /// description back from, so the rejected control push leaves the wheel
        /// with the control it pushed: the readback of the wheel reports a control
        /// the native wheel never accepted. This pins the gap in the managed
        /// control channel.
        /// </summary>
        private static void TestRejectedControlKeepsThePushedValueWithoutANativeVehicle(string masslessScenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(masslessScenePath);

                WheelCollider? wheel = FrontLeftWheel();
                if (wheel == null)
                {
                    Check.That("The kart without a native vehicle materializes its wheel", false);
                    return;
                }

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                Check.That(
                    "The kart without a native vehicle holds no native wheel",
                    !provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out _));

                wheel.motorTorque = 500f;

                Check.Equal("The wheel keeps the motor torque it pushed", 500f, wheel.motorTorque);
                Check.That(
                    "The kart without a native vehicle still holds no native wheel",
                    !provider.TryReadWheelDesc(wheel.VehicleEntity, wheel.WheelIndex, out _));

                host.Shutdown();
            }
        }

        /// <summary>The front left wheel of the cooked kart.</summary>
        private static WheelCollider? FrontLeftWheel()
        {
            GameObject? owner = GameObject.Find(FrontLeftWheelName);
            return owner?.GetComponent<WheelCollider>();
        }

        /// <summary>The named wheel of the twin kart.</summary>
        private static WheelCollider? TwinWheel(string name)
        {
            GameObject? owner = GameObject.Find(name);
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

        /// <summary>
        /// The cooked scene of a kart. The mass of the kart body names the mass the
        /// native gives the vehicle of the kart, so a kart without a mass has no
        /// native wheel vehicle.
        /// </summary>
        private static string CookedSceneJson(double kartMass = 100.0)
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
            json.Append(Body(1, Rigidbody(kartMass), BoxCollider(0.4, 0.4, 0.4, 0.0, 0.0, 0.0), null));
            json.Append(',');
            json.Append(Body(2, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(3, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(4, null, null, Wheel()));
            json.Append(',');
            json.Append(Body(5, null, null, Wheel()));
            json.Append(CookedSceneTail());
            return json.ToString();
        }

        /// <summary>
        /// The cooked scene of a vehicle whose four wheels stand at the same place:
        /// the parent body carries the rigidbody and no wheel, and every wheel is
        /// its own body record with one wheel record whose centre is the origin.
        /// </summary>
        private static string TwinSceneJson()
        {
            StringBuilder json = new StringBuilder();
            json.Append("{\"scene_name\":\"TwinScene\",\"digest\":0,\"nodes\":[");
            json.Append(Node(0, GroundName, 0.0, 0.0, 0.0, null));
            json.Append(',');
            json.Append(Node(1, TwinKartName, 0.0, 0.9, 6.0, null));
            for (int index = 0; index < TwinWheelNames.Length; index++)
            {
                json.Append(',');
                json.Append(Node(index + 2, TwinWheelNames[index], 0.0, -0.35, 0.0, 1));
            }
            json.Append("],\"scripts\":[],\"bodies\":[");
            json.Append(Body(0, null, BoxCollider(20.0, 1.0, 20.0, 0.0, -0.5, 0.0), null));
            json.Append(',');
            json.Append(Body(1, Rigidbody(100.0), BoxCollider(0.4, 0.4, 0.4, 0.0, 0.0, 0.0), null));
            for (int index = 0; index < TwinWheelNames.Length; index++)
            {
                json.Append(',');
                json.Append(Body(index + 2, null, null, Wheel()));
            }
            json.Append(CookedSceneTail());
            return json.ToString();
        }

        /// <summary>The sections every cooked scene carries after its bodies.</summary>
        private static string CookedSceneTail()
        {
            return "],\"colliders_2d\":[],\"effectors_2d\":[],\"audio\":[],\"cameras\":[],\"mesh_renderers\":[],\"lights\":[],"
                + "\"environment\":null,\"sprites\":[],\"particles\":[],\"trails\":[],\"animators\":[],\"nav_agents\":[],"
                + "\"nav_obstacles\":[],\"nav_links\":[],\"nav_surfaces\":[],\"terrains\":[],\"canvases\":[],"
                + "\"rect_transforms\":[],\"ui_elements\":[],\"layout_groups\":[],\"content_size_fitters\":[],\"tilemaps\":[],"
                + "\"project_settings\":{\"fixed_timestep\":0.02,\"gravity\":[0.0,-9.81,0.0],\"axes\":[],"
                + "\"identity\":{\"company_name\":null,\"product_name\":null,\"bundle_version\":null,\"active_color_space\":0},"
                + "\"physics\":null,\"physics_2d\":null,"
                + "\"quality\":{\"current_quality\":0,\"levels\":[],\"per_platform_default_quality\":[]},"
                + "\"graphics\":null,\"pipeline_assets\":[]}}";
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
