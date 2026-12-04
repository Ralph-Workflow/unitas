using System;
using System.Runtime.InteropServices;
using System.Text;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.PlayerHost.Web
{
    /// <summary>
    /// Web player physics providers backed by the native unitas_runtime handle.
    /// The web host keeps no managed collider objects, so query hits carry the
    /// native point, normal and distance and leave the collider null.
    /// </summary>
    public sealed class WebPhysicsProviders :
        IPhysicsProvider,
        IPhysicsRigidbodyDepthProvider,
        IPhysics2DProvider,
        ICharacterControllerProvider,
        IMeshColliderProvider
    {
        private readonly ulong _runtimeHandle;

        public WebPhysicsProviders(ulong runtimeHandle)
        {
            _runtimeHandle = runtimeHandle;
        }

        // --- IPhysicsProvider (30 members) ---

        public bool Raycast(Vector3 origin, Vector3 direction, float maxDistance, int layerMask, bool includeTriggers, out RaycastHit hit)
        {
            hit = default;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            int count = RuntimeInterop.unitas_runtime_raycast(
                _runtimeHandle,
                origin.x,
                origin.y,
                origin.z,
                direction.x,
                direction.y,
                direction.z,
                maxDistance,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return TakeNearestHit(count, out hit);
        }

        public bool Linecast(Vector3 start, Vector3 end, out RaycastHit hitInfo, int layerMask, QueryTriggerInteraction queryTriggerInteraction)
        {
            hitInfo = default;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            Vector3 delta = end - start;
            float maxDistance = delta.magnitude;
            Vector3 direction = maxDistance > 0f ? delta / maxDistance : Vector3.zero;
            int count = RuntimeInterop.unitas_runtime_linecast(
                _runtimeHandle,
                start.x,
                start.y,
                start.z,
                direction.x,
                direction.y,
                direction.z,
                maxDistance,
                (uint)layerMask,
                queryTriggerInteraction.IncludesTriggers() ? 1 : 0);
            return TakeNearestHit(count, out hitInfo);
        }

        public bool SphereCast(Vector3 origin, Vector3 direction, float radius, out RaycastHit hit, float maxDistance, int layerMask, bool includeTriggers)
        {
            hit = default;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            int count = RuntimeInterop.unitas_runtime_sphere_cast(
                _runtimeHandle,
                origin.x,
                origin.y,
                origin.z,
                direction.x,
                direction.y,
                direction.z,
                radius,
                maxDistance,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return TakeNearestHit(count, out hit);
        }

        public bool BoxCast(Vector3 origin, Vector3 direction, Vector3 halfExtents, out RaycastHit hit, float maxDistance, int layerMask, bool includeTriggers)
        {
            hit = default;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            int count = RuntimeInterop.unitas_runtime_box_cast(
                _runtimeHandle,
                origin.x,
                origin.y,
                origin.z,
                direction.x,
                direction.y,
                direction.z,
                halfExtents.x,
                halfExtents.y,
                halfExtents.z,
                maxDistance,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return TakeNearestHit(count, out hit);
        }

        public Collider[] OverlapSphere(Vector3 position, float radius, int layerMask, bool includeTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<Collider>();
            }

            RuntimeInterop.unitas_runtime_overlap_sphere(
                _runtimeHandle,
                position.x,
                position.y,
                position.z,
                radius,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return Array.Empty<Collider>();
        }

        public bool TryGetBodyPosition(ulong entity, out Vector3 position)
        {
            return TryReadBodyVector(entity, RuntimeInterop.unitas_runtime_body_position, out position);
        }

        public bool TryCreateMeshBody(ulong entity, ulong meshHandle, bool convex, bool isTrigger)
        {
            if (_runtimeHandle == 0 || entity == 0 || meshHandle == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_object_create_mesh_body(
                _runtimeHandle,
                entity,
                meshHandle,
                convex ? 1U : 0U,
                isTrigger ? 1U : 0U) == 0;
        }

        public bool TryGetBodyVelocity(ulong entity, out Vector3 velocity)
        {
            return TryReadBodyVector(entity, RuntimeInterop.unitas_runtime_body_velocity, out velocity);
        }

        public bool TrySetBodyPosition(ulong entity, Vector3 position)
        {
            return TryWriteBodyVector(entity, RuntimeInterop.unitas_runtime_set_body_position, position)
                || TryWriteBodyVector(entity, RuntimeInterop.unitas_runtime_teleport_body_position, position);
        }

        public bool TrySetBodyVelocity(ulong entity, Vector3 velocity)
        {
            return TryWriteBodyVector(entity, RuntimeInterop.unitas_runtime_set_body_velocity, velocity);
        }

        public bool TrySetBodyRotation(ulong entity, Quaternion rotation)
        {
            return TryWriteBodyQuaternion(entity, RuntimeInterop.unitas_runtime_set_body_rotation, rotation)
                || TryWriteBodyQuaternion(entity, RuntimeInterop.unitas_runtime_teleport_body_rotation, rotation);
        }

        public bool TryAddForce(ulong entity, Vector3 force, ForceMode mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 32);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            double[] values = { force.x, force.y, force.z, (double)(int)mode };
            Marshal.Copy(values, 0, buffer, 4);
            return RuntimeInterop.unitas_runtime_add_body_force(_runtimeHandle, entity, buffer) == 0;
        }

        public RaycastHit[] RaycastAll(Vector3 origin, Vector3 direction, float maxDistance, int layerMask, bool includeTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<RaycastHit>();
            }

            int count = RuntimeInterop.unitas_runtime_raycast(
                _runtimeHandle,
                origin.x,
                origin.y,
                origin.z,
                direction.x,
                direction.y,
                direction.z,
                maxDistance,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return ToRaycastHits(ReadQueryHits(count));
        }

        public int RaycastNonAlloc(RaycastHit[] results, Vector3 origin, Vector3 direction, float maxDistance, int layerMask, bool includeTriggers)
        {
            return CopyHits(RaycastAll(origin, direction, maxDistance, layerMask, includeTriggers), results);
        }

        public RaycastHit[] SphereCastAll(Vector3 origin, Vector3 direction, float radius, float maxDistance, int layerMask, bool includeTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<RaycastHit>();
            }

            int count = RuntimeInterop.unitas_runtime_sphere_cast(
                _runtimeHandle,
                origin.x,
                origin.y,
                origin.z,
                direction.x,
                direction.y,
                direction.z,
                radius,
                maxDistance,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return ToRaycastHits(ReadQueryHits(count));
        }

        public int SphereCastNonAlloc(RaycastHit[] results, Vector3 origin, Vector3 direction, float radius, float maxDistance, int layerMask, bool includeTriggers)
        {
            return CopyHits(SphereCastAll(origin, direction, radius, maxDistance, layerMask, includeTriggers), results);
        }

        public bool CapsuleCast(Vector3 point1, Vector3 point2, float radius, Vector3 direction, out RaycastHit hit, float maxDistance, int layerMask, bool includeTriggers)
        {
            hit = default;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            int count = RuntimeInterop.unitas_runtime_capsule_cast(
                _runtimeHandle,
                point1.x,
                point1.y,
                point1.z,
                point2.x,
                point2.y,
                point2.z,
                radius,
                direction.x,
                direction.y,
                direction.z,
                maxDistance,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return TakeNearestHit(count, out hit);
        }

        public Collider[] OverlapBox(Vector3 center, Vector3 halfExtents, Quaternion orientation, int layerMask, bool includeTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<Collider>();
            }

            RuntimeInterop.unitas_runtime_overlap_box(
                _runtimeHandle,
                center.x,
                center.y,
                center.z,
                halfExtents.x,
                halfExtents.y,
                halfExtents.z,
                orientation.x,
                orientation.y,
                orientation.z,
                orientation.w,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return Array.Empty<Collider>();
        }

        public Collider[] OverlapCapsule(Vector3 point0, Vector3 point1, float radius, int layerMask, bool includeTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<Collider>();
            }

            RuntimeInterop.unitas_runtime_overlap_capsule(
                _runtimeHandle,
                point0.x,
                point0.y,
                point0.z,
                point1.x,
                point1.y,
                point1.z,
                radius,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            return Array.Empty<Collider>();
        }

        public bool CheckBox(Vector3 center, Vector3 halfExtents, Quaternion orientation, int layerMask, bool includeTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_check_box(
                _runtimeHandle,
                center.x,
                center.y,
                center.z,
                halfExtents.x,
                halfExtents.y,
                halfExtents.z,
                orientation.x,
                orientation.y,
                orientation.z,
                orientation.w,
                (uint)layerMask,
                includeTriggers ? 1 : 0) > 0;
        }

        public bool CheckSphere(Vector3 position, float radius, int layerMask, bool includeTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_check_sphere(
                _runtimeHandle,
                position.x,
                position.y,
                position.z,
                radius,
                (uint)layerMask,
                includeTriggers ? 1 : 0) > 0;
        }

        public bool CheckCapsule(Vector3 point1, Vector3 point2, float radius, int layerMask, bool includeTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_check_capsule(
                _runtimeHandle,
                point1.x,
                point1.y,
                point1.z,
                point2.x,
                point2.y,
                point2.z,
                radius,
                (uint)layerMask,
                includeTriggers ? 1 : 0) > 0;
        }

        public bool TrySetBodyCollisionDetectionMode(ulong entity, CollisionDetectionMode mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            int nativeMode = mode == CollisionDetectionMode.Discrete ? 0 : 1;
            return RuntimeInterop.unitas_runtime_body_set_collision_detection_mode(_runtimeHandle, entity, nativeMode) == 0;
        }

        public bool TryGetCollisionSummary(ulong a, ulong b, out CollisionSummary summary)
        {
            summary = default;
            if (_runtimeHandle == 0 || a == 0 || b == 0)
            {
                return false;
            }

            if (!TryReadCollisionSummary(a, b, out RuntimeInterop.AbiCollisionSummary native))
            {
                return false;
            }

            summary = new CollisionSummary
            {
                impulse = native.Impulse,
                relativeVelocity = native.RelativeVelocity,
                contactCount = (int)native.ContactCount,
                point = native.Point,
                normal = native.Normal,
            };
            return true;
        }

        public bool TryGetCollisionContact(ulong a, ulong b, uint index, out ContactPoint contact)
        {
            contact = default;
            if (_runtimeHandle == 0 || a == 0 || b == 0)
            {
                return false;
            }

            if (!TryReadCollisionContact(a, b, index, out RuntimeInterop.AbiCollisionContactPoint native))
            {
                return false;
            }

            contact = new ContactPoint
            {
                point = new Vector3((float)native.PointX, (float)native.PointY, (float)native.PointZ),
                normal = new Vector3((float)native.NormalX, (float)native.NormalY, (float)native.NormalZ),
                impulse = native.Impulse,
            };
            return true;
        }

        public bool TryMoveBodyPosition(ulong entity, Vector3 position)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_move_body_position(entity, position.x, position.y, position.z) == 0;
        }

        public void SyncTransforms()
        {
            if (_runtimeHandle == 0)
            {
                return;
            }

            try
            {
                RuntimeInterop.unitas_runtime_sync_transforms_3d(_runtimeHandle);
            }
            catch (EntryPointNotFoundException)
            {
            }
            catch (DllNotFoundException)
            {
            }
        }

        public bool TrySetAutoSyncTransforms(bool enabled)
        {
            if (_runtimeHandle == 0)
            {
                return false;
            }

            try
            {
                return RuntimeInterop.unitas_runtime_physics_set_auto_sync_transforms(_runtimeHandle, enabled ? 1u : 0u) == 0;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        public bool TryGetAutoSyncTransforms(out bool enabled)
        {
            enabled = true;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            try
            {
                int result = RuntimeInterop.unitas_runtime_physics_get_auto_sync_transforms(_runtimeHandle);
                if (result < 0)
                {
                    return false;
                }

                enabled = result != 0;
                return true;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        public bool TrySetQueriesHitTriggers(bool enabled)
        {
            if (_runtimeHandle == 0)
            {
                return false;
            }

            try
            {
                return RuntimeInterop.unitas_runtime_physics_set_queries_hit_triggers(_runtimeHandle, enabled ? 1u : 0u) == 0;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        public bool TryGetQueriesHitTriggers(out bool enabled)
        {
            enabled = true;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            try
            {
                int result = RuntimeInterop.unitas_runtime_physics_get_queries_hit_triggers(_runtimeHandle);
                if (result < 0)
                {
                    return false;
                }

                enabled = result != 0;
                return true;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        // --- IPhysicsRigidbodyDepthProvider (12 members) ---

        public bool TryGetBodyAngularVelocity(ulong entity, out Vector3 angularVelocity)
        {
            angularVelocity = Vector3.zero;
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            ulong buffer = PathBufferAddress(24);
            if (buffer == 0)
            {
                return false;
            }

            if (Native.unitas_runtime_body_angular_velocity(_runtimeHandle, entity, buffer) != 0)
            {
                return false;
            }

            double[] values = new double[3];
            Marshal.Copy(new IntPtr((long)buffer), values, 0, 3);
            angularVelocity = new Vector3((float)values[0], (float)values[1], (float)values[2]);
            return true;
        }

        public bool TrySetBodyAngularVelocity(ulong entity, Vector3 angularVelocity)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            ulong buffer = PathBufferAddress(24);
            if (buffer == 0)
            {
                return false;
            }

            double[] values = { angularVelocity.x, angularVelocity.y, angularVelocity.z };
            Marshal.Copy(values, 0, new IntPtr((long)buffer), 3);
            return Native.unitas_runtime_set_body_angular_velocity(_runtimeHandle, entity, buffer) == 0;
        }

        public bool TryAddBodyTorque(ulong entity, Vector3 torque, ForceMode mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            ulong buffer = PathBufferAddress(32);
            if (buffer == 0)
            {
                return false;
            }

            double[] values = { torque.x, torque.y, torque.z, (double)(int)mode };
            Marshal.Copy(values, 0, new IntPtr((long)buffer), 4);
            return Native.unitas_runtime_add_body_torque(_runtimeHandle, entity, buffer) == 0;
        }

        public bool TryAddBodyRelativeForce(ulong entity, Vector3 force, ForceMode mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            ulong buffer = PathBufferAddress(32);
            if (buffer == 0)
            {
                return false;
            }

            double[] values = { force.x, force.y, force.z, (double)(int)mode };
            Marshal.Copy(values, 0, new IntPtr((long)buffer), 4);
            return Native.unitas_runtime_add_body_relative_force(_runtimeHandle, entity, buffer) == 0;
        }

        public bool TryAddBodyRelativeTorque(ulong entity, Vector3 torque, ForceMode mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            ulong buffer = PathBufferAddress(32);
            if (buffer == 0)
            {
                return false;
            }

            double[] values = { torque.x, torque.y, torque.z, (double)(int)mode };
            Marshal.Copy(values, 0, new IntPtr((long)buffer), 4);
            return Native.unitas_runtime_add_body_relative_torque(_runtimeHandle, entity, buffer) == 0;
        }

        public bool TryAddBodyForceAtPosition(ulong entity, Vector3 force, Vector3 position, ForceMode mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            ulong buffer = PathBufferAddress(56);
            if (buffer == 0)
            {
                return false;
            }

            double[] values =
            {
                force.x,
                force.y,
                force.z,
                position.x,
                position.y,
                position.z,
                (double)(int)mode,
            };
            Marshal.Copy(values, 0, new IntPtr((long)buffer), 7);
            return Native.unitas_runtime_add_body_force_at_position(_runtimeHandle, entity, buffer) == 0;
        }

        public bool TryAddBodyExplosionForce(
            ulong entity,
            float explosionForce,
            Vector3 explosionPosition,
            float explosionRadius,
            float upwardsModifier,
            ForceMode mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            ulong buffer = PathBufferAddress(56);
            if (buffer == 0)
            {
                return false;
            }

            double[] values =
            {
                explosionForce,
                explosionPosition.x,
                explosionPosition.y,
                explosionPosition.z,
                explosionRadius,
                upwardsModifier,
                (double)(int)mode,
            };
            Marshal.Copy(values, 0, new IntPtr((long)buffer), 7);
            return Native.unitas_runtime_add_body_explosion_force(_runtimeHandle, entity, buffer) == 0;
        }

        public bool TrySleepBody(ulong entity)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return Native.unitas_runtime_body_sleep(_runtimeHandle, entity) == 0;
        }

        public bool TryWakeUpBody(ulong entity)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return Native.unitas_runtime_body_wake_up(_runtimeHandle, entity) == 0;
        }

        public bool TryIsBodySleeping(ulong entity, out bool sleeping)
        {
            sleeping = false;
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            int result = Native.unitas_runtime_body_is_sleeping(_runtimeHandle, entity);
            if (result < 0)
            {
                return false;
            }

            sleeping = result != 0;
            return true;
        }

        public bool TrySetBodyInterpolation(ulong entity, RigidbodyInterpolation mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return Native.unitas_runtime_body_set_interpolation(_runtimeHandle, entity, (uint)mode) == 0;
        }

        public bool TrySetBodyConstraints(ulong entity, RigidbodyConstraints constraints)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return Native.unitas_runtime_body_set_constraints(_runtimeHandle, entity, (uint)constraints) == 0;
        }

        // --- IPhysics2DProvider (34 members) ---

        public bool Raycast2D(Vector2 origin, Vector2 direction, float maxDistance, int layerMask, bool includeTriggers, out RaycastHit2D hit)
        {
            hit = default;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            int count = RuntimeInterop.unitas_runtime_raycast2d(
                _runtimeHandle,
                origin.x,
                origin.y,
                direction.x,
                direction.y,
                maxDistance,
                (uint)layerMask,
                includeTriggers ? 1 : 0);
            if (count <= 0)
            {
                return false;
            }

            QueryHit2D[] hits = ReadQueryHits2D(count);
            if (hits.Length == 0)
            {
                return false;
            }

            QueryHit2D nearest = hits[0];
            hit.point = new Vector2(nearest.X, nearest.Y);
            hit.normal = new Vector2(nearest.NX, nearest.NY);
            hit.distance = nearest.Distance;
            hit.fraction = maxDistance > 0f ? nearest.Distance / maxDistance : 0f;
            return true;
        }

        public Collider2D[] OverlapPoint2D(Vector2 position, int layerMask)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<Collider2D>();
            }

            RuntimeInterop.unitas_runtime_overlap_point2d(_runtimeHandle, position.x, position.y, (uint)layerMask);
            return Array.Empty<Collider2D>();
        }

        public Collider2D[] OverlapCircle2D(Vector2 position, float radius, int layerMask)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<Collider2D>();
            }

            RuntimeInterop.unitas_runtime_overlap_circle2d(_runtimeHandle, position.x, position.y, radius, (uint)layerMask);
            return Array.Empty<Collider2D>();
        }

        public Collider2D[] OverlapBox2D(Vector2 position, Vector2 size, float angle, int layerMask)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<Collider2D>();
            }

            RuntimeInterop.unitas_runtime_overlap_box2d(_runtimeHandle, position.x, position.y, size.x / 2f, size.y / 2f, angle, (uint)layerMask);
            return Array.Empty<Collider2D>();
        }

        public RaycastHit2D[] CircleCast2D(Vector2 origin, float radius, Vector2 direction, float distance, int layerMask, ContactFilter2D filter)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<RaycastHit2D>();
            }

            int count = RuntimeInterop.unitas_runtime_circle_cast2d(
                _runtimeHandle,
                origin.x,
                origin.y,
                radius,
                direction.x,
                direction.y,
                distance,
                filter.useTriggers ? 1 : 0,
                (uint)layerMask,
                filter.useDepth ? 1 : 0,
                filter.minDepth,
                filter.maxDepth,
                filter.useOutsideNormalAngle ? 1 : 0,
                filter.minNormalAngle,
                filter.maxNormalAngle);
            return ToRaycastHits2D(ReadQueryHits2D(count), distance);
        }

        public RaycastHit2D[] CapsuleCast2D(Vector2 origin, Vector2 size, CapsuleDirection2D capsuleDirection, float angle, Vector2 direction, float distance, int layerMask, ContactFilter2D filter)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<RaycastHit2D>();
            }

            int count = RuntimeInterop.unitas_runtime_capsule_cast2d(
                _runtimeHandle,
                origin.x,
                origin.y,
                size.x,
                size.y,
                (uint)capsuleDirection,
                angle,
                direction.x,
                direction.y,
                distance,
                filter.useTriggers ? 1 : 0,
                (uint)layerMask,
                filter.useDepth ? 1 : 0,
                filter.minDepth,
                filter.maxDepth,
                filter.useOutsideNormalAngle ? 1 : 0,
                filter.minNormalAngle,
                filter.maxNormalAngle);
            return ToRaycastHits2D(ReadQueryHits2D(count), distance);
        }

        public RaycastHit2D[] BoxCast2D(Vector2 origin, Vector2 size, float angle, Vector2 direction, float distance, int layerMask, ContactFilter2D filter)
        {
            if (_runtimeHandle == 0)
            {
                return Array.Empty<RaycastHit2D>();
            }

            int count = RuntimeInterop.unitas_runtime_box_cast2d(
                _runtimeHandle,
                origin.x,
                origin.y,
                size.x * 0.5f,
                size.y * 0.5f,
                angle,
                direction.x,
                direction.y,
                distance,
                filter.useTriggers ? 1 : 0,
                (uint)layerMask,
                filter.useDepth ? 1 : 0,
                filter.minDepth,
                filter.maxDepth,
                filter.useOutsideNormalAngle ? 1 : 0,
                filter.minNormalAngle,
                filter.maxNormalAngle);
            return ToRaycastHits2D(ReadQueryHits2D(count), distance);
        }

        public bool TrySetBodyConstraints2D(ulong entity, RigidbodyConstraints2D constraints)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_body2d_set_constraints(_runtimeHandle, entity, (uint)constraints) == 0;
        }

        public bool TryCreateCapsuleCollider2D(ulong entity, float radius, float height, int direction, Vector2 offset, bool isTrigger, uint layer = 0u)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_collider2d_create_capsule(
                _runtimeHandle,
                entity,
                radius,
                height,
                (uint)direction,
                offset.x,
                offset.y,
                isTrigger ? 1 : 0,
                layer) == 0;
        }

        public bool TryCreatePolygonCollider2D(ulong entity, ulong attachedBody, Vector2[] points, Vector2 offset, bool isTrigger, uint layer)
        {
            if (_runtimeHandle == 0 || entity == 0 || points == null || points.Length < 3)
            {
                return false;
            }

            float[] rawPoints = new float[points.Length * 2];
            for (int index = 0; index < points.Length; index++)
            {
                rawPoints[index * 2] = points[index].x;
                rawPoints[index * 2 + 1] = points[index].y;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(rawPoints.Length * sizeof(float)));
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            Marshal.Copy(rawPoints, 0, buffer, rawPoints.Length);
            return RuntimeInterop.unitas_runtime_collider2d_create_polygon(
                _runtimeHandle,
                entity,
                attachedBody,
                buffer,
                (uint)points.Length,
                offset.x,
                offset.y,
                isTrigger ? 1u : 0u,
                layer) == 0;
        }

        public bool TryCreateEdgeCollider2D(ulong entity, ulong attachedBody, Vector2[] points, Vector2 offset, bool isTrigger, uint layer)
        {
            if (_runtimeHandle == 0 || entity == 0 || points == null || points.Length < 2)
            {
                return false;
            }

            float[] rawPoints = new float[points.Length * 2];
            for (int index = 0; index < points.Length; index++)
            {
                rawPoints[index * 2] = points[index].x;
                rawPoints[index * 2 + 1] = points[index].y;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)(rawPoints.Length * sizeof(float)));
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            Marshal.Copy(rawPoints, 0, buffer, rawPoints.Length);
            return RuntimeInterop.unitas_runtime_collider2d_create_edge(
                _runtimeHandle,
                entity,
                attachedBody,
                buffer,
                (uint)points.Length,
                offset.x,
                offset.y,
                isTrigger ? 1u : 0u,
                layer) == 0;
        }

        public bool TrySetCompositeCollider2D(ulong entity, ulong compositeEntity, uint geometryType)
        {
            if (_runtimeHandle == 0 || entity == 0 || compositeEntity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_collider2d_set_composite(_runtimeHandle, entity, compositeEntity, geometryType) == 0;
        }

        public bool TryBuildTilemapCollider2D(ulong entity, ulong compositeEntity, string tilemapPath)
        {
            if (_runtimeHandle == 0 || entity == 0 || string.IsNullOrEmpty(tilemapPath))
            {
                return false;
            }

            byte[] utf8Bytes = Encoding.UTF8.GetBytes(tilemapPath);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)utf8Bytes.Length);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            Marshal.Copy(utf8Bytes, 0, buffer, utf8Bytes.Length);
            return RuntimeInterop.unitas_runtime_tilemap_collider2d_build(
                _runtimeHandle,
                entity,
                compositeEntity,
                buffer,
                (uint)utf8Bytes.Length) == 0;
        }

        public bool TrySetColliderMaterial2D(ulong entity, float friction, float bounciness)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_collider2d_set_material(_runtimeHandle, entity, friction, bounciness) == 0;
        }

        public bool TryApplyPhysics2DSettings(Vector2 gravity, int velocityIterations, int positionIterations, bool queriesHitTriggers)
        {
            if (_runtimeHandle == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_physics2d_apply_settings(
                _runtimeHandle,
                gravity.x,
                gravity.y,
                (uint)Math.Max(1, velocityIterations),
                (uint)Math.Max(1, positionIterations),
                queriesHitTriggers ? 1u : 0u) == 0;
        }

        public bool TrySetLayerCollision2D(int layerA, int layerB, bool enabled)
        {
            if (_runtimeHandle == 0 || layerA < 0 || layerA >= 32 || layerB < 0 || layerB >= 32)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_physics2d_set_layer_collision(
                _runtimeHandle,
                (uint)layerA,
                (uint)layerB,
                enabled ? 1u : 0u) == 0;
        }

        public bool TryGetLayerCollision2D(int layerA, int layerB, out bool enabled)
        {
            enabled = true;
            if (_runtimeHandle == 0 || layerA < 0 || layerA >= 32 || layerB < 0 || layerB >= 32)
            {
                return false;
            }

            int result = RuntimeInterop.unitas_runtime_physics2d_get_layer_collision(_runtimeHandle, (uint)layerA, (uint)layerB);
            if (result < 0)
            {
                return false;
            }

            enabled = result != 0;
            return true;
        }

        public bool TryGetBodyVelocity2D(ulong entity, out Vector2 velocity)
        {
            velocity = default;
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 8);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            if (RuntimeInterop.unitas_runtime_body2d_velocity(_runtimeHandle, entity, buffer) != 0)
            {
                return false;
            }

            byte[] bytes = new byte[8];
            Marshal.Copy(buffer, bytes, 0, bytes.Length);
            velocity = new Vector2(BitConverter.ToSingle(bytes, 0), BitConverter.ToSingle(bytes, 4));
            return true;
        }

        public bool TrySetBodyVelocity2D(ulong entity, Vector2 velocity)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_body2d_set_velocity(_runtimeHandle, entity, velocity.x, velocity.y) == 0;
        }

        public bool TryMoveBodyPosition2D(ulong entity, Vector2 position)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_body2d_move_position(_runtimeHandle, entity, position.x, position.y) == 0;
        }

        public bool TrySetBodySimulated2D(ulong entity, bool simulated)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_body2d_set_simulated(_runtimeHandle, entity, simulated ? 1 : 0) == 0;
        }

        public bool TrySetBodyType2D(ulong entity, RigidbodyType2D bodyType)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_body2d_set_body_type(_runtimeHandle, entity, (int)bodyType) == 0;
        }

        public bool TrySetBodyInterpolation2D(ulong entity, RigidbodyInterpolation2D interpolation)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_body2d_set_interpolation(_runtimeHandle, entity, (int)interpolation) == 0;
        }

        public bool TrySetBodyCollisionDetectionMode2D(ulong entity, CollisionDetectionMode2D mode)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_body2d_set_collision_detection_mode(_runtimeHandle, entity, (int)mode) == 0;
        }

        public bool TryGetCollisionSummary2D(ulong a, ulong b, out CollisionSummary2D summary)
        {
            summary = default;
            if (_runtimeHandle == 0 || a == 0 || b == 0)
            {
                return false;
            }

            if (RuntimeInterop.unitas_runtime_collision_summary_2d(a, b, out RuntimeInterop.AbiCollisionSummary2D native) != 0)
            {
                return false;
            }

            summary = new CollisionSummary2D
            {
                impulse = native.Impulse,
                relativeVelocity = native.RelativeVelocity,
                contactCount = (int)native.ContactCount,
                point = native.Point,
                normal = native.Normal,
            };
            return true;
        }

        public bool TryGetCollisionContact2D(ulong a, ulong b, uint index, out ContactPoint2D contact)
        {
            contact = default;
            if (_runtimeHandle == 0 || a == 0 || b == 0)
            {
                return false;
            }

            if (RuntimeInterop.unitas_runtime_collision_contact_2d(a, b, index, out RuntimeInterop.AbiCollisionContactPoint2D native) != 0)
            {
                return false;
            }

            contact = new ContactPoint2D
            {
                point = native.Point,
                normal = native.Normal,
                impulse = native.Impulse,
            };
            return true;
        }

        public bool TryGetTouching2D(ulong a, ulong b, out bool touching)
        {
            touching = false;
            if (_runtimeHandle == 0 || a == 0 || b == 0)
            {
                return false;
            }

            int result;
            try
            {
                result = Native.unitas_runtime_collider2d_is_touching(_runtimeHandle, a, b);
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }

            if (result < 0)
            {
                return false;
            }

            touching = result != 0;
            return true;
        }

        public bool TrySetCollisionIgnore2D(ulong a, ulong b, bool ignore)
        {
            if (_runtimeHandle == 0 || a == 0 || b == 0)
            {
                return false;
            }

            try
            {
                return Native.unitas_runtime_collider2d_ignore_collision(_runtimeHandle, a, b, ignore ? 1u : 0u) == 0;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        public bool TryGetCollisionIgnore2D(ulong a, ulong b, out bool ignore)
        {
            ignore = false;
            if (_runtimeHandle == 0 || a == 0 || b == 0)
            {
                return false;
            }

            int result;
            try
            {
                result = Native.unitas_runtime_collider2d_get_ignore_collision(_runtimeHandle, a, b);
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }

            if (result < 0)
            {
                return false;
            }

            ignore = result != 0;
            return true;
        }

        public void SyncTransforms2D()
        {
            if (_runtimeHandle == 0)
            {
                return;
            }

            try
            {
                RuntimeInterop.unitas_runtime_sync_transforms_2d(_runtimeHandle);
            }
            catch (EntryPointNotFoundException)
            {
            }
            catch (DllNotFoundException)
            {
            }
        }

        public bool TrySetAutoSyncTransforms2D(bool enabled)
        {
            if (_runtimeHandle == 0)
            {
                return false;
            }

            try
            {
                return RuntimeInterop.unitas_runtime_physics2d_set_auto_sync_transforms(_runtimeHandle, enabled ? 1u : 0u) == 0;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        public bool TryGetAutoSyncTransforms2D(out bool enabled)
        {
            enabled = true;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            try
            {
                int result = RuntimeInterop.unitas_runtime_physics2d_get_auto_sync_transforms(_runtimeHandle);
                if (result < 0)
                {
                    return false;
                }

                enabled = result != 0;
                return true;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        public bool TrySetQueriesHitTriggers2D(bool enabled)
        {
            if (_runtimeHandle == 0)
            {
                return false;
            }

            try
            {
                return RuntimeInterop.unitas_runtime_physics2d_set_queries_hit_triggers(_runtimeHandle, enabled ? 1u : 0u) == 0;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        public bool TryGetQueriesHitTriggers2D(out bool enabled)
        {
            enabled = true;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            try
            {
                int result = RuntimeInterop.unitas_runtime_physics2d_get_queries_hit_triggers(_runtimeHandle);
                if (result < 0)
                {
                    return false;
                }

                enabled = result != 0;
                return true;
            }
            catch (EntryPointNotFoundException)
            {
                return false;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        // --- ICharacterControllerProvider (3 members) ---

        public bool TryMove(CharacterMoveInput input, out CharacterMoveOutput output)
        {
            output = default;
            if (_runtimeHandle == 0)
            {
                return false;
            }

            RuntimeInterop.AbiCharacterMoveInput abiInput = new RuntimeInterop.AbiCharacterMoveInput
            {
                EntityId = input.Entity,
                PositionX = input.Position.x,
                PositionY = input.Position.y,
                PositionZ = input.Position.z,
                MotionX = input.Motion.x,
                MotionY = input.Motion.y,
                MotionZ = input.Motion.z,
                Radius = input.Radius,
                Height = input.Height,
                CenterX = input.Center.x,
                CenterY = input.Center.y,
                CenterZ = input.Center.z,
                SlopeLimitDeg = input.SlopeLimit,
                StepOffset = input.StepOffset,
                SkinWidth = input.SkinWidth,
                MinMoveDistance = input.MinMoveDistance,
                DeltaSeconds = input.DeltaSeconds,
                LayerMask = input.LayerMask,
                Enabled = input.Enabled ? (byte)1 : (byte)0,
            };

            if (RuntimeInterop.unitas_runtime_character_move(_runtimeHandle, ref abiInput, out RuntimeInterop.AbiCharacterMoveOutput abiOutput) != 0)
            {
                return false;
            }

            output = new CharacterMoveOutput(
                new Vector3((float)abiOutput.PositionX, (float)abiOutput.PositionY, (float)abiOutput.PositionZ),
                abiOutput.GroundEntityId,
                (CollisionFlags)abiOutput.CollisionFlags,
                abiOutput.IsGrounded != 0);
            return true;
        }

        public bool TryTeleport(ulong entity, Vector3 position)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 24);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            double[] values = { position.x, position.y, position.z };
            Marshal.Copy(values, 0, buffer, 3);
            return RuntimeInterop.unitas_runtime_character_teleport(_runtimeHandle, entity, buffer) == 0;
        }

        public bool TryGetConfig(ulong entity, out CharacterControllerConfig config)
        {
            config = default;
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 76);
            if (buffer == IntPtr.Zero || RuntimeInterop.unitas_runtime_character_controller_config(_runtimeHandle, entity, buffer) != 0)
            {
                return false;
            }

            byte[] bytes = new byte[76];
            Marshal.Copy(buffer, bytes, 0, bytes.Length);
            config = new CharacterControllerConfig(
                (float)BitConverter.ToDouble(bytes, 0),
                (float)BitConverter.ToDouble(bytes, 8),
                new Vector3(
                    (float)BitConverter.ToDouble(bytes, 16),
                    (float)BitConverter.ToDouble(bytes, 24),
                    (float)BitConverter.ToDouble(bytes, 32)),
                (float)BitConverter.ToDouble(bytes, 40),
                (float)BitConverter.ToDouble(bytes, 48),
                (float)BitConverter.ToDouble(bytes, 56),
                (float)BitConverter.ToDouble(bytes, 64),
                bytes[72] != 0);
            return true;
        }

        // --- shared helpers ---

        private ulong PathBufferAddress(ulong capacity)
        {
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, capacity);
            return buffer == IntPtr.Zero ? 0UL : (ulong)buffer.ToInt64();
        }

        private bool TryReadBodyVector(ulong entity, Func<ulong, ulong, IntPtr, int> query, out Vector3 value)
        {
            value = Vector3.zero;
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 24);
            if (buffer == IntPtr.Zero || query(_runtimeHandle, entity, buffer) != 0)
            {
                return false;
            }

            double[] values = new double[3];
            Marshal.Copy(buffer, values, 0, 3);
            value = new Vector3((float)values[0], (float)values[1], (float)values[2]);
            return true;
        }

        private bool TryWriteBodyVector(ulong entity, Func<ulong, ulong, IntPtr, int> setter, Vector3 value)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 24);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            double[] values = { value.x, value.y, value.z };
            Marshal.Copy(values, 0, buffer, 3);
            return setter(_runtimeHandle, entity, buffer) == 0;
        }

        private bool TryWriteBodyQuaternion(ulong entity, Func<ulong, ulong, IntPtr, int> setter, Quaternion value)
        {
            if (_runtimeHandle == 0 || entity == 0)
            {
                return false;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 32);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            double[] values = { value.x, value.y, value.z, value.w };
            Marshal.Copy(values, 0, buffer, 4);
            return setter(_runtimeHandle, entity, buffer) == 0;
        }

        private bool TakeNearestHit(int count, out RaycastHit hit)
        {
            hit = default;
            if (count <= 0)
            {
                return false;
            }

            QueryHit[] hits = ReadQueryHits(count);
            if (hits.Length == 0)
            {
                return false;
            }

            QueryHit nearest = hits[0];
            hit.point = new Vector3((float)nearest.X, (float)nearest.Y, (float)nearest.Z);
            hit.normal = new Vector3((float)nearest.NX, (float)nearest.NY, (float)nearest.NZ);
            hit.distance = (float)nearest.Distance;
            return true;
        }

        private QueryHit[] ReadQueryHits(int count)
        {
            if (count <= 0)
            {
                return Array.Empty<QueryHit>();
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_query_buffer(_runtimeHandle, (uint)(count * RuntimeInterop.QueryRecordSize));
            if (buffer == IntPtr.Zero)
            {
                return Array.Empty<QueryHit>();
            }

            return RuntimeInterop.ReadQueryHits(buffer, count);
        }

        private QueryHit2D[] ReadQueryHits2D(int count)
        {
            if (count <= 0)
            {
                return Array.Empty<QueryHit2D>();
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_query_buffer_2d(_runtimeHandle, (uint)(count * RuntimeInterop.QueryRecord2DSize));
            if (buffer == IntPtr.Zero)
            {
                return Array.Empty<QueryHit2D>();
            }

            return RuntimeInterop.ReadQueryHits2D(buffer, count);
        }

        private static RaycastHit[] ToRaycastHits(QueryHit[] hits)
        {
            RaycastHit[] results = new RaycastHit[hits.Length];
            for (int index = 0; index < hits.Length; index++)
            {
                QueryHit hit = hits[index];
                results[index] = new RaycastHit
                {
                    point = new Vector3((float)hit.X, (float)hit.Y, (float)hit.Z),
                    normal = new Vector3((float)hit.NX, (float)hit.NY, (float)hit.NZ),
                    distance = (float)hit.Distance,
                };
            }

            return results;
        }

        private static RaycastHit2D[] ToRaycastHits2D(QueryHit2D[] hits, float maxDistance)
        {
            RaycastHit2D[] results = new RaycastHit2D[hits.Length];
            for (int index = 0; index < hits.Length; index++)
            {
                QueryHit2D hit = hits[index];
                results[index] = new RaycastHit2D
                {
                    point = new Vector2(hit.X, hit.Y),
                    normal = new Vector2(hit.NX, hit.NY),
                    distance = hit.Distance,
                    fraction = maxDistance > 0f ? hit.Distance / maxDistance : 0f,
                };
            }

            return results;
        }

        private static int CopyHits(RaycastHit[] hits, RaycastHit[] results)
        {
            if (results == null || results.Length == 0)
            {
                return 0;
            }

            int count = Math.Min(hits.Length, results.Length);
            Array.Copy(hits, results, count);
            return count;
        }

        private bool TryReadCollisionSummary(ulong a, ulong b, out RuntimeInterop.AbiCollisionSummary native)
        {
            if (RuntimeInterop.unitas_runtime_collision_summary(a, b, out native) == 0)
            {
                return true;
            }

            if (a != b && RuntimeInterop.unitas_runtime_collision_summary(b, a, out native) == 0)
            {
                return true;
            }

            native = default;
            return false;
        }

        private bool TryReadCollisionContact(ulong a, ulong b, uint index, out RuntimeInterop.AbiCollisionContactPoint native)
        {
            if (RuntimeInterop.unitas_runtime_collision_contact(a, b, index, out native) == 0)
            {
                return true;
            }

            if (a != b && RuntimeInterop.unitas_runtime_collision_contact(b, a, index, out native) == 0)
            {
                return true;
            }

            native = default;
            return false;
        }

        /// <summary>
        /// Native entry points that Unitas.Bridge keeps internal. The rigidbody
        /// depth buffer is a u64 address in the native ABI, so it is declared as
        /// ulong rather than IntPtr to stay correct on the 32-bit web target.
        /// </summary>
        private static class Native
        {
            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_body_angular_velocity(ulong handle, ulong entity, ulong outBuffer);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_set_body_angular_velocity(ulong handle, ulong entity, ulong inBuffer);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_add_body_torque(ulong handle, ulong entity, ulong inBuffer);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_add_body_relative_force(ulong handle, ulong entity, ulong inBuffer);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_add_body_relative_torque(ulong handle, ulong entity, ulong inBuffer);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_add_body_force_at_position(ulong handle, ulong entity, ulong inBuffer);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_add_body_explosion_force(ulong handle, ulong entity, ulong inBuffer);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_body_sleep(ulong handle, ulong entity);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_body_wake_up(ulong handle, ulong entity);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_body_is_sleeping(ulong handle, ulong entity);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_body_set_interpolation(ulong handle, ulong entity, uint mode);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_body_set_constraints(ulong handle, ulong entity, uint constraints);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_collider2d_is_touching(ulong handle, ulong first, ulong second);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_collider2d_ignore_collision(ulong handle, ulong first, ulong second, uint ignore);

            [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
            public static extern int unitas_runtime_collider2d_get_ignore_collision(ulong handle, ulong first, ulong second);
        }
    }
}
