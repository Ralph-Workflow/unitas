namespace UnityEngine
{
    /// <summary>The kind of joint an articulation body drives.</summary>
    public enum ArticulationJointType
    {
        /// <summary>A joint that holds both bodies in place; the native solver refuses it.</summary>
        FixedJoint = 0,
        /// <summary>A joint that turns around one axis.</summary>
        RevoluteJoint = 1,
        /// <summary>A joint that slides along one axis.</summary>
        PrismaticJoint = 2,
    }

    /// <summary>The limits and the drive of an articulation joint.</summary>
    public struct ArticulationDrive
    {
        /// <summary>The lower limit of the joint.</summary>
        public float lowerLimit;
        /// <summary>The upper limit of the joint.</summary>
        public float upperLimit;
        /// <summary>The stiffness of the drive of the joint.</summary>
        public float stiffness;
        /// <summary>The damping of the drive of the joint.</summary>
        public float damping;
        /// <summary>The position the drive of the joint pulls towards.</summary>
        public float target;
    }

    /// <summary>The reduced coordinates of an articulation joint.</summary>
    public struct ArticulationReducedSpace
    {
        /// <summary>The reduced position of the joint.</summary>
        public float position;
        /// <summary>The rate of the reduced position of the joint.</summary>
        public float velocity;
        /// <summary>The number of degrees of freedom of the joint.</summary>
        public int dofCount;
    }

    /// <summary>The native articulation operations an ArticulationBody component drives.</summary>
    public interface IArticulationProvider
    {
        bool TryCreateArticulation(
            ulong entity,
            ArticulationJointType jointType,
            ulong parentEntity,
            Vector3 anchor,
            Vector3 axis,
            ArticulationDrive drive);

        bool TryConfigureArticulation(ulong entity, ArticulationDrive drive);

        bool TryGetArticulationState(ulong entity, out ArticulationReducedSpace state);

        bool TryDestroyArticulation(ulong entity);
    }

    /// <summary>The native articulation operations, supplied by the running host.</summary>
    public static class ArticulationProvider
    {
        public static IArticulationProvider? Provider { get; set; }
    }

    /// <summary>
    /// An articulation body. The component holds the description of the joint and drives
    /// the native articulation of its owner.
    /// </summary>
    public sealed class ArticulationBody : Component
    {
        private ArticulationJointType _jointType = ArticulationJointType.RevoluteJoint;
        private ulong _parentEntity;
        private Vector3 _anchorPosition = Vector3.zero;
        private Vector3 _anchorAxis = Vector3.up;
        private ArticulationDrive _xDrive = new ArticulationDrive
        {
            lowerLimit = -Mathf.PI,
            upperLimit = Mathf.PI,
            stiffness = 100f,
            damping = 20f,
        };
        private ulong _nativeEntity;
        private bool _hasNativeArticulation;

        /// <summary>
        /// The kind of joint the articulation drives. A fixed joint destroys the native
        /// articulation, because the native solver refuses it.
        /// </summary>
        public ArticulationJointType jointType
        {
            get => _jointType;
            set
            {
                _jointType = value;
                ApplyStructuralChange();
            }
        }

        /// <summary>The entity the joint attaches to.</summary>
        public ulong parentEntity
        {
            get => _parentEntity;
            set
            {
                _parentEntity = value;
                ApplyStructuralChange();
            }
        }

        /// <summary>The anchor of the joint in the space of the owner.</summary>
        public Vector3 anchorPosition
        {
            get => _anchorPosition;
            set
            {
                _anchorPosition = value;
                ApplyStructuralChange();
            }
        }

        /// <summary>The axis of the joint.</summary>
        public Vector3 anchorAxis
        {
            get => _anchorAxis;
            set
            {
                _anchorAxis = value;
                ApplyStructuralChange();
            }
        }

        /// <summary>
        /// The limits and the drive of the joint. It tunes the native articulation
        /// instead of recreating it, and keeps the previous drive when the native
        /// solver refuses the new one.
        /// </summary>
        public ArticulationDrive xDrive
        {
            get => _xDrive;
            set
            {
                ArticulationDrive previous = _xDrive;
                _xDrive = value;
                if (_hasNativeArticulation && !Configure())
                {
                    _xDrive = previous;
                }
            }
        }

        /// <summary>The reduced position of the joint.</summary>
        public ArticulationReducedSpace jointPosition
        {
            get
            {
                TryGetNativeState(out ArticulationReducedSpace state);
                return state;
            }
        }

        /// <summary>The reduced velocity of the joint.</summary>
        public ArticulationReducedSpace jointVelocity
        {
            get
            {
                TryGetNativeState(out ArticulationReducedSpace state);
                return state;
            }
        }

        /// <summary>The number of degrees of freedom of the joint.</summary>
        public int dofCount
        {
            get
            {
                TryGetNativeState(out ArticulationReducedSpace state);
                return state.dofCount;
            }
        }

        /// <summary>
        /// Creates the native articulation of the component. The native solver refuses a
        /// fixed joint, so the call fails for ArticulationJointType.FixedJoint.
        /// </summary>
        public bool Create()
        {
            return CreateNativeArticulation();
        }

        /// <summary>Pushes the limits and the drive of the component to the native articulation.</summary>
        public bool Configure()
        {
            IArticulationProvider? provider = ArticulationProvider.Provider;
            if (provider == null || !_hasNativeArticulation || !TryGetOwnerEntity(out ulong entity))
            {
                return false;
            }

            return provider.TryConfigureArticulation(entity, _xDrive);
        }

        /// <summary>Destroys the native articulation of the component.</summary>
        public bool DestroyArticulation()
        {
            IArticulationProvider? provider = ArticulationProvider.Provider;
            if (provider == null || !_hasNativeArticulation || !TryGetOwnerEntity(out ulong entity))
            {
                return false;
            }

            if (!provider.TryDestroyArticulation(entity))
            {
                return false;
            }

            _hasNativeArticulation = false;
            _nativeEntity = 0;
            return true;
        }

        /// <summary>
        /// Binds the native articulation of an owner to an articulation body component. The
        /// component reads the native articulation; it never creates one.
        /// </summary>
        internal static void BindNativeArticulation(GameObject owner)
        {
            if (owner == null)
            {
                return;
            }

            IArticulationProvider? provider = ArticulationProvider.Provider;
            ulong entity = owner.NativeEntityId;
            if (provider == null || entity == 0)
            {
                return;
            }

            if (!provider.TryGetArticulationState(entity, out ArticulationReducedSpace state) || state.dofCount <= 0)
            {
                return;
            }

            ArticulationBody? bound = owner.GetComponent<ArticulationBody>();
            if (bound != null)
            {
                bound.BindNativeEntity(entity);
                return;
            }

            ArticulationBody body = new ArticulationBody();
            body.BindNativeEntity(entity);
            owner.AttachComponent(body, typeof(ArticulationBody));
        }

        internal void BindNativeEntity(ulong entity)
        {
            _nativeEntity = entity;
            _hasNativeArticulation = true;
        }

        private bool TryGetOwnerEntity(out ulong entity)
        {
            if (IsDestroyed)
            {
                entity = 0;
                return false;
            }

            GameObject? owner = OwnerOrNull;
            if (owner != null && owner.IsDestroyed)
            {
                entity = 0;
                return false;
            }

            if (_nativeEntity != 0)
            {
                entity = _nativeEntity;
                return true;
            }

            if (owner == null)
            {
                entity = 0;
                return false;
            }

            entity = owner.NativeEntityId;
            return entity != 0;
        }

        private bool CreateNativeArticulation()
        {
            if (_jointType == ArticulationJointType.FixedJoint)
            {
                return false;
            }

            IArticulationProvider? provider = ArticulationProvider.Provider;
            if (provider == null || !TryGetOwnerEntity(out ulong entity))
            {
                return false;
            }

            if (!provider.TryCreateArticulation(
                entity,
                _jointType,
                _parentEntity,
                _anchorPosition,
                _anchorAxis,
                _xDrive))
            {
                return false;
            }

            _nativeEntity = entity;
            _hasNativeArticulation = true;
            return true;
        }

        private void ApplyStructuralChange()
        {
            if (!_hasNativeArticulation)
            {
                return;
            }

            if (_jointType == ArticulationJointType.FixedJoint)
            {
                DestroyArticulation();
                return;
            }

            if (CreateNativeArticulation())
            {
                return;
            }

            // The joint the native world still runs no longer matches the
            // description, so the component stops claiming it.
            DestroyArticulation();
            _hasNativeArticulation = false;
            _nativeEntity = 0;
        }

        private bool TryGetNativeState(out ArticulationReducedSpace state)
        {
            state = default;
            IArticulationProvider? provider = ArticulationProvider.Provider;
            if (provider == null || !_hasNativeArticulation || !TryGetOwnerEntity(out ulong entity))
            {
                return false;
            }

            return provider.TryGetArticulationState(entity, out state);
        }
    }
}
