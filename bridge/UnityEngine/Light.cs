using System;

namespace UnityEngine
{
    public enum LightType
    {
        Directional,
        Point,
        Spot,
        Area
    }

    public sealed class Light : Behaviour
    {
        private const float DefaultRange = 10f;
        private const float DefaultSpotAngle = 30f;
        private const float DefaultInnerSpotAngle = 21.80208f;

        private LightType _type = LightType.Directional;
        private Color _color = Color.white;
        private float _intensity = 1f;
        private Vector3 _direction = new Vector3(0f, 1f, 0f);
        private float _range = DefaultRange;
        private float _spotAngle = DefaultSpotAngle;
        private float _innerSpotAngle = DefaultInnerSpotAngle;
        private ulong _nativeLightHandle;

        public static IRenderProvider? Provider { get; set; }

        public LightType type
        {
            get => _type;
            set
            {
                if (value == LightType.Area)
                {
                    throw new NotSupportedException("Area lights are not supported by the unitas renderer (unsupported type: " + value + ").");
                }

                _type = value;
                PushSettings();
            }
        }

        /// The light range in world units; point and spot lights fade out at it.
        public float range
        {
            get => _range;
            set
            {
                if (value < 0f)
                {
                    throw new ArgumentOutOfRangeException(nameof(range), value, "Light range must not be negative.");
                }

                _range = value;
                PushSettings();
            }
        }

        /// The outer cone angle of a spot light, in degrees.
        public float spotAngle
        {
            get => _spotAngle;
            set
            {
                if (value < 0f || value > 180f)
                {
                    throw new ArgumentOutOfRangeException(nameof(spotAngle), value, "Light spot angle must be between 0 and 180 degrees.");
                }

                _spotAngle = value;
                PushSettings();
            }
        }

        /// The inner cone angle of a spot light, in degrees.
        public float innerSpotAngle
        {
            get => _innerSpotAngle;
            set
            {
                if (value < 0f || value > 180f)
                {
                    throw new ArgumentOutOfRangeException(nameof(innerSpotAngle), value, "Light inner spot angle must be between 0 and 180 degrees.");
                }

                _innerSpotAngle = value;
                PushSettings();
            }
        }

        public Color color
        {
            get => _color;
            set
            {
                _color = value;
                PushSettings();
            }
        }

        public float intensity
        {
            get => _intensity;
            set
            {
                _intensity = value;
                PushSettings();
            }
        }

        public Vector3 direction
        {
            get => _direction;
            set
            {
                _direction = value;
                PushSettings();
            }
        }

        internal ulong NativeLightHandle => EnsureNativeLight();

        private void PushSettings()
        {
            IRenderProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            ulong lightHandle = EnsureNativeLight();
            if (lightHandle == 0UL)
            {
                return;
            }

            provider.UpdateLight(lightHandle, _type, _direction, _color, _intensity, _range, _spotAngle, _innerSpotAngle);
        }

        private ulong EnsureNativeLight()
        {
            if (_nativeLightHandle != 0UL)
            {
                return _nativeLightHandle;
            }

            IRenderProvider? provider = Provider;
            if (provider == null)
            {
                return 0UL;
            }

            GameObject? owner = gameObject;
            ulong entityId = owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
            _nativeLightHandle = provider.CreateLight(entityId);
            if (_nativeLightHandle != 0UL)
            {
                PushSettings();
            }

            return _nativeLightHandle;
        }
    }
}
