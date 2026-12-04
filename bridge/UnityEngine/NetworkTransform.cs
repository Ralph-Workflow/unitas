using System;
using UnityEngine;

namespace Unity.Netcode
{
    public enum NetworkTransformAuthority
    {
        Server = 0,
        Owner = 1,
    }

    public class NetworkTransform : NetworkBehaviour
    {
        private readonly NetworkVariable<Vector3> _positionVariable = new NetworkVariable<Vector3>(Vector3.zero);
        private readonly NetworkVariable<Quaternion> _rotationVariable = new NetworkVariable<Quaternion>(Quaternion.identity);
        private Vector3 _authoritativePosition;
        private Quaternion _authoritativeRotation = Quaternion.identity;
        private Vector3 _interpolatedPosition;
        private Quaternion _interpolatedRotation;
        private bool _variablesAttached;

        public NetworkTransformAuthority Authority { get; set; } = NetworkTransformAuthority.Server;

        public bool Interpolate { get; set; } = true;

        public float InterpolationSpeed { get; set; } = 10.0f;

        public Vector3 AuthoritativePosition => _authoritativePosition;

        public Quaternion AuthoritativeRotation => _authoritativeRotation;

        public Vector3 Position => _interpolatedPosition;

        public Quaternion Rotation => _interpolatedRotation;

        public bool HasAuthority => Authority == NetworkTransformAuthority.Server
            ? NetworkObject?.Manager?.IsServer ?? false
            : IsOwner;

        public void SetAuthoritativePosition(Vector3 position)
        {
            if (!HasAuthority)
            {
                ReportRefusedWrite("position");
                return;
            }

            _authoritativePosition = position;
            _interpolatedPosition = position;
            if (!AttachVariables())
            {
                return;
            }

            ApplyWritePermission();
            _positionVariable.Value = position;
        }

        public void SetAuthoritativeRotation(Quaternion rotation)
        {
            if (!HasAuthority)
            {
                ReportRefusedWrite("rotation");
                return;
            }

            _authoritativeRotation = rotation;
            _interpolatedRotation = rotation;
            if (!AttachVariables())
            {
                return;
            }

            ApplyWritePermission();
            _rotationVariable.Value = rotation;
        }

        public override void OnNetworkSpawn()
        {
            AttachVariables();
            _interpolatedPosition = _authoritativePosition;
            _interpolatedRotation = _authoritativeRotation;
        }

        public override void Update()
        {
            base.Update();
            AttachVariables();
            if (!Interpolate)
            {
                _interpolatedPosition = _authoritativePosition;
                _interpolatedRotation = _authoritativeRotation;
                return;
            }

            float step = InterpolationSpeed * Time.deltaTime;
            if (step <= 0.0f)
            {
                step = 1.0f;
            }

            _interpolatedPosition = Vector3.Lerp(_interpolatedPosition, _authoritativePosition, step);
            _interpolatedRotation = Quaternion.Slerp(_interpolatedRotation, _authoritativeRotation, step);
        }

        /// <summary>
        /// Attaches the replicated position and rotation to the network object once.
        /// The behaviour may be attached before or after the object spawns.
        /// </summary>
        private bool AttachVariables()
        {
            if (_variablesAttached)
            {
                return true;
            }

            NetworkObject? owner = NetworkObject;
            if (owner == null)
            {
                return false;
            }

            owner.Attach(_positionVariable);
            owner.Attach(_rotationVariable);
            _positionVariable.OnValueChanged = OnPositionChanged;
            _rotationVariable.OnValueChanged = OnRotationChanged;
            _variablesAttached = true;
            ApplyWritePermission();
            if (HasAuthority)
            {
                _positionVariable.Value = _authoritativePosition;
                _rotationVariable.Value = _authoritativeRotation;
            }

            return true;
        }

        private void OnPositionChanged(Vector3 previous, Vector3 current)
        {
            _authoritativePosition = current;
        }

        private void OnRotationChanged(Quaternion previous, Quaternion current)
        {
            _authoritativeRotation = current;
        }

        private void ApplyWritePermission()
        {
            NetworkVariableWritePermission permission = Authority == NetworkTransformAuthority.Server
                ? NetworkVariableWritePermission.Server
                : NetworkVariableWritePermission.Owner;
            _positionVariable.WritePermission = permission;
            _rotationVariable.WritePermission = permission;
        }

        private void ReportRefusedWrite(string axis)
        {
            NetworkObject? owner = NetworkObject;
            INetworkProvider? provider = owner?.Manager?.ActiveProvider;
            if (provider == null || !provider.IsDevelopmentBuild)
            {
                return;
            }

            Debug.LogWarning(
                "The network object "
                + (owner?.NetworkObjectId ?? 0UL).ToString(System.Globalization.CultureInfo.InvariantCulture)
                + " refused the " + axis
                + " write: this participant does not hold the authority of the transform.");
        }
    }
}
