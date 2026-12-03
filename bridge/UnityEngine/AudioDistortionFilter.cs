using System;

namespace UnityEngine
{
    public sealed class AudioDistortionFilter : Behaviour
    {
        private float _distortionLevel = 0.5f;

        public float distortionLevel
        {
            get => _distortionLevel;
            set => _distortionLevel = Math.Clamp(value, 0f, 1f);
        }

        internal override void OnEnabledChanged(bool isEnabled)
        {
        }
    }
}
