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

        private const string SceneYaml = @"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Layer: 0
  m_Name: Kart
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Father: {fileID: 0}
--- !u!54 &102
Rigidbody:
  m_GameObject: {fileID: 100}
  m_Mass: 200
  m_UseGravity: 1
--- !u!1 &103
GameObject:
  m_Layer: 0
  m_Name: WheelInline
--- !u!4 &104
Transform:
  m_GameObject: {fileID: 103}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: -0.7, y: 0, z: 0.8}
  m_LocalScale: {x: 1, y: 1, z: 1}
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
--- !u!1 &106
GameObject:
  m_Layer: 0
  m_Name: WheelBlock
--- !u!4 &107
Transform:
  m_GameObject: {fileID: 106}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0.7, y: 0, z: 0.8}
  m_LocalScale: {x: 1, y: 1, z: 1}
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
";
    }
}
