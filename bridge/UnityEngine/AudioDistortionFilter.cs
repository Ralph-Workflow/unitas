using System;
namespace UnityEngine
{
    public sealed class AudioDistortionFilter : Behaviour
    {
        private float _distortionLevel;
        public float distortionLevel
        {
            get => _distortionLevel;
            set
            {
                _distortionLevel = Math.Clamp(value, 0f, 1f);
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
            provider.SetDistortionFilter(entityId, enabled, _distortionLevel);
        }
    }
}
