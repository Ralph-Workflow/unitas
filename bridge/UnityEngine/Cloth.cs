using System;

namespace UnityEngine
{
    /// <summary>The capsule collider a cloth collides with.</summary>
    public readonly struct ClothCapsuleCollider
    {
        public ClothCapsuleCollider(ulong entity, float radius, float height, int direction)
        {
            this.entity = entity;
            this.radius = radius;
            this.height = height;
            this.direction = direction;
        }

        /// <summary>The entity the capsule belongs to.</summary>
        public readonly ulong entity;

        /// <summary>The radius of the capsule.</summary>
        public readonly float radius;

        /// <summary>The height of the capsule.</summary>
        public readonly float height;

        /// <summary>The axis the capsule runs along.</summary>
        public readonly int direction;
    }

    /// <summary>The native cloth operations a Cloth component drives.</summary>
    public interface IClothProvider
    {
        bool TryCreateCloth(
            ulong entity,
            float width,
            float height,
            int resolutionX,
            int resolutionY,
            float mass,
            float damping,
            float particleRadius);

        bool TrySetClothDamping(ulong entity, float damping);

        bool TryAssignClothCapsuleCollider(
            ulong entity,
            ulong colliderEntity,
            float radius,
            float height,
            int direction);

        bool TryClearClothColliders(ulong entity);

        bool TryClearClothTransformMotion(ulong entity);

        bool TryGetClothParticleCount(ulong entity, out int particleCount);

        bool TryGetClothVertices(ulong entity, out Vector3[] vertices);

        bool TryGetClothContactCount(ulong entity, out int contactCount);

        bool TryDestroyCloth(ulong entity);
    }

    /// <summary>The native cloth operations, supplied by the running host.</summary>
    public static class ClothProvider
    {
        public static IClothProvider? Provider { get; set; }
    }

    /// <summary>
    /// A cloth surface. The component holds the description of the cloth and drives the
    /// native cloth of its owner.
    /// </summary>
    public sealed class Cloth : Component
    {
        private float _width = 1f;
        private float _height = 1f;
        private int _resolutionX = 5;
        private int _resolutionY = 5;
        private float _mass = 1f;
        private float _damping = 0.98f;
        private float _particleRadius = 0.05f;
        private ClothCapsuleCollider[] _capsuleColliders = Array.Empty<ClothCapsuleCollider>();
        private ulong _nativeEntity;
        private bool _hasNativeCloth;

        /// <summary>The width of the cloth.</summary>
        public float width
        {
            get => _width;
            set
            {
                _width = value;
                CreateNativeCloth();
            }
        }

        /// <summary>The height of the cloth.</summary>
        public float height
        {
            get => _height;
            set
            {
                _height = value;
                CreateNativeCloth();
            }
        }

        /// <summary>The number of particles the cloth holds along its width.</summary>
        public int resolutionX
        {
            get => _resolutionX;
            set
            {
                _resolutionX = value;
                CreateNativeCloth();
            }
        }

        /// <summary>The number of particles the cloth holds along its height.</summary>
        public int resolutionY
        {
            get => _resolutionY;
            set
            {
                _resolutionY = value;
                CreateNativeCloth();
            }
        }

        /// <summary>The mass of the cloth.</summary>
        public float mass
        {
            get => _mass;
            set
            {
                _mass = value;
                CreateNativeCloth();
            }
        }

        /// <summary>The damping of the cloth. It tunes the native cloth instead of recreating it.</summary>
        public float damping
        {
            get => _damping;
            set
            {
                _damping = value;
                TuneNativeCloth();
            }
        }

        /// <summary>The radius of one particle of the cloth.</summary>
        public float particleRadius
        {
            get => _particleRadius;
            set
            {
                _particleRadius = value;
                CreateNativeCloth();
            }
        }

        /// <summary>The capsule colliders the cloth collides with.</summary>
        public ClothCapsuleCollider[] capsuleColliders
        {
            get => _capsuleColliders;
            set
            {
                _capsuleColliders = value ?? Array.Empty<ClothCapsuleCollider>();
                ApplyCapsuleColliders();
            }
        }

        /// <summary>The positions of the particles of the native cloth.</summary>
        public Vector3[] vertices
        {
            get
            {
                IClothProvider? provider = ClothProvider.Provider;
                if (provider == null || !TryGetOwnerEntity(out ulong entity))
                {
                    return Array.Empty<Vector3>();
                }

                if (!provider.TryGetClothVertices(entity, out Vector3[] vertices))
                {
                    return Array.Empty<Vector3>();
                }

                return vertices;
            }
        }

