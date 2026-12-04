using System;

namespace UnityEngine
{
    /// <summary>The contact a wheel makes with the ground.</summary>
    public struct WheelHit
    {
        public Vector3 point;
        public Vector3 normal;
        public Vector3 forwardDir;
        public Vector3 sidewaysDir;
        public float forwardSlip;
        public float sidewaysSlip;
    }

    /// <summary>The state a wheel reports after a simulation step.</summary>
    public struct WheelState
    {
        public bool isGrounded;
        public float compression;
        public float rpm;
        public float forwardSlip;
        public float sidewaysSlip;
    }

    /// <summary>The friction curve a wheel authors for one direction of the tire.</summary>
    public struct WheelFrictionCurve
    {
        public float extremumSlip;
        public float extremumValue;
        public float asymptoteSlip;
        public float asymptoteValue;
        public float stiffness;
    }
    /// <summary>The authored parameters of one wheel of a vehicle.</summary>
    public struct WheelSpec
    {
        public float radius;
        public float mass;
        public float damping;
        public float suspensionDistance;
        public float spring;
        public float damper;
        public float targetPosition;
        public float motorTorque;
        public float brakeTorque;
        public float steerAngle;
        public WheelFrictionCurve forwardFriction;
        public WheelFrictionCurve sidewaysFriction;
        public Vector3 center;
    }

    /// <summary>The native wheel operations a WheelCollider drives.</summary>
    public interface IWheelProvider
    {
        bool TryAppendWheel(ulong vehicleEntity, float vehicleMass, WheelSpec spec, out int index);

        bool TryConfigureWheel(ulong vehicleEntity, int index, WheelSpec spec);

        bool TryReadWheelDesc(ulong vehicleEntity, int index, out WheelSpec desc);

        bool TryReadWheelState(ulong vehicleEntity, int index, out WheelState state);

        bool TryReadWheelHit(ulong vehicleEntity, int index, out WheelHit hit);

        bool TryReadWheelPose(ulong vehicleEntity, int index, out Vector3 position, out Quaternion rotation);

        bool TryReadWheelCount(ulong vehicleEntity, out int count);

        bool TryAttachWheel(ulong entity, WheelCollider component);
    }

    /// <summary>The native wheel operations, supplied by the running host.</summary>
    public static class WheelProvider
    {
        public static IWheelProvider? Provider => RuntimeObjectProvider.Current as IWheelProvider;
    }

    /// <summary>
    /// A wheel of a vehicle. The managed component holds the authored parameters and
    /// reads its configuration, its state and its pose from the native wheel it is
    /// bound to.
    /// </summary>
    public sealed class WheelCollider : Component
    {
        private WheelSpec _spec = new WheelSpec
        {
            radius = 0.35f,
            mass = 20f,
            damping = 0.2f,
            suspensionDistance = 0.3f,
            spring = 35000f,
            damper = 4500f,
            targetPosition = 0.5f,
        };
        private ulong _vehicleEntity;
        private int _wheelIndex = -1;

        public float radius
        {
            get => LiveSpec().radius;
            set
            {
                _spec.radius = value;
                PushConfiguration();
            }
        }

        public float mass
        {
            get => LiveSpec().mass;
            set
            {
                _spec.mass = value;
                PushConfiguration();
            }
        }

        /// <summary>
        /// The drag of the wheel. The native wheel does not carry it, so the component
        /// keeps the authored value.
        /// </summary>
        public float damping
        {
            get => _spec.damping;
            set => _spec.damping = value;
        }

        public float suspensionDistance
        {
            get => LiveSpec().suspensionDistance;
            set
            {
                _spec.suspensionDistance = value;
                PushConfiguration();
            }
        }

        public float spring
        {
            get => LiveSpec().spring;
            set
            {
                _spec.spring = value;
                PushConfiguration();
            }
        }

        public float damper
        {
            get => LiveSpec().damper;
            set
            {
                _spec.damper = value;
                PushConfiguration();
            }
        }

        public float targetPosition
        {
            get => LiveSpec().targetPosition;
            set
            {
                _spec.targetPosition = value;
                PushConfiguration();
            }
        }

        /// <summary>
        /// The place of the wheel in its vehicle. The native wheel binds its place
        /// when the wheel joins the vehicle, so the component keeps the authored one.
        /// </summary>
        public Vector3 center
        {
            get => _spec.center;
            set => _spec.center = value;
        }

