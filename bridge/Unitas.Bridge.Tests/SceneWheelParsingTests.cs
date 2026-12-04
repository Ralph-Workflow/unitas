using System;
using System.IO;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// Proves the scene document wheel parser: a wheel that a scene document
    /// authored keeps the values of the document, both in the shape Unity writes
    /// the suspension spring in and in the shape other exporters write it in.
    /// The friction curve of the wheel reaches the native wheel and survives the
    /// reconfiguration of the wheel.
    /// </summary>
    public static class SceneWheelParsingTests
    {
        private const string InlineWheelName = "WheelInline";
        private const string BlockWheelName = "WheelBlock";

        public static void Run()
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "unitas_scene_wheel_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "wheel_scene.unity");
            File.WriteAllText(scenePath, SceneYaml);

            try
            {
                TestAuthoredWheelKeepsItsValues(scenePath);
                TestAuthoredFrictionReachesTheNativeWheel(scenePath);
            }
            finally
            {
                if (Directory.Exists(tempDir))
                {
                    Directory.Delete(tempDir, true);
                }
            }
        }

        private static void TestAuthoredWheelKeepsItsValues(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                CheckWheel(InlineWheelName, InlineWheelName, 0.42f, 12.5f, 0.75f, 0.22f, 31000f, 4600f, 0.45f, 250f, 500f, 12f, 0.1f, -0.25f, 0.2f);
                CheckWheel(BlockWheelName, BlockWheelName, 0.36f, 9f, 0.5f, 0.18f, 22000f, 3300f, 0.25f, 120f, 300f, -8f, -0.1f, -0.2f, 0.2f);
                CheckFriction(InlineWheelName, InlineWheelName);
                CheckFriction(BlockWheelName, BlockWheelName);
                host.Shutdown();
            }
        }

        /// <summary>
        /// The friction curve the scene document authored reaches the native
        /// wheel, and the wheel keeps it when it is reconfigured.
        /// </summary>
        private static void TestAuthoredFrictionReachesTheNativeWheel(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);

                WheelCollider? wheel = Wheel(InlineWheelName);
                Check.That("The scene document materializes the wheel", wheel != null);
                if (wheel == null)
                {
                    return;
                }

                IWheelProvider? provider = WheelProvider.Provider;
                Check.That("The wheel provider is the running host", provider != null);
                if (provider == null)
                {
                    return;
                }

                WheelSpec spec = new WheelSpec
                {
                    radius = 0.4f,
                    mass = 15f,
                    damping = 0.2f,
                    suspensionDistance = 0.3f,
                    spring = 35000f,
                    damper = 4500f,
                    targetPosition = 0.5f,
                    forwardFriction = new WheelFrictionCurve
                    {
                        extremumSlip = 0.4f,
                        extremumValue = 1f,
                        asymptoteSlip = 0.8f,
                        asymptoteValue = 0.75f,
                        stiffness = 1f,
                    },
                    sidewaysFriction = new WheelFrictionCurve
                    {
                        extremumSlip = 0.5f,
                        extremumValue = 0.9f,
                        asymptoteSlip = 0.9f,
                        asymptoteValue = 0.7f,
                        stiffness = 1.2f,
                    },
                };
                Check.That(
                    "The wheel joins the native vehicle",
                    provider.TryAppendWheel(wheel.VehicleEntity, 100f, spec, out int index));
                Check.That(
                    "The native wheel holds the description of the wheel",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, index, out WheelSpec desc));
                CheckFriction("The native wheel holds the authored forward friction", desc.forwardFriction, 0.4f, 1f, 0.8f, 0.75f, 1f);
                CheckFriction("The native wheel holds the authored sideways friction", desc.sidewaysFriction, 0.5f, 0.9f, 0.9f, 0.7f, 1.2f);

                spec.radius = 0.45f;
                Check.That(
                    "The native wheel takes the new description",
                    provider.TryConfigureWheel(wheel.VehicleEntity, index, spec));
                Check.That(
                    "The native wheel holds the description of the wheel",
                    provider.TryReadWheelDesc(wheel.VehicleEntity, index, out WheelSpec changed));
                Check.Equal("The native wheel holds the new radius", 0.45f, changed.radius);
                CheckFriction("The native wheel keeps the forward friction", changed.forwardFriction, 0.4f, 1f, 0.8f, 0.75f, 1f);
                CheckFriction("The native wheel keeps the sideways friction", changed.sidewaysFriction, 0.5f, 0.9f, 0.9f, 0.7f, 1.2f);

                host.Shutdown();
            }
        }

        private static void CheckWheel(
            string name,
            string gameObjectName,
            float radius,
            float mass,
            float damping,
            float suspensionDistance,
            float spring,
            float damper,
            float targetPosition,
            float motorTorque,
            float brakeTorque,
            float steerAngle,
            float centerX,
            float centerY,
            float centerZ)
        {
            GameObject? owner = GameObject.Find(gameObjectName);
            Check.That("The scene document materializes the wheel " + name, owner != null);
            if (owner == null)
            {
                return;
            }

            Component[] components = owner.GetComponentsInChildren(typeof(WheelCollider), true);
            Check.Equal("The wheel " + name + " carries one wheel collider", 1, components.Length);
            if (components.Length != 1)
            {
                return;
            }

            WheelCollider wheel = (WheelCollider)components[0];
            Check.Equal("The wheel " + name + " keeps the authored radius", radius, wheel.radius);
            Check.Equal("The wheel " + name + " keeps the authored mass", mass, wheel.mass);
            Check.Equal("The wheel " + name + " keeps the authored damping", damping, wheel.damping);
            Check.Equal("The wheel " + name + " keeps the authored suspension distance", suspensionDistance, wheel.suspensionDistance);
            Check.Equal("The wheel " + name + " keeps the authored spring", spring, wheel.spring);
            Check.Equal("The wheel " + name + " keeps the authored damper", damper, wheel.damper);
            Check.Equal("The wheel " + name + " keeps the authored target position", targetPosition, wheel.targetPosition);
            Check.Equal("The wheel " + name + " keeps the authored motor torque", motorTorque, wheel.motorTorque);
            Check.Equal("The wheel " + name + " keeps the authored brake torque", brakeTorque, wheel.brakeTorque);
            Check.Equal("The wheel " + name + " keeps the authored steer angle", steerAngle, wheel.steerAngle);
            Check.Equal("The wheel " + name + " keeps the authored center x", centerX, wheel.center.x);
            Check.Equal("The wheel " + name + " keeps the authored center y", centerY, wheel.center.y);
            Check.Equal("The wheel " + name + " keeps the authored center z", centerZ, wheel.center.z);
        }

        /// <summary>
        /// The wheel of a scene document keeps the friction curve the document
        /// authored, in the shape Unity writes the curve in and in the shape
        /// other exporters write it in. A raw scene document binds no native
        /// wheel vehicle in this host, so the native description of the curve is
        /// proven by the cooked document and by the appended wheel.
        /// </summary>
        private static void CheckFriction(string name, string gameObjectName)
        {
            WheelCollider? wheel = Wheel(gameObjectName);
            Check.That("The scene document materializes the wheel " + name, wheel != null);
            if (wheel == null)
            {
                return;
            }

            CheckFriction("The wheel " + name + " keeps the authored forward friction", wheel.forwardFriction, 0.4f, 1f, 0.8f, 0.75f, 1f);
            CheckFriction("The wheel " + name + " keeps the authored sideways friction", wheel.sidewaysFriction, 0.5f, 0.9f, 0.9f, 0.7f, 1.2f);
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

        /// <summary>The wheel of a named game object.</summary>
        private static WheelCollider? Wheel(string gameObjectName)
        {
            GameObject? owner = GameObject.Find(gameObjectName);
            return owner?.GetComponent<WheelCollider>();
        }

        private const string SceneYaml = @"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Component:
  - component: {fileID: 101}
  - component: {fileID: 102}
  m_Layer: 0
  m_Name: Kart
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children:
  - {fileID: 104}
  - {fileID: 107}
  m_Father: {fileID: 0}
--- !u!54 &102
Rigidbody:
  m_GameObject: {fileID: 100}
  m_Mass: 200
  m_UseGravity: 1
--- !u!1 &109
GameObject:
  m_Component:
  - component: {fileID: 110}
  - component: {fileID: 111}
  m_Layer: 0
  m_Name: Ground
--- !u!4 &110
Transform:
  m_GameObject: {fileID: 109}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: -0.5, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!65 &111
BoxCollider:
  m_GameObject: {fileID: 109}
  m_Size: {x: 20, y: 1, z: 20}
  m_Center: {x: 0, y: 0, z: 0}
--- !u!1 &103
GameObject:
  m_Component:
  - component: {fileID: 104}
  - component: {fileID: 105}
  m_Layer: 0
  m_Name: WheelInline
--- !u!4 &104
Transform:
  m_GameObject: {fileID: 103}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: -0.7, y: 0, z: 0.8}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 101}
