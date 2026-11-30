using System;

namespace UnityEngine
{
    public interface IPhysicsProvider
    {
        bool Raycast(Vector3 origin, Vector3 direction, float maxDistance, int layerMask, bool includeTriggers, out RaycastHit hit);

        bool Linecast(Vector3 start, Vector3 end, out RaycastHit hitInfo, int layerMask, QueryTriggerInteraction queryTriggerInteraction);

        bool SphereCast(Vector3 origin, Vector3 direction, float radius, out RaycastHit hit, float maxDistance, int layerMask, bool includeTriggers);

        bool BoxCast(Vector3 origin, Vector3 direction, Vector3 halfExtents, out RaycastHit hit, float maxDistance, int layerMask, bool includeTriggers);

        Collider[] OverlapSphere(Vector3 position, float radius, int layerMask, bool includeTriggers);

        bool TryGetBodyPosition(ulong entity, out Vector3 position);

        bool TryGetBodyVelocity(ulong entity, out Vector3 velocity);

        bool TrySetBodyPosition(ulong entity, Vector3 position);

        bool TrySetBodyVelocity(ulong entity, Vector3 velocity);

        bool TrySetBodyRotation(ulong entity, Quaternion rotation)
        {
            return false;
        }

        bool TryAddForce(ulong entity, Vector3 force, ForceMode mode);

        RaycastHit[] RaycastAll(Vector3 origin, Vector3 direction, float maxDistance, int layerMask, bool includeTriggers)
        {
            return Array.Empty<RaycastHit>();
        }

        int RaycastNonAlloc(RaycastHit[] results, Vector3 origin, Vector3 direction, float maxDistance, int layerMask, bool includeTriggers)
        {
            return CopyHits(RaycastAll(origin, direction, maxDistance, layerMask, includeTriggers), results);
        }

        RaycastHit[] SphereCastAll(Vector3 origin, Vector3 direction, float radius, float maxDistance, int layerMask, bool includeTriggers)
        {
            return Array.Empty<RaycastHit>();
        }

        int SphereCastNonAlloc(RaycastHit[] results, Vector3 origin, Vector3 direction, float radius, float maxDistance, int layerMask, bool includeTriggers)
        {
            return CopyHits(SphereCastAll(origin, direction, radius, maxDistance, layerMask, includeTriggers), results);
        }

        bool CapsuleCast(Vector3 point1, Vector3 point2, float radius, Vector3 direction, out RaycastHit hit, float maxDistance, int layerMask, bool includeTriggers)
        {
            hit = default;
            return false;
        }

        Collider[] OverlapBox(Vector3 center, Vector3 halfExtents, Quaternion orientation, int layerMask, bool includeTriggers)
        {
            return Array.Empty<Collider>();
        }

        Collider[] OverlapCapsule(Vector3 point0, Vector3 point1, float radius, int layerMask, bool includeTriggers)
        {
            return Array.Empty<Collider>();
        }

        bool CheckBox(Vector3 center, Vector3 halfExtents, Quaternion orientation, int layerMask, bool includeTriggers)
        {
            return false;
        }

        bool CheckSphere(Vector3 position, float radius, int layerMask, bool includeTriggers)
        {
            return false;
        }

        bool CheckCapsule(Vector3 point1, Vector3 point2, float radius, int layerMask, bool includeTriggers)
        {
            return false;
        }

        bool TrySetBodyCollisionDetectionMode(ulong entity, CollisionDetectionMode mode)
        {
            return false;
        }

        bool TryGetCollisionSummary(ulong a, ulong b, out CollisionSummary summary)
        {
            summary = default;
            return false;
        }

        bool TryGetCollisionContact(ulong a, ulong b, uint index, out ContactPoint contact)
        {
            contact = default;
            return false;
        }

        bool TryMoveBodyPosition(ulong entity, Vector3 position)
        {
            return false;
        }

        void SyncTransforms()
        {
        }

        bool TrySetAutoSyncTransforms(bool enabled)
        {
            return false;
        }

        bool TryGetAutoSyncTransforms(out bool enabled)
        {
            enabled = true;
            return false;
        }
        bool TrySetQueriesHitTriggers(bool enabled)
        {
            return false;
        }
        bool TryGetQueriesHitTriggers(out bool enabled)
        {
            enabled = true;
            return false;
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
    }

    public static partial class Physics
    {
        public const int DefaultRaycastLayers = -1;

        private static bool s_autoSyncTransforms = true;

        public static IPhysicsProvider? Provider { get; set; }
        private static bool s_queriesHitTriggers = true;

