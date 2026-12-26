using System;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Unitas.Bridge
{
    /// <summary>
    /// The cloth operations of the native runtime. The description of the cloth
    /// and the particle positions travel through the runtime path buffer.
    /// </summary>
    public sealed partial class BridgeHost : IClothProvider
    {
        /// <summary>The description of a cloth: the width, the height, the
        /// resolution x, the resolution y, the mass, the damping and the
        /// particle radius.</summary>
        private const int ClothParamCount = 7;

        /// <summary>The values one particle carries: its x, its y and its z.</summary>
        private const int ClothParticleValueCount = 3;

        /// <inheritdoc />
        public bool TryCreateCloth(
            ulong entity,
            float width,
            float height,
            int resolutionX,
            int resolutionY,
            float mass,
            float damping,
            float particleRadius)
        {
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            IntPtr buffer = ClothBuffer(ClothParamCount);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            WriteClothValue(buffer, 0, width);
            WriteClothValue(buffer, 1, height);
            WriteClothValue(buffer, 2, resolutionX);
            WriteClothValue(buffer, 3, resolutionY);
            WriteClothValue(buffer, 4, mass);
            WriteClothValue(buffer, 5, damping);
            WriteClothValue(buffer, 6, particleRadius);
            return RuntimeInterop.unitas_runtime_cloth_create(
                _runtimeHandle,
                entity,
                (UIntPtr)buffer,
                (ulong)(ClothParamCount * sizeof(double))) == 0;
        }

        /// <inheritdoc />
        public bool TrySetClothDamping(ulong entity, float damping)
        {
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_cloth_set_damping(_runtimeHandle, entity, damping) == 0;
        }

        /// <inheritdoc />
        public bool TryAssignClothCapsuleCollider(
            ulong entity,
            ulong colliderEntity,
            float radius,
            float height,
            int direction)
        {
            if (_runtimeHandle == 0UL || entity == 0UL || colliderEntity == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_cloth_assign_capsule_collider(
                _runtimeHandle,
                entity,
                colliderEntity,
                radius,
                height,
                (uint)direction) == 0;
        }

        /// <inheritdoc />
        public bool TryClearClothColliders(ulong entity)
        {
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_cloth_clear_colliders(_runtimeHandle, entity) == 0;
        }

        /// <inheritdoc />
        public bool TryClearClothTransformMotion(ulong entity)
        {
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_cloth_clear_transform_motion(_runtimeHandle, entity) == 0;
        }

        /// <inheritdoc />
        public bool TryGetClothParticleCount(ulong entity, out int particleCount)
        {
            particleCount = 0;
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            int count = RuntimeInterop.unitas_runtime_cloth_particle_count(_runtimeHandle, entity);
            if (count < 0)
            {
                return false;
            }

            particleCount = count;
            return true;
        }

        /// <inheritdoc />
        public bool TryGetClothVertices(ulong entity, out Vector3[] vertices)
        {
            vertices = Array.Empty<Vector3>();
            if (!TryGetClothParticleCount(entity, out int particleCount))
            {
                return false;
            }

            if (particleCount == 0)
            {
                return true;
            }

            IntPtr buffer = ClothBuffer(particleCount * ClothParticleValueCount);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            int written = RuntimeInterop.unitas_runtime_cloth_get_particles(
                _runtimeHandle,
                entity,
                (UIntPtr)buffer,
                (uint)particleCount);
            if (written < 0)
            {
                return false;
            }

            int valueBytes = ClothParticleValueCount * sizeof(double);
            byte[] bytes = new byte[written * valueBytes];
            Marshal.Copy(buffer, bytes, 0, bytes.Length);
            vertices = new Vector3[written];
            for (int index = 0; index < written; index++)
            {
                int offset = index * valueBytes;
                vertices[index] = new Vector3(
                    (float)BitConverter.ToDouble(bytes, offset),
                    (float)BitConverter.ToDouble(bytes, offset + 8),
                    (float)BitConverter.ToDouble(bytes, offset + 16));
            }
            return true;
        }

        /// <inheritdoc />
        public bool TryGetClothContactCount(ulong entity, out int contactCount)
        {
            contactCount = 0;
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            int count = RuntimeInterop.unitas_runtime_cloth_contact_count(_runtimeHandle, entity);
            if (count < 0)
            {
                return false;
            }

            contactCount = count;
            return true;
        }

        /// <inheritdoc />
        public bool TryDestroyCloth(ulong entity)
        {
            if (_runtimeHandle == 0UL || entity == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_cloth_destroy(_runtimeHandle, entity) == 0;
        }

        private IntPtr ClothBuffer(int valueCount)
        {
            return RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(valueCount * sizeof(double)));
        }

        private static void WriteClothValue(IntPtr buffer, int index, double value)
        {
            Marshal.WriteInt64(buffer, index * sizeof(double), BitConverter.DoubleToInt64Bits(value));
        }
    }
}
