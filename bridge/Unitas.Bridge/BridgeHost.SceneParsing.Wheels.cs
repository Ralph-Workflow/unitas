using System;
using System.Collections.Generic;
using UnityEngine;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost
    {
        /// <summary>The class id of a Unity wheel collider record.</summary>
        private const int WHEEL_COLLIDER_CLASS = 140;

        // The values the native world keeps when a wheel names one it cannot
        // use. The managed wheel holds the same description, so the managed
        // component and the native wheel agree on every value.
        private const float DefaultWheelRadius = 0.5f;
        private const float DefaultWheelMass = 20f;
        private const float DefaultWheelDamping = 0.25f;
        private const float DefaultWheelSuspensionDistance = 0.3f;
        private const float DefaultWheelSpring = 35000f;
        private const float DefaultWheelDamper = 4500f;
        private const float DefaultWheelTargetPosition = 0.5f;

        /// <summary>The friction curve a wheel document is reading.</summary>
        private enum WheelFrictionBlock
        {
            None,
            Forward,
            Sideways,
        }

        /// <summary>
        /// The friction curve a wheel keeps when a document names none. The
        /// native world reads the same curve from a document that names none.
        /// </summary>
        private static readonly WheelFrictionCurve DefaultWheelFriction = new WheelFrictionCurve
        {
            extremumSlip = 0.4f,
            extremumValue = 1f,
            asymptoteSlip = 0.8f,
            asymptoteValue = 0.5f,
            stiffness = 1f,
        };

        /// <summary>The wheels the scene document and its prefabs authored.</summary>
        private readonly List<SceneWheelRecord> _sceneWheels = new List<SceneWheelRecord>();

        /// <summary>
        /// Reads the authored values of a wheel collider. The suspension spring
        /// is written inline by Unity and on its own lines by other exporters,
        /// so both shapes are read.
        /// </summary>
        private static void ApplyWheelColliderLine(SceneDocumentParseState state, string line)
        {
            if (state.CurrentWheelSpringBlock)
            {
                if (line.StartsWith("m_Spring:", StringComparison.Ordinal))
                {
                    state.CurrentWheelSpring = ParseFloatValue(line, state.CurrentWheelSpring);
                    return;
                }

                if (line.StartsWith("m_Damper:", StringComparison.Ordinal))
                {
                    state.CurrentWheelDamper = ParseFloatValue(line, state.CurrentWheelDamper);
                    return;
                }

                if (line.StartsWith("m_TargetPosition:", StringComparison.Ordinal))
                {
                    state.CurrentWheelTargetPosition = ParseFloatValue(line, state.CurrentWheelTargetPosition);
                    return;
                }
            }

            if (state.CurrentWheelFrictionBlock != WheelFrictionBlock.None)
            {
                if (ApplyWheelFrictionValue(state, line))
                {
                    return;
                }

                // The block of the curve ends at the first line that is not one
                // of its values.
                state.CurrentWheelFrictionBlock = WheelFrictionBlock.None;
            }

            if (line.StartsWith("m_GameObject:", StringComparison.Ordinal))
            {
                state.CurrentGameObjectFileId = ExtractFileId(line);
            }
            else if (line.StartsWith("m_Radius:", StringComparison.Ordinal))
            {
                state.CurrentWheelRadius = ParseFloatValue(line, state.CurrentWheelRadius);
            }
            else if (line.StartsWith("m_Mass:", StringComparison.Ordinal))
            {
                state.CurrentWheelMass = ParseFloatValue(line, state.CurrentWheelMass);
            }
            else if (line.StartsWith("m_Damping:", StringComparison.Ordinal))
            {
                state.CurrentWheelDamping = ParseFloatValue(line, state.CurrentWheelDamping);
            }
            else if (line.StartsWith("m_SuspensionDistance:", StringComparison.Ordinal))
            {
                state.CurrentWheelSuspensionDistance = ParseFloatValue(line, state.CurrentWheelSuspensionDistance);
            }
            else if (line.StartsWith("m_SuspensionSpring:", StringComparison.Ordinal))
            {
                ApplyWheelSpringLine(state, line);
            }
            else if (line.StartsWith("m_MotorTorque:", StringComparison.Ordinal))
            {
                state.CurrentWheelMotorTorque = ParseFloatValue(line, state.CurrentWheelMotorTorque);
            }
            else if (line.StartsWith("m_BrakeTorque:", StringComparison.Ordinal))
            {
                state.CurrentWheelBrakeTorque = ParseFloatValue(line, state.CurrentWheelBrakeTorque);
            }
            else if (line.StartsWith("m_SteerAngle:", StringComparison.Ordinal))
            {
                state.CurrentWheelSteerAngle = ParseFloatValue(line, state.CurrentWheelSteerAngle);
            }
            else if (line.StartsWith("m_Center:", StringComparison.Ordinal))
            {
                state.CurrentWheelCenter = ParseVector3Value(line, state.CurrentWheelCenter);
            }
            else if (line.StartsWith("m_ForwardFriction:", StringComparison.Ordinal))
            {
                ApplyWheelFrictionLine(state, line, WheelFrictionBlock.Forward);
            }
            else if (line.StartsWith("m_SidewaysFriction:", StringComparison.Ordinal))
            {
                ApplyWheelFrictionLine(state, line, WheelFrictionBlock.Sideways);
            }
        }

        /// <summary>
        /// Reads the friction curve of a wheel. Unity writes the curve inline,
        /// other exporters write its values on their own lines, so both shapes
        /// are read.
        /// </summary>
        private static void ApplyWheelFrictionLine(SceneDocumentParseState state, string line, WheelFrictionBlock block)
        {
            state.CurrentWheelFrictionBlock = WheelFrictionBlock.None;
            string tail = line.Substring(line.IndexOf(':', StringComparison.Ordinal) + 1).Trim();
            if (tail.Length == 0)
            {
                state.CurrentWheelFrictionBlock = block;
                return;
            }

            int braceStart = tail.IndexOf('{', StringComparison.Ordinal);
            int braceEnd = tail.LastIndexOf('}');
            if (braceStart < 0 || braceEnd <= braceStart)
            {
                return;
            }

            string inner = tail.Substring(braceStart + 1, braceEnd - braceStart - 1);
            string[] parts = inner.Split(',');
            for (int index = 0; index < parts.Length; index++)
            {
                SetWheelFriction(state, block, WheelFrictionPart(CurrentWheelFriction(state, block), parts[index].Trim()));
            }
        }

        /// <summary>
        /// Reads one value of the friction curve a wheel document writes on its
        /// own lines. The line ends the block of the curve when it names none
        /// of its values.
        /// </summary>
        private static bool ApplyWheelFrictionValue(SceneDocumentParseState state, string line)
        {
            if (!line.StartsWith("m_ExtremumSlip:", StringComparison.Ordinal)
                && !line.StartsWith("m_ExtremumValue:", StringComparison.Ordinal)
                && !line.StartsWith("m_AsymptoteSlip:", StringComparison.Ordinal)
                && !line.StartsWith("m_AsymptoteValue:", StringComparison.Ordinal)
                && !line.StartsWith("m_Stiffness:", StringComparison.Ordinal))
            {
                return false;
            }

            WheelFrictionBlock block = state.CurrentWheelFrictionBlock;
            SetWheelFriction(state, block, WheelFrictionPart(CurrentWheelFriction(state, block), line));
            return true;
        }

        /// <summary>The curve of the block a wheel document is reading.</summary>
        private static WheelFrictionCurve CurrentWheelFriction(SceneDocumentParseState state, WheelFrictionBlock block)
        {
            return block == WheelFrictionBlock.Forward
                ? state.CurrentWheelForwardFriction
                : state.CurrentWheelSidewaysFriction;
        }

        /// <summary>Keeps the curve of the block a wheel document is reading.</summary>
        private static void SetWheelFriction(SceneDocumentParseState state, WheelFrictionBlock block, WheelFrictionCurve curve)
        {
            if (block == WheelFrictionBlock.Forward)
            {
                state.CurrentWheelForwardFriction = curve;
            }
            else
            {
                state.CurrentWheelSidewaysFriction = curve;
            }
        }

        /// <summary>Reads one value of a friction curve.</summary>
        private static WheelFrictionCurve WheelFrictionPart(WheelFrictionCurve curve, string part)
        {
            if (part.StartsWith("m_ExtremumSlip:", StringComparison.Ordinal))
            {
                curve.extremumSlip = ParseFloatValue(part, curve.extremumSlip);
            }
            else if (part.StartsWith("m_ExtremumValue:", StringComparison.Ordinal))
            {
                curve.extremumValue = ParseFloatValue(part, curve.extremumValue);
            }
            else if (part.StartsWith("m_AsymptoteSlip:", StringComparison.Ordinal))
            {
                curve.asymptoteSlip = ParseFloatValue(part, curve.asymptoteSlip);
            }
            else if (part.StartsWith("m_AsymptoteValue:", StringComparison.Ordinal))
            {
                curve.asymptoteValue = ParseFloatValue(part, curve.asymptoteValue);
            }
            else if (part.StartsWith("m_Stiffness:", StringComparison.Ordinal))
            {
                curve.stiffness = ParseFloatValue(part, curve.stiffness);
            }

            return curve;
        }

        /// <summary>
        /// Reads the suspension spring of a wheel. Unity writes the spring
        /// inline, other exporters write its values on their own lines.
        /// </summary>
        private static void ApplyWheelSpringLine(SceneDocumentParseState state, string line)
        {
            string tail = line.Substring("m_SuspensionSpring:".Length).Trim();
            if (tail.Length == 0)
            {
                state.CurrentWheelSpringBlock = true;
                return;
            }

            state.CurrentWheelSpringBlock = false;
            int braceStart = tail.IndexOf('{', StringComparison.Ordinal);
            int braceEnd = tail.LastIndexOf('}');
            if (braceStart < 0 || braceEnd <= braceStart)
            {
                return;
            }

            string inner = tail.Substring(braceStart + 1, braceEnd - braceStart - 1);
            string[] parts = inner.Split(',');
            for (int index = 0; index < parts.Length; index++)
            {
                string part = parts[index].Trim();
                if (part.StartsWith("m_Spring:", StringComparison.Ordinal))
                {
                    state.CurrentWheelSpring = ParseFloatValue(part, state.CurrentWheelSpring);
                }
                else if (part.StartsWith("m_Damper:", StringComparison.Ordinal))
                {
                    state.CurrentWheelDamper = ParseFloatValue(part, state.CurrentWheelDamper);
                }
                else if (part.StartsWith("m_TargetPosition:", StringComparison.Ordinal))
                {
                    state.CurrentWheelTargetPosition = ParseFloatValue(part, state.CurrentWheelTargetPosition);
                }
            }
        }

        /// <summary>Puts the wheel values a document carries back to the defaults.</summary>
        private static void ResetSceneWheelState(SceneDocumentParseState state)
        {
            state.CurrentWheelRadius = DefaultWheelRadius;
            state.CurrentWheelMass = DefaultWheelMass;
            state.CurrentWheelDamping = DefaultWheelDamping;
            state.CurrentWheelSuspensionDistance = DefaultWheelSuspensionDistance;
            state.CurrentWheelSpring = DefaultWheelSpring;
            state.CurrentWheelDamper = DefaultWheelDamper;
            state.CurrentWheelTargetPosition = DefaultWheelTargetPosition;
            state.CurrentWheelMotorTorque = 0f;
            state.CurrentWheelBrakeTorque = 0f;
            state.CurrentWheelSteerAngle = 0f;
            state.CurrentWheelCenter = Vector3.zero;
            state.CurrentWheelSpringBlock = false;
            state.CurrentWheelForwardFriction = DefaultWheelFriction;
            state.CurrentWheelSidewaysFriction = DefaultWheelFriction;
            state.CurrentWheelFrictionBlock = WheelFrictionBlock.None;
        }

        /// <summary>The wheel a document authored.</summary>
        private static ParsedWheelColliderRecord WheelRecordFromState(SceneDocumentParseState state)
        {
            return new ParsedWheelColliderRecord(
                state.CurrentGameObjectFileId,
                state.CurrentWheelRadius,
                state.CurrentWheelMass,
                state.CurrentWheelDamping,
                state.CurrentWheelSuspensionDistance,
                state.CurrentWheelSpring,
                state.CurrentWheelDamper,
                state.CurrentWheelTargetPosition,
                state.CurrentWheelMotorTorque,
                state.CurrentWheelBrakeTorque,
                state.CurrentWheelSteerAngle,
                state.CurrentWheelForwardFriction,
                state.CurrentWheelSidewaysFriction,
                state.CurrentWheelCenter);
        }

        /// <summary>
        /// The description of a wheel with the values the native world keeps.
        /// The native falls back to its own default when a wheel names a value
        /// it cannot use, so the managed wheel holds the same description.
        /// </summary>
        private static WheelSpec WheelSpecFromRecord(ParsedWheelColliderRecord record)
        {
            return new WheelSpec
            {
                radius = WheelValue(record.Radius, DefaultWheelRadius, 0f, false),
                mass = WheelValue(record.Mass, DefaultWheelMass, 0f, false),
                damping = WheelValue(record.Damping, DefaultWheelDamping, 0f, true),
                suspensionDistance = WheelValue(record.SuspensionDistance, DefaultWheelSuspensionDistance, 0f, false),
                spring = WheelValue(record.Spring, DefaultWheelSpring, 0f, true),
                damper = WheelValue(record.Damper, DefaultWheelDamper, 0f, true),
                targetPosition = record.TargetPosition >= 0f && record.TargetPosition <= 1f
                    ? record.TargetPosition
                    : DefaultWheelTargetPosition,
                motorTorque = float.IsNaN(record.MotorTorque) || float.IsInfinity(record.MotorTorque)
                    ? 0f
                    : record.MotorTorque,
                brakeTorque = WheelValue(record.BrakeTorque, 0f, 0f, true),
                steerAngle = float.IsNaN(record.SteerAngle) || float.IsInfinity(record.SteerAngle)
                    ? 0f
                    : record.SteerAngle,
                forwardFriction = WheelFriction(record.ForwardFriction),
                sidewaysFriction = WheelFriction(record.SidewaysFriction),
                center = record.Center,
            };
        }

        /// <summary>The friction curve the native world keeps for a wheel.</summary>
        private static WheelFrictionCurve WheelFriction(WheelFrictionCurve curve)
        {
            return new WheelFrictionCurve
            {
                extremumSlip = WheelValue(curve.extremumSlip, DefaultWheelFriction.extremumSlip, 0f, true),
                extremumValue = WheelValue(curve.extremumValue, DefaultWheelFriction.extremumValue, 0f, true),
                asymptoteSlip = WheelValue(curve.asymptoteSlip, DefaultWheelFriction.asymptoteSlip, 0f, true),
                asymptoteValue = WheelValue(curve.asymptoteValue, DefaultWheelFriction.asymptoteValue, 0f, true),
                stiffness = WheelValue(curve.stiffness, DefaultWheelFriction.stiffness, 0f, true),
            };
        }

        /// <summary>The value the native world keeps for a wheel.</summary>
        private static float WheelValue(float value, float fallback, float minimum, bool inclusive)
        {
            if (float.IsNaN(value) || float.IsInfinity(value))
            {
                return fallback;
            }

            bool accepted = inclusive ? value >= minimum : value > minimum;
            return accepted ? value : fallback;
        }

        /// <summary>
        /// Names the entities of the wheels the scene document authored. The
        /// wheels of the prefabs follow, because the native world reads the
        /// documents of a scene before the documents of its prefabs.
        /// </summary>
        private void ApplySceneWheelRecords(SceneDocumentParseState state)
        {
            for (int index = 0; index < state.Wheels.Count; index++)
            {
                ParsedWheelColliderRecord record = state.Wheels[index];
                if (!state.GameObjectEntities.TryGetValue(record.GameObjectFileId, out ulong localEntity))
                {
                    continue;
                }

                _sceneWheels.Add(new SceneWheelRecord(
                    _nextSceneEntityBase + localEntity,
                    WheelSpecFromRecord(record)));
            }
        }

        /// <summary>
        /// Creates the managed wheel components of the scene document. The
        /// native world builds the wheel vehicle of the nearest rigidbody
        /// ancestor and appends the wheel of every binding to it in the order
        /// the documents name them, so the Nth wheel of a vehicle is the Nth
        /// native wheel of that vehicle. The binding is ordinal: a wheel is
        /// addressed by its place in the vehicle, never by the position it
        /// stands at.
        /// </summary>
        private void MaterializeSceneWheelComponents()
        {
            if (_sceneWheels.Count == 0)
            {
                return;
            }

            Dictionary<ulong, List<SceneWheelRecord>> vehicleWheels = new Dictionary<ulong, List<SceneWheelRecord>>();
            List<ulong> unbound = new List<ulong>();
            for (int index = 0; index < _sceneWheels.Count; index++)
            {
                SceneWheelRecord record = _sceneWheels[index];
                ulong vehicleEntity = ResolveSceneVehicleEntity(record.Entity);
                if (vehicleEntity == 0)
                {
                    unbound.Add(record.Entity);
                    continue;
                }

                if (!vehicleWheels.TryGetValue(vehicleEntity, out List<SceneWheelRecord>? slots))
                {
                    slots = new List<SceneWheelRecord>();
                    vehicleWheels[vehicleEntity] = slots;
                }

                slots.Add(record);
            }

            _sceneWheels.Clear();

            foreach (KeyValuePair<ulong, List<SceneWheelRecord>> pair in vehicleWheels)
            {
                List<SceneWheelRecord> slots = pair.Value;
                for (int index = 0; index < slots.Count; index++)
                {
                    SceneWheelRecord record = slots[index];
                    GameObject owner = EnsureSceneGameObject(record.Entity);
                    WireSceneParent(record.Entity, owner);
                    WheelCollider wheel = new WheelCollider();
                    wheel.ApplySpec(record.Spec);
                    owner.AttachComponent(wheel, typeof(WheelCollider));
                    wheel.BindWheel(pair.Key, index);
                }

                ReportSceneWheelBinding(pair.Key, slots.Count);
            }

            for (int index = 0; index < unbound.Count; index++)
            {
                ulong entity = unbound[index];
                Debug.LogWarning($"[scene-wheel] entity={entity} binding=failed reason=no-rigidbody-ancestor");
            }
        }

        /// <summary>The vehicle a wheel belongs to: the nearest ancestor with a rigidbody.</summary>
        private ulong ResolveSceneVehicleEntity(ulong entity)
        {
            ulong current = entity;
            while (true)
            {
                if (_sceneRigidbodies.ContainsKey(current))
                {
                    return current;
                }

                if (!_sceneParentEntities.TryGetValue(current, out ulong parent))
                {
                    return 0;
                }

                current = parent;
            }
        }

        /// <summary>
        /// Reports the wheel binding of a vehicle. The native vehicle has to
        /// hold the wheel the managed component addresses, otherwise the motor
        /// torque of a script reaches nothing.
        /// </summary>
        private void ReportSceneWheelBinding(ulong vehicleEntity, int wheelCount)
        {
            string name = _entityGameObjects.TryGetValue(vehicleEntity, out GameObject? owner) && owner != null
                ? owner.name
                : "GameObject";
            if (!TryReadWheelCount(vehicleEntity, out int nativeCount))
            {
                Debug.LogWarning($"[scene-wheel] vehicle={name} entity={vehicleEntity} wheels={wheelCount} native_wheels=0 binding=failed reason=no-native-vehicle");
                return;
            }

            if (nativeCount < wheelCount)
            {
                Debug.LogWarning($"[scene-wheel] vehicle={name} entity={vehicleEntity} wheels={wheelCount} native_wheels={nativeCount} binding=failed reason=native-wheel-missing");
                return;
            }

            WheelSpec desc = default;
            for (int index = 0; index < wheelCount; index++)
            {
                if (!TryReadWheelDesc(vehicleEntity, index, out desc))
                {
                    Debug.LogWarning($"[scene-wheel] vehicle={name} entity={vehicleEntity} wheel={index} binding=failed reason=no-native-wheel");
                    return;
                }
            }

            Debug.Log($"[scene-wheel] vehicle={name} entity={vehicleEntity} wheels={wheelCount} native_wheels={nativeCount} radius={desc.radius} spring={desc.spring} damper={desc.damper} binding=scene");
        }

        /// <summary>The authored parameters of one wheel of a scene document.</summary>
        private readonly struct ParsedWheelColliderRecord
        {
            public ParsedWheelColliderRecord(
                string gameObjectFileId,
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
                WheelFrictionCurve forwardFriction,
                WheelFrictionCurve sidewaysFriction,
                Vector3 center)
            {
                GameObjectFileId = gameObjectFileId;
                Radius = radius;
                Mass = mass;
                Damping = damping;
                SuspensionDistance = suspensionDistance;
                Spring = spring;
                Damper = damper;
                TargetPosition = targetPosition;
                MotorTorque = motorTorque;
                BrakeTorque = brakeTorque;
                SteerAngle = steerAngle;
                ForwardFriction = forwardFriction;
                SidewaysFriction = sidewaysFriction;
                Center = center;
            }

            public string GameObjectFileId { get; }

            public float Radius { get; }

            public float Mass { get; }

            public float Damping { get; }

            public float SuspensionDistance { get; }

            public float Spring { get; }

            public float Damper { get; }

            public float TargetPosition { get; }

            public float MotorTorque { get; }

            public float BrakeTorque { get; }

            public float SteerAngle { get; }

            public WheelFrictionCurve ForwardFriction { get; }

            public WheelFrictionCurve SidewaysFriction { get; }

            public Vector3 Center { get; }
        }

        /// <summary>A wheel of a scene document and the entity that owns it.</summary>
        private readonly struct SceneWheelRecord
        {
            public SceneWheelRecord(ulong entity, WheelSpec spec)
            {
                Entity = entity;
                Spec = spec;
            }

            public ulong Entity { get; }

            public WheelSpec Spec { get; }
        }
    }
}