        public float motorTorque
        {
            get => LiveSpec().motorTorque;
            set
            {
                _spec.motorTorque = value;
                PushConfiguration();
            }
        }

        public float brakeTorque
        {
            get => LiveSpec().brakeTorque;
            set
            {
                _spec.brakeTorque = value;
                PushConfiguration();
            }
        }

        public float steerAngle
        {
            get => LiveSpec().steerAngle;
            set
            {
                _spec.steerAngle = value;
                PushConfiguration();
            }
        }
        /// <summary>The friction curve of the tire in the direction of the drive.</summary>
        public WheelFrictionCurve forwardFriction => LiveSpec().forwardFriction;
        /// <summary>The friction curve of the tire in the direction of the side.</summary>
        public WheelFrictionCurve sidewaysFriction => LiveSpec().sidewaysFriction;

        public bool isGrounded
        {
            get
            {
                return TryReadState(out WheelState state) && state.isGrounded;
            }
        }

        public float rpm
        {
            get
            {
                return TryReadState(out WheelState state) ? state.rpm : 0f;
            }
        }

        /// <summary>Reads the world pose of the wheel.</summary>
        public void GetWorldPose(out Vector3 position, out Quaternion rotation)
        {
            position = Vector3.zero;
            rotation = Quaternion.identity;
            IWheelProvider? provider = WheelProvider.Provider;
            if (_vehicleEntity == 0 || _wheelIndex < 0 || provider == null)
            {
                return;
            }

            provider.TryReadWheelPose(_vehicleEntity, _wheelIndex, out position, out rotation);
        }

        /// <summary>Reads the contact the wheel makes with the ground.</summary>
        public bool GetGroundHit(out WheelHit hit)
        {
            hit = default;
            if (!TryReadState(out WheelState state) || !state.isGrounded)
            {
                return false;
            }

            IWheelProvider? provider = WheelProvider.Provider;
            if (_vehicleEntity == 0 || _wheelIndex < 0 || provider == null)
            {
                return false;
            }

            if (!provider.TryReadWheelHit(_vehicleEntity, _wheelIndex, out hit))
            {
                return false;
            }

            hit.forwardSlip = state.forwardSlip;
            hit.sidewaysSlip = state.sidewaysSlip;
            return true;
        }

        internal WheelSpec Spec => _spec;

        internal void ApplySpec(WheelSpec spec)
        {
            _spec = spec;
        }

        /// <summary>Binds the component to the wheel of a native vehicle.</summary>
        internal void BindWheel(ulong vehicleEntity, int wheelIndex)
        {
            _vehicleEntity = vehicleEntity;
            _wheelIndex = wheelIndex;
        }

        internal ulong VehicleEntity => _vehicleEntity;

        internal int WheelIndex => _wheelIndex;

        /// <summary>The description the native wheel holds, or the authored one.</summary>
        private WheelSpec LiveSpec()
        {
            if (!TryReadDesc(out WheelSpec desc))
            {
                return _spec;
            }

            desc.damping = _spec.damping;
            desc.center = _spec.center;
            return desc;
        }

        private bool TryReadDesc(out WheelSpec desc)
        {
            desc = default;
            IWheelProvider? provider = WheelProvider.Provider;
            if (_vehicleEntity == 0 || _wheelIndex < 0 || provider == null)
            {
                return false;
            }

            return provider.TryReadWheelDesc(_vehicleEntity, _wheelIndex, out desc);
        }

        private bool TryReadState(out WheelState state)
        {
            state = default;
            IWheelProvider? provider = WheelProvider.Provider;
            if (_vehicleEntity == 0 || _wheelIndex < 0 || provider == null)
            {
                return false;
            }

            return provider.TryReadWheelState(_vehicleEntity, _wheelIndex, out state);
        }

        private void PushConfiguration()
        {
            IWheelProvider? provider = WheelProvider.Provider;
            if (_vehicleEntity == 0 || _wheelIndex < 0 || provider == null)
            {
                return;
            }

            if (provider.TryConfigureWheel(_vehicleEntity, _wheelIndex, _spec))
            {
                return;
            }

            // The native wheel rejected the description, so the component keeps the
            // description the native wheel holds.
            if (provider.TryReadWheelDesc(_vehicleEntity, _wheelIndex, out WheelSpec desc))
            {
                desc.damping = _spec.damping;
                desc.center = _spec.center;
                _spec = desc;
            }
        }
    }
}
