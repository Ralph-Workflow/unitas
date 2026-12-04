using System;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost : IWheelProvider
    {
        private const int WheelParamCount = 23;
        private const int WheelDescCount = 19;
        private const int WheelStateCount = 17;
        private const int WheelPoseCount = 7;

        /// <summary>The mass of the vehicle follows the description of the wheel,
        /// and the place of the wheel follows the mass of the vehicle.</summary>
        private const int WheelVehicleMassIndex = WheelDescCount;
        private const int WheelCenterIndex = WheelVehicleMassIndex + 1;

        private static readonly Func<ulong, ulong, UIntPtr, ulong, int> WheelStateCrossing =
            RuntimeInterop.unitas_runtime_wheel_state_at;

        private static readonly Func<ulong, ulong, UIntPtr, ulong, int> WheelPoseCrossing =
            RuntimeInterop.unitas_runtime_wheel_pose_at;

        /// <summary>
        /// Appends a wheel to the native vehicle of the entity. The entity without a
        /// vehicle gets one, the entity with a vehicle keeps its wheels. The
        /// appended wheel takes the next index of the vehicle.
        /// </summary>
        public bool TryAppendWheel(ulong vehicleEntity, float vehicleMass, WheelSpec spec, out int index)
        {
            index = -1;
            if (vehicleEntity == 0)
            {
                return false;
            }

            IntPtr buffer = WheelBuffer(WheelParamCount);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            WriteWheelParam(buffer, vehicleMass, spec);
            if (RuntimeInterop.unitas_runtime_wheel_append_at(_runtimeHandle, vehicleEntity, (ulong)buffer) != 0)
            {
                return false;
            }

            // The appended wheel is the last wheel of the vehicle, so its index is
            // the number of wheels the vehicle holds after the append. Reading the
            // count after the append keeps the index the wheel really took.
            if (!TryReadWheelCount(vehicleEntity, out int count) || count <= 0)
            {
                return false;
            }

            index = count - 1;
            return true;
        }

        public bool TryConfigureWheel(ulong vehicleEntity, int index, WheelSpec spec)
        {
            if (vehicleEntity == 0 || index < 0)
            {
                return false;
            }

            IntPtr buffer = WheelBuffer(WheelDescCount);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            WriteWheelDesc(buffer, 0, spec);
            return RuntimeInterop.unitas_runtime_wheel_configure_at(
                _runtimeHandle,
                vehicleEntity,
                (UIntPtr)(uint)index,
                (ulong)buffer) == 0;
        }

        public bool TryReadWheelDesc(ulong vehicleEntity, int index, out WheelSpec desc)
        {
            desc = default;
            if (!TryReadWheelBuffer(vehicleEntity, index, WheelDescCount, out IntPtr buffer))
            {
                return false;
            }

            if (RuntimeInterop.unitas_runtime_wheel_desc_at(
                _runtimeHandle,
                vehicleEntity,
                (UIntPtr)(uint)index,
                (ulong)buffer) != 0)
            {
                return false;
            }

            desc = ReadWheelDesc(buffer);
            return true;
        }

        public bool TryReadWheelState(ulong vehicleEntity, int index, out WheelState state)
        {
            state = default;
            if (!TryReadWheelBuffer(vehicleEntity, index, WheelStateCount, out IntPtr buffer))
            {
                return false;
            }

            if (WheelStateCrossing(_runtimeHandle, vehicleEntity, (UIntPtr)(uint)index, (ulong)buffer) != 0)
            {
                return false;
            }

            state = new WheelState
            {
                isGrounded = ReadWheelValue(buffer, 0) != 0.0,
                compression = (float)ReadWheelValue(buffer, 1),
                rpm = (float)ReadWheelValue(buffer, 2),
                forwardSlip = (float)ReadWheelValue(buffer, 3),
                sidewaysSlip = (float)ReadWheelValue(buffer, 4),
            };
            return true;
        }

        public bool TryReadWheelHit(ulong vehicleEntity, int index, out WheelHit hit)
        {
            hit = default;
            if (!TryReadWheelBuffer(vehicleEntity, index, WheelStateCount, out IntPtr buffer))
            {
                return false;
            }

            if (WheelStateCrossing(_runtimeHandle, vehicleEntity, (UIntPtr)(uint)index, (ulong)buffer) != 0)
            {
                return false;
            }

            hit = new WheelHit
            {
                point = new Vector3(
                    (float)ReadWheelValue(buffer, 5),
                    (float)ReadWheelValue(buffer, 6),
                    (float)ReadWheelValue(buffer, 7)),
                normal = new Vector3(
                    (float)ReadWheelValue(buffer, 8),
                    (float)ReadWheelValue(buffer, 9),
                    (float)ReadWheelValue(buffer, 10)),
                forwardDir = new Vector3(
                    (float)ReadWheelValue(buffer, 11),
                    (float)ReadWheelValue(buffer, 12),
                    (float)ReadWheelValue(buffer, 13)),
                sidewaysDir = new Vector3(
                    (float)ReadWheelValue(buffer, 14),
                    (float)ReadWheelValue(buffer, 15),
                    (float)ReadWheelValue(buffer, 16)),
                forwardSlip = (float)ReadWheelValue(buffer, 3),
                sidewaysSlip = (float)ReadWheelValue(buffer, 4),
            };
            return true;
        }

        public bool TryReadWheelPose(ulong vehicleEntity, int index, out Vector3 position, out Quaternion rotation)
        {
            position = Vector3.zero;
            rotation = Quaternion.identity;
            if (!TryReadWheelBuffer(vehicleEntity, index, WheelPoseCount, out IntPtr buffer))
            {
                return false;
            }

            if (WheelPoseCrossing(_runtimeHandle, vehicleEntity, (UIntPtr)(uint)index, (ulong)buffer) != 0)
            {
                return false;
            }

            position = new Vector3(
                (float)ReadWheelValue(buffer, 0),
                (float)ReadWheelValue(buffer, 1),
                (float)ReadWheelValue(buffer, 2));
            rotation = new Quaternion(
                (float)ReadWheelValue(buffer, 3),
                (float)ReadWheelValue(buffer, 4),
                (float)ReadWheelValue(buffer, 5),
                (float)ReadWheelValue(buffer, 6));
            return true;
        }

        public bool TryReadWheelCount(ulong vehicleEntity, out int count)
        {
            count = 0;
            if (vehicleEntity == 0)
            {
                return false;
            }

            IntPtr buffer = WheelBuffer(1);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            if (RuntimeInterop.unitas_runtime_wheel_count(_runtimeHandle, vehicleEntity, (ulong)buffer) != 0)
            {
                return false;
            }

            count = (int)ReadWheelValue(buffer, 0);
            return true;
        }

        /// <summary>
        /// Binds a runtime attached component to the native wheel of its vehicle.
        /// The native vehicle keeps the wheels it has, so an attached wheel grows
        /// the vehicle instead of replacing it.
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

            GameObject root = ResolveVehicleRoot(owner);
            ulong vehicleEntity = root.NativeEntityId;
            float mass = ResolveVehicleMass(owner);
            WheelSpec spec = component.Spec;
            spec.center = WheelLocalPosition(owner, root, spec.center);
            if (!TryAppendWheel(vehicleEntity, mass, spec, out int index))
            {
                return false;
            }

            component.BindWheel(vehicleEntity, index);
            return true;
        }

        /// <summary>The vehicle a wheel belongs to: the nearest rigidbody, itself
        /// included.</summary>
        private static GameObject ResolveVehicleRoot(GameObject owner)
        {
            Transform? current = owner.transform;
            while (current != null)
            {
                GameObject? candidate = current.gameObject;
                if (candidate != null && candidate.GetComponent<Rigidbody>() != null)
                {
                    return candidate;
                }

                current = current.parent;
            }

            return owner;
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

        private IntPtr WheelBuffer(int count)
        {
            return RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(count * sizeof(double)));
        }

        private bool TryReadWheelBuffer(ulong vehicleEntity, int index, int count, out IntPtr buffer)
        {
            buffer = IntPtr.Zero;
            if (vehicleEntity == 0 || index < 0)
            {
                return false;
            }

            buffer = WheelBuffer(count);
            return buffer != IntPtr.Zero;
        }

        private static void WriteWheelValue(IntPtr buffer, int index, double value)
        {
            Marshal.WriteInt64(buffer, index * sizeof(double), BitConverter.DoubleToInt64Bits(value));
        }

        private static double ReadWheelValue(IntPtr buffer, int index)
        {
            return BitConverter.Int64BitsToDouble(Marshal.ReadInt64(buffer, index * sizeof(double)));
        }

        /// <summary>The description of the wheel, the mass of the vehicle and the
        /// place of the wheel in the order the native parameter buffer carries
        /// them.</summary>
        private static void WriteWheelParam(IntPtr buffer, float vehicleMass, WheelSpec spec)
        {
            WriteWheelDesc(buffer, 0, spec);
            WriteWheelValue(buffer, WheelVehicleMassIndex, vehicleMass);
            WriteWheelValue(buffer, WheelCenterIndex, spec.center.x);
            WriteWheelValue(buffer, WheelCenterIndex + 1, spec.center.y);
            WriteWheelValue(buffer, WheelCenterIndex + 2, spec.center.z);
        }

        /// <summary>The description of the wheel in the order the native description
        /// buffer carries it: the radius, the mass, the suspension distance, the
        /// spring, the damper, the target position, the motor torque, the brake
        /// torque, the steer angle, the forward friction curve and the sideways
        /// friction curve.</summary>
        private static void WriteWheelDesc(IntPtr buffer, int offset, WheelSpec spec)
        {
            WriteWheelValue(buffer, offset + 0, spec.radius);
            WriteWheelValue(buffer, offset + 1, spec.mass);
            WriteWheelValue(buffer, offset + 2, spec.suspensionDistance);
            WriteWheelValue(buffer, offset + 3, spec.spring);
            WriteWheelValue(buffer, offset + 4, spec.damper);
            WriteWheelValue(buffer, offset + 5, spec.targetPosition);
            WriteWheelValue(buffer, offset + 6, spec.motorTorque);
            WriteWheelValue(buffer, offset + 7, spec.brakeTorque);
            WriteWheelValue(buffer, offset + 8, spec.steerAngle);
            WriteWheelFriction(buffer, offset + 9, spec.forwardFriction);
            WriteWheelFriction(buffer, offset + 14, spec.sidewaysFriction);
        }

        /// <summary>The friction curve in the order the native description buffer
        /// carries it: the slip and the value of the extremum, the slip and the
        /// value of the asymptote and the stiffness.</summary>
        private static void WriteWheelFriction(IntPtr buffer, int offset, WheelFrictionCurve curve)
        {
            WriteWheelValue(buffer, offset + 0, curve.extremumSlip);
            WriteWheelValue(buffer, offset + 1, curve.extremumValue);
            WriteWheelValue(buffer, offset + 2, curve.asymptoteSlip);
            WriteWheelValue(buffer, offset + 3, curve.asymptoteValue);
            WriteWheelValue(buffer, offset + 4, curve.stiffness);
        }

        private static WheelSpec ReadWheelDesc(IntPtr buffer)
        {
            return new WheelSpec
            {
                radius = (float)ReadWheelValue(buffer, 0),
                mass = (float)ReadWheelValue(buffer, 1),
                suspensionDistance = (float)ReadWheelValue(buffer, 2),
                spring = (float)ReadWheelValue(buffer, 3),
                damper = (float)ReadWheelValue(buffer, 4),
                targetPosition = (float)ReadWheelValue(buffer, 5),
                motorTorque = (float)ReadWheelValue(buffer, 6),
                brakeTorque = (float)ReadWheelValue(buffer, 7),
                steerAngle = (float)ReadWheelValue(buffer, 8),
                forwardFriction = ReadWheelFriction(buffer, 9),
                sidewaysFriction = ReadWheelFriction(buffer, 14),
            };
        }

        private static WheelFrictionCurve ReadWheelFriction(IntPtr buffer, int offset)
        {
            return new WheelFrictionCurve
            {
                extremumSlip = (float)ReadWheelValue(buffer, offset + 0),
                extremumValue = (float)ReadWheelValue(buffer, offset + 1),
                asymptoteSlip = (float)ReadWheelValue(buffer, offset + 2),
                asymptoteValue = (float)ReadWheelValue(buffer, offset + 3),
                stiffness = (float)ReadWheelValue(buffer, offset + 4),
            };
        }
    }
}