        /// <summary>The number of particles the native cloth holds.</summary>
        public int particleCount
        {
            get
            {
                IClothProvider? provider = ClothProvider.Provider;
                if (provider == null || !TryGetOwnerEntity(out ulong entity))
                {
                    return 0;
                }

                return provider.TryGetClothParticleCount(entity, out int particleCount) ? particleCount : 0;
            }
        }

        /// <summary>The number of contacts the native cloth reports.</summary>
        public int contactCount
        {
            get
            {
                IClothProvider? provider = ClothProvider.Provider;
                if (provider == null || !TryGetOwnerEntity(out ulong entity))
                {
                    return 0;
                }

                return provider.TryGetClothContactCount(entity, out int contactCount) ? contactCount : 0;
            }
        }

        /// <summary>Clears the motion the transform of the owner gave to the cloth.</summary>
        public void ClearTransformMotion()
        {
            IClothProvider? provider = ClothProvider.Provider;
            if (provider == null || !_hasNativeCloth || !TryGetOwnerEntity(out ulong entity))
            {
                return;
            }

            provider.TryClearClothTransformMotion(entity);
        }

        /// <summary>Destroys the native cloth of the component.</summary>
        public bool ReleaseNativeCloth()
        {
            IClothProvider? provider = ClothProvider.Provider;
            if (provider == null || !_hasNativeCloth || !TryGetOwnerEntity(out ulong entity))
            {
                return false;
            }

            if (!provider.TryDestroyCloth(entity))
            {
                return false;
            }

            _hasNativeCloth = false;
            return true;
        }

        /// <summary>
        /// Binds the native cloth of an owner to a cloth component. The component reads the
        /// native cloth; it never creates one.
        /// </summary>
        public static void BindNativeCloth(GameObject owner)
        {
            if (owner == null)
            {
                return;
            }

            IClothProvider? provider = ClothProvider.Provider;
            ulong entity = owner.NativeEntityId;
            if (provider == null || entity == 0)
            {
                return;
            }

            if (!provider.TryGetClothParticleCount(entity, out int particleCount) || particleCount <= 0)
            {
                return;
            }

            Cloth? bound = owner.GetComponent<Cloth>();
            if (bound != null)
            {
                bound.BindNativeEntity(entity);
                return;
            }

            Cloth cloth = new Cloth();
            cloth.BindNativeEntity(entity);
            owner.AttachComponent(cloth, typeof(Cloth));
        }

        /// <summary>Binds the component to the native cloth of an entity.</summary>
        internal void BindNativeEntity(ulong entity)
        {
            _nativeEntity = entity;
            _hasNativeCloth = true;
        }

        /// <summary>The entity the cloth belongs to.</summary>
        private bool TryGetOwnerEntity(out ulong entity)
        {
            if (_nativeEntity != 0)
            {
                entity = _nativeEntity;
                return true;
            }

            GameObject? owner = OwnerOrNull;
            if (owner == null || owner.IsDestroyed)
            {
                entity = 0;
                return false;
            }

            entity = owner.NativeEntityId;
            return entity != 0;
        }

        private void CreateNativeCloth()
        {
            IClothProvider? provider = ClothProvider.Provider;
            if (provider == null || !TryGetOwnerEntity(out ulong entity))
            {
                return;
            }

            bool created = provider.TryCreateCloth(
                entity,
                _width,
                _height,
                _resolutionX,
                _resolutionY,
                _mass,
                _damping,
                _particleRadius);
            if (!created)
            {
                return;
            }

            _hasNativeCloth = true;
            if (_capsuleColliders.Length > 0)
            {
                ApplyCapsuleColliders();
            }
        }

        private void TuneNativeCloth()
        {
            IClothProvider? provider = ClothProvider.Provider;
            if (provider == null || !_hasNativeCloth || !TryGetOwnerEntity(out ulong entity))
            {
                return;
            }

            provider.TrySetClothDamping(entity, _damping);
        }

        private void ApplyCapsuleColliders()
        {
            IClothProvider? provider = ClothProvider.Provider;
            if (provider == null || !_hasNativeCloth || !TryGetOwnerEntity(out ulong entity))
            {
                return;
            }

            provider.TryClearClothColliders(entity);
            for (int i = 0; i < _capsuleColliders.Length; i++)
            {
                ClothCapsuleCollider collider = _capsuleColliders[i];
                provider.TryAssignClothCapsuleCollider(
                    entity,
                    collider.entity,
                    collider.radius,
                    collider.height,
                    collider.direction);
            }
        }
    }
}
