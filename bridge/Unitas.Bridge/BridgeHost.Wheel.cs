using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost : IWheelProvider
    {
        private const int WheelParamCount = 12;
        private const int WheelConfigCount = 3;
        private const int WheelStateCount = 17;
        private const int WheelPoseCount = 7;

        /// <summary>The wheels of one native vehicle, in native wheel order.</summary>
        private sealed class VehicleWheelSlot
        {
            public int NativeIndex;
            public WheelCollider? Component;
            public Vector3 LocalPosition;
        }

        private readonly Dictionary<ulong, List<VehicleWheelSlot>> _vehicleWheels = new Dictionary<ulong, List<VehicleWheelSlot>>();

        public bool TryCreateWheel(ulong vehicleEntity, float vehicleMass, WheelSpec spec, out int index)
        {
            index = -1;
            if (vehicleEntity == 0)
            {
                return false;
            }

            double[] values = new double[WheelParamCount];
            values[0] = vehicleMass;
            values[1] = spec.radius;
            values[2] = spec.suspensionDistance;
            values[3] = spec.spring;
            values[4] = spec.damper;
            values[5] = spec.targetPosition;
            values[6] = spec.motorTorque;
            values[7] = spec.brakeTorque;
            values[8] = spec.steerAngle;
            values[9] = spec.center.x;
            values[10] = spec.center.y;
            values[11] = spec.center.z;

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(values.Length * sizeof(double)));
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            Marshal.Copy(values, 0, buffer, values.Length);
            if (RuntimeInterop.unitas_runtime_wheel_create(_runtimeHandle, vehicleEntity, (ulong)buffer) != 0)
            {
                return false;
            }

            index = 0;
            return true;
        }

        public bool TryConfigureWheel(ulong vehicleEntity, int index, float motorTorque, float brakeTorque, float steerAngle)
        {
            if (vehicleEntity == 0 || index < 0)
            {
                return false;
            }

            double[] values = new double[WheelConfigCount];
            values[0] = motorTorque;
            values[1] = brakeTorque;
            values[2] = steerAngle;

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(values.Length * sizeof(double)));
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            Marshal.Copy(values, 0, buffer, values.Length);
            return RuntimeInterop.unitas_runtime_wheel_configure_at(
                _runtimeHandle,
                vehicleEntity,
                (UIntPtr)(uint)index,
                (ulong)buffer) == 0;
        }

        public bool TryReadWheelState(ulong vehicleEntity, int index, out WheelState state)
        {
            state = default;
            double[]? values = ReadWheelBuffer(vehicleEntity, index, WheelStateCount, RuntimeInterop.unitas_runtime_wheel_state_at);
            if (values == null)
            {
                return false;
            }

            state = new WheelState
            {
                isGrounded = values[0] != 0.0,
                compression = (float)values[1],
                rpm = (float)values[2],
                forwardSlip = (float)values[3],
                sidewaysSlip = (float)values[4],
            };
            return true;
        }

        public bool TryReadWheelHit(ulong vehicleEntity, int index, out WheelHit hit)
        {
            hit = default;
            double[]? values = ReadWheelBuffer(vehicleEntity, index, WheelStateCount, RuntimeInterop.unitas_runtime_wheel_state_at);
            if (values == null)
            {
                return false;
            }

            hit = new WheelHit
            {
                point = new Vector3((float)values[5], (float)values[6], (float)values[7]),
                normal = new Vector3((float)values[8], (float)values[9], (float)values[10]),
                forwardDir = new Vector3((float)values[11], (float)values[12], (float)values[13]),
                sidewaysDir = new Vector3((float)values[14], (float)values[15], (float)values[16]),
                forwardSlip = (float)values[3],
                sidewaysSlip = (float)values[4],
            };
            return true;
        }

        public bool TryReadWheelPose(ulong vehicleEntity, int index, out Vector3 position, out Quaternion rotation)
        {
            position = Vector3.zero;
            rotation = Quaternion.identity;
            double[]? values = ReadWheelBuffer(vehicleEntity, index, WheelPoseCount, RuntimeInterop.unitas_runtime_wheel_pose_at);
            if (values == null)
            {
                return false;
            }

            position = new Vector3((float)values[0], (float)values[1], (float)values[2]);
            rotation = new Quaternion((float)values[3], (float)values[4], (float)values[5], (float)values[6]);
            return true;
        }

        public bool TryReadWheelCount(ulong vehicleEntity, out int count)
        {
            count = 0;
            if (vehicleEntity == 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)sizeof(double));
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            if (RuntimeInterop.unitas_runtime_wheel_count(_runtimeHandle, vehicleEntity, (ulong)buffer) != 0)
            {
                return false;
            }

            double[] values = new double[1];
            Marshal.Copy(buffer, values, 0, 1);
            count = (int)values[0];
            return true;
        }

        private double[]? ReadWheelBuffer(
            ulong vehicleEntity,
            int index,
            int count,
            Func<ulong, ulong, UIntPtr, ulong, int> call)
        {
            if (vehicleEntity == 0 || index < 0)
            {
                return null;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(count * sizeof(double)));
            if (buffer == IntPtr.Zero)
            {
                return null;
            }

            if (call(_runtimeHandle, vehicleEntity, (UIntPtr)(uint)index, (ulong)buffer) != 0)
            {
                return null;
            }

            double[] values = new double[count];
            Marshal.Copy(buffer, values, 0, count);
            return values;
        }

        /// <summary>
        /// Registers a wheel of a scene vehicle. The native wheel order is the cooked
        /// record order, so the slot keeps the index the native uses for that wheel.
        /// </summary>
        internal void RegisterSceneWheel(ulong vehicleEntity, int nativeIndex, WheelCollider component, Vector3 localPosition)
        {
            if (!_vehicleWheels.TryGetValue(vehicleEntity, out List<VehicleWheelSlot>? slots))
            {
                slots = new List<VehicleWheelSlot>();
                _vehicleWheels[vehicleEntity] = slots;
            }

            slots.Add(new VehicleWheelSlot
            {
                NativeIndex = nativeIndex,
                Component = component,
                LocalPosition = localPosition,
            });
        }

        /// <summary>
        /// Creates the native wheel of a runtime attached component. The native wheel
        /// vehicle is built whole, so a vehicle that already has wheels cannot grow
        /// one through the pinned exports.
        /// </summary>
        public bool TryAttachWheel(ulong entity, WheelCollider component)
        {
            if (entity == 0 || component == null)
            {
                return false;
            }

            GameObject? owner = component.gameObject;
            if (owner == null)
            {
                return false;
            }

            ulong vehicleEntity = ResolveVehicleEntity(owner);
            if (TryReadWheelCount(vehicleEntity, out int existing) && existing > 0)
            {
                Debug.LogWarning(
                    "A wheel cannot be added to a vehicle that already has "
                    + existing.ToString(System.Globalization.CultureInfo.InvariantCulture)
                    + " wheels: the native wheel vehicle is built whole.",
                    owner);
                return false;
            }

            float mass = ResolveVehicleMass(owner);
            if (!TryCreateWheel(vehicleEntity, mass, component.Spec, out int index))
            {
                return false;
            }

            component.BindWheel(vehicleEntity, index);
            RegisterSceneWheel(vehicleEntity, index, component, Vector3.zero);
            return true;
        }

        /// <summary>The vehicle a wheel belongs to: the nearest ancestor with a rigidbody.</summary>
        private static ulong ResolveVehicleEntity(GameObject owner)
        {
            Transform? current = owner.transform.parent;
            while (current != null)
            {
                GameObject? candidate = current.gameObject;
                if (candidate != null && candidate.GetComponent<Rigidbody>() != null)
                {
                    return candidate.NativeEntityId;
                }

                current = current.parent;
            }

            return owner.NativeEntityId;
        }

        private static float ResolveVehicleMass(GameObject owner)
        {
            Rigidbody? body = owner.GetComponent<Rigidbody>();
            if (body != null)
            {
                return body.mass;
            }

            Transform? current = owner.transform.parent;
            while (current != null)
            {
                GameObject? candidate = current.gameObject;
                if (candidate != null)
                {
                    Rigidbody? parentBody = candidate.GetComponent<Rigidbody>();
                    if (parentBody != null)
                    {
                        return parentBody.mass;
                    }
                }

                current = current.parent;
            }

            return 1f;
        }
    }
}
