using System;
namespace UnityEngine
{
    public sealed class AudioChorusFilter : Behaviour
    {
        private float _delay = 20f;
        private float _depth = 0.5f;
        private float _rate = 1f;
        private float _feedback;
        private float _dryLevel = 1f;
        private float _wetLevel = 1f;
        public float delay
        {
            get => _delay;
            set
            {
                _delay = Math.Clamp(value, 0f, 500f);
                ApplyFilter();
            }
        }
        public float depth
        {
            get => _depth;
            set
            {
                _depth = Math.Clamp(value, 0f, 1f);
                ApplyFilter();
            }
        }
        public float rate
        {
            get => _rate;
            set
            {
                _rate = Math.Clamp(value, 0f, 10f);
                ApplyFilter();
            }
        }
        public float feedback
        {
            get => _feedback;
            set
            {
                _feedback = Math.Clamp(value, 0f, 1f);
                ApplyFilter();
            }
        }
        public float dryLevel
        {
            get => _dryLevel;
            set
            {
                _dryLevel = Math.Clamp(value, 0f, 1f);
                ApplyFilter();
            }
        }
        public float wetLevel
        {
            get => _wetLevel;
            set
            {
                _wetLevel = Math.Clamp(value, 0f, 1f);
                ApplyFilter();
            }
        }
        internal override void OnEnabledChanged(bool isEnabled)
        {
            ApplyFilter();
        }
        internal void ApplyFilter()
        {
            IAudioProvider? provider = AudioSource.Provider;
            if (provider == null)
            {
                return;
            }
            ulong entityId = AudioFilterBinding.ResolveEntityId(this);
            if (entityId == 0UL)
            {
                return;
            }
            provider.SetChorusFilter(
                entityId,
                enabled,
                _delay,
                _depth,
                _rate,
                _feedback,
                _dryLevel,
                _wetLevel);
        }
    }
}