--- !u!140 &105
WheelCollider:
  m_GameObject: {fileID: 103}
  m_Radius: 0.42
  m_Mass: 12.5
  m_Damping: 0.75
  m_SuspensionDistance: 0.22
  m_SuspensionSpring: {m_Spring: 31000, m_Damper: 4600, m_TargetPosition: 0.45}
  m_MotorTorque: 250
  m_BrakeTorque: 500
  m_SteerAngle: 12
  m_Center: {x: 0.1, y: -0.25, z: 0.2}
  m_ForwardFriction: {m_ExtremumSlip: 0.4, m_ExtremumValue: 1, m_AsymptoteSlip: 0.8, m_AsymptoteValue: 0.75, m_Stiffness: 1}
  m_SidewaysFriction: {m_ExtremumSlip: 0.5, m_ExtremumValue: 0.9, m_AsymptoteSlip: 0.9, m_AsymptoteValue: 0.7, m_Stiffness: 1.2}
--- !u!1 &106
GameObject:
  m_Component:
  - component: {fileID: 107}
  - component: {fileID: 108}
  m_Layer: 0
  m_Name: WheelBlock
--- !u!4 &107
Transform:
  m_GameObject: {fileID: 106}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0.7, y: 0, z: 0.8}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 101}
--- !u!140 &108
WheelCollider:
  m_GameObject: {fileID: 106}
  m_Radius: 0.36
  m_Mass: 9
  m_Damping: 0.5
  m_SuspensionDistance: 0.18
  m_SuspensionSpring:
    m_Spring: 22000
    m_Damper: 3300
    m_TargetPosition: 0.25
  m_MotorTorque: 120
  m_BrakeTorque: 300
  m_SteerAngle: -8
  m_Center: {x: -0.1, y: -0.2, z: 0.2}
  m_ForwardFriction:
    m_ExtremumSlip: 0.4
    m_ExtremumValue: 1
    m_AsymptoteSlip: 0.8
    m_AsymptoteValue: 0.75
    m_Stiffness: 1
  m_SidewaysFriction:
    m_ExtremumSlip: 0.5
    m_ExtremumValue: 0.9
    m_AsymptoteSlip: 0.9
    m_AsymptoteValue: 0.7
    m_Stiffness: 1.2
";
    }
}
