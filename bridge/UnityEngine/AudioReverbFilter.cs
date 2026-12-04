using System;
namespace UnityEngine
{
    public sealed class AudioReverbFilter : Behaviour
    {
        private float _roomSize = 0.5f;
        private float _damping = 0.5f;
        private float _wetLevel = 1f;
        private float _dryLevel = 1f;
        public float roomSize
        {
            get => _roomSize;
            set
            {
                _roomSize = Math.Clamp(value, 0f, 1f);
                ApplyFilter();
            }
        }
        public float damping
        {
            get => _damping;
            set
            {
                _damping = Math.Clamp(value, 0f, 1f);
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
        public float dryLevel
        {
            get => _dryLevel;
            set
            {
                _dryLevel = Math.Clamp(value, 0f, 1f);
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
            provider.SetReverbFilter(entityId, enabled, _roomSize, _damping, _wetLevel, _dryLevel);
        }
    }
}
