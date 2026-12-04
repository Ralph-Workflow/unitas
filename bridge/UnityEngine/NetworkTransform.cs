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
        private Vector3 _authoritativePosition;
        private Quaternion _authoritativeRotation;
        private Vector3 _interpolatedPosition;
        private Quaternion _interpolatedRotation;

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
                return;
            }

            _authoritativePosition = position;
            _interpolatedPosition = position;
        }

        public void SetAuthoritativeRotation(Quaternion rotation)
        {
            if (!HasAuthority)
            {
                return;
            }

            _authoritativeRotation = rotation;
            _interpolatedRotation = rotation;
        }

        public override void OnNetworkSpawn()
        {
            _interpolatedPosition = _authoritativePosition;
            _interpolatedRotation = _authoritativeRotation;
        }

        public override void Update()
        {
            base.Update();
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
    }
}