        /// <summary>
        /// Reports and overrides whether queries hit trigger colliders.
        /// The value is the project's m_QueriesHitTriggers setting until script sets it.
        /// </summary>
        public static bool queriesHitTriggers
        {
            get
            {
                IPhysicsProvider? provider = Provider;
                if (provider != null && provider.TryGetQueriesHitTriggers(out bool enabled))
                {
                    s_queriesHitTriggers = enabled;
                }
                return s_queriesHitTriggers;
            }
            set
            {
                s_queriesHitTriggers = value;
                IPhysicsProvider? provider = Provider;
                if (provider != null)
                {
                    provider.TrySetQueriesHitTriggers(value);
                }
            }
        }

        /// <summary>Applies pending transform changes to the physics world on request.</summary>
        public static void SyncTransforms()
        {
            IPhysicsProvider? provider = Provider;
            if (provider != null)
            {
                provider.SyncTransforms();
            }
        }

        /// <summary>
        /// Reports whether transform changes reach the physics world before each query.
        /// With it off, pending changes are applied by <see cref="SyncTransforms"/> or the next simulation step.
        /// </summary>
        public static bool autoSyncTransforms
        {
            get
            {
                IPhysicsProvider? provider = Provider;
                if (provider != null && provider.TryGetAutoSyncTransforms(out bool enabled))
                {
                    s_autoSyncTransforms = enabled;
                }
                return s_autoSyncTransforms;
            }
            set
            {
                s_autoSyncTransforms = value;
                IPhysicsProvider? provider = Provider;
                if (provider != null)
                {
                    provider.TrySetAutoSyncTransforms(value);
                }
            }
        }

        public static bool Raycast(Vector3 origin, Vector3 direction, out RaycastHit hit, float maxDistance, int layerMask, QueryTriggerInteraction queryTriggerInteraction = QueryTriggerInteraction.UseGlobal)
        {
            hit = default;
            IPhysicsProvider? provider = Provider;
            if (provider == null)
            {
                return false;
            }
            return provider.Raycast(origin, direction, maxDistance, layerMask, IncludesTriggers(queryTriggerInteraction), out hit);
        }

        public static bool Linecast(Vector3 start, Vector3 end, int layerMask = DefaultRaycastLayers, QueryTriggerInteraction queryTriggerInteraction = QueryTriggerInteraction.UseGlobal)
        {
            return Linecast(start, end, out _, layerMask, queryTriggerInteraction);
        }

        public static bool Linecast(Vector3 start, Vector3 end, out RaycastHit hitInfo, int layerMask = DefaultRaycastLayers, QueryTriggerInteraction queryTriggerInteraction = QueryTriggerInteraction.UseGlobal)
        {
            hitInfo = default;
            IPhysicsProvider? provider = Provider;
            if (provider == null)
            {
                return false;
            }
            return provider.Linecast(start, end, out hitInfo, layerMask, queryTriggerInteraction);
        }

        public static bool SphereCast(Vector3 origin, Vector3 direction, float radius, out RaycastHit hit, float maxDistance, int layerMask, QueryTriggerInteraction queryTriggerInteraction = QueryTriggerInteraction.UseGlobal)
        {
            hit = default;
            IPhysicsProvider? provider = Provider;
            if (provider == null)
            {
                return false;
            }
            return provider.SphereCast(origin, direction, radius, out hit, maxDistance, layerMask, IncludesTriggers(queryTriggerInteraction));
        }

        public static bool BoxCast(Vector3 origin, Vector3 direction, Vector3 halfExtents, out RaycastHit hit, float maxDistance, int layerMask, QueryTriggerInteraction queryTriggerInteraction = QueryTriggerInteraction.UseGlobal)
        {
            hit = default;
            IPhysicsProvider? provider = Provider;
            if (provider == null)
            {
                return false;
            }
            return provider.BoxCast(origin, direction, halfExtents, out hit, maxDistance, layerMask, IncludesTriggers(queryTriggerInteraction));
        }

        public static Collider[] OverlapSphere(Vector3 position, float radius, int layerMask, QueryTriggerInteraction queryTriggerInteraction = QueryTriggerInteraction.UseGlobal)
        {
            IPhysicsProvider? provider = Provider;
            if (provider == null)
            {
                return Array.Empty<Collider>();
            }
            return provider.OverlapSphere(position, radius, layerMask, IncludesTriggers(queryTriggerInteraction));
        }

        internal static bool IncludesTriggers(QueryTriggerInteraction queryTriggerInteraction)
        {
            return queryTriggerInteraction.IncludesTriggers();
        }
    }
}
