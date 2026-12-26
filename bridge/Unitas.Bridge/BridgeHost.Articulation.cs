using System;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Unitas.Bridge
{
    /// <summary>
    /// The articulation operations of the native runtime. The description of the
    /// articulation joint travels through the runtime path buffer.
    /// </summary>
    public sealed partial class BridgeHost : IArticulationProvider
    {
        /// <summary>The values one articulation joint carries: the parent entity, the
        /// kind, the anchor x, y and z, the axis x, y and z, the lower limit, the
        /// upper limit, the drive target, the drive stiffness and the drive damping.</summary>
        private const int ArticulationParamCount = 13;

        /// <summary>The values one articulation configuration carries: the drive
        /// target, the drive stiffness, the drive damping, the lower limit and the
        /// upper limit.</summary>
        private const int ArticulationConfigCount = 5;

        /// <summary>The values one articulation state carries: the joint value, the
        /// joint velocity and the joint count.</summary>
        private const int ArticulationStateCount = 3;

        /// <inheritdoc />
        public bool TryCreateArticulation(
            ulong entity,
            ArticulationJointType jointType,
            ulong parentEntity,
            Vector3 anchor,
            Vector3 axis,
            ArticulationDrive drive)
        {
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            int kind = ToNativeArticulationKind(jointType);
            if (kind == 0)
            {
                return false;
            }

            IntPtr buffer = ArticulationBuffer(ArticulationParamCount);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            WriteArticulationValue(buffer, 0, parentEntity);
            WriteArticulationValue(buffer, 1, kind);
            WriteArticulationValue(buffer, 2, anchor.x);
            WriteArticulationValue(buffer, 3, anchor.y);
            WriteArticulationValue(buffer, 4, anchor.z);
            WriteArticulationValue(buffer, 5, axis.x);
            WriteArticulationValue(buffer, 6, axis.y);
            WriteArticulationValue(buffer, 7, axis.z);
            WriteArticulationValue(buffer, 8, drive.lowerLimit);
            WriteArticulationValue(buffer, 9, drive.upperLimit);
            WriteArticulationValue(buffer, 10, drive.target);
            WriteArticulationValue(buffer, 11, drive.stiffness);
            WriteArticulationValue(buffer, 12, drive.damping);
            return RuntimeInterop.unitas_runtime_articulation_create(
                _runtimeHandle,
                entity,
                (ulong)buffer.ToInt64()) == 0;
        }

        /// <inheritdoc />
        public bool TryConfigureArticulation(ulong entity, ArticulationDrive drive)
        {
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            IntPtr buffer = ArticulationBuffer(ArticulationConfigCount);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            WriteArticulationValue(buffer, 0, drive.target);
            WriteArticulationValue(buffer, 1, drive.stiffness);
            WriteArticulationValue(buffer, 2, drive.damping);
            WriteArticulationValue(buffer, 3, drive.lowerLimit);
            WriteArticulationValue(buffer, 4, drive.upperLimit);
            return RuntimeInterop.unitas_runtime_articulation_configure(
                _runtimeHandle,
                entity,
                (ulong)buffer.ToInt64()) == 0;
        }

        /// <inheritdoc />
        public bool TryGetArticulationState(ulong entity, out ArticulationReducedSpace state)
        {
            state = default;
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            IntPtr buffer = ArticulationBuffer(ArticulationStateCount);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            if (RuntimeInterop.unitas_runtime_articulation_state(
                _runtimeHandle,
                entity,
                (ulong)buffer.ToInt64()) != 0)
            {
                return false;
            }

            byte[] bytes = new byte[ArticulationStateCount * sizeof(double)];
            Marshal.Copy(buffer, bytes, 0, bytes.Length);
            state.position = (float)BitConverter.ToDouble(bytes, 0);
            state.velocity = (float)BitConverter.ToDouble(bytes, 8);
            state.dofCount = (int)BitConverter.ToDouble(bytes, 16);
            return true;
        }

        /// <inheritdoc />
        public bool TryDestroyArticulation(ulong entity)
        {
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_articulation_destroy(_runtimeHandle, entity) == 0;
        }

        private static int ToNativeArticulationKind(ArticulationJointType jointType)
        {
            switch (jointType)
            {
                case ArticulationJointType.RevoluteJoint:
                    return 1;
                case ArticulationJointType.PrismaticJoint:
                    return 2;
                default:
                    return 0;
            }
        }

        private IntPtr ArticulationBuffer(int valueCount)
        {
            return RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(valueCount * sizeof(double)));
        }

        private static void WriteArticulationValue(IntPtr buffer, int index, double value)
        {
            Marshal.WriteInt64(buffer, index * sizeof(double), BitConverter.DoubleToInt64Bits(value));
        }
    }
}
