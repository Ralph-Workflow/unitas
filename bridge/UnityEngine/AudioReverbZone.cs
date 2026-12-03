using System;

namespace UnityEngine
{
    public sealed class AudioReverbZone : Behaviour
    {
        private float _minDistance = 10f;
        private float _maxDistance = 15f;
        private AudioReverbPreset _reverbPreset = AudioReverbPreset.Generic;
        private int _room = -1000;
        private int _roomHF = -100;
        private int _roomLF;
        private float _decayTime = 1.49f;
        private float _decayHFRatio = 0.83f;
        private int _reflections = -2602;
        private float _reflectionsDelay = 0.007f;
        private int _reverb = 200;
        private float _reverbDelay = 0.011f;
        private float _hfReference = 5000f;
        private float _lfReference = 250f;
        private float _roomRolloffFactor;
        private float _diffusion = 100f;
        private float _density = 100f;

        public float minDistance
        {
            get => _minDistance;
            set => _minDistance = Math.Max(0f, value);
        }

        public float maxDistance
        {
            get => _maxDistance;
            set => _maxDistance = Math.Max(_minDistance, value);
        }

        public AudioReverbPreset reverbPreset
        {
            get => _reverbPreset;
            set => _reverbPreset = value;
        }

        public int room
        {
            get => _room;
            set => _room = Math.Clamp(value, -10000, 0);
        }

        public int roomHF
        {
            get => _roomHF;
            set => _roomHF = Math.Clamp(value, -10000, 0);
        }

        public int roomLF
        {
            get => _roomLF;
            set => _roomLF = Math.Clamp(value, -10000, 0);
        }

        public float decayTime
        {
            get => _decayTime;
            set => _decayTime = Math.Clamp(value, 0.1f, 20f);
        }

        public float decayHFRatio
        {
            get => _decayHFRatio;
            set => _decayHFRatio = Math.Clamp(value, 0.1f, 2f);
        }

        public int reflections
        {
            get => _reflections;
            set => _reflections = Math.Clamp(value, -10000, 1000);
        }

        public float reflectionsDelay
        {
            get => _reflectionsDelay;
            set => _reflectionsDelay = Math.Clamp(value, 0f, 0.3f);
        }

        public int reverb
        {
            get => _reverb;
            set => _reverb = Math.Clamp(value, -10000, 2000);
        }

        public float reverbDelay
        {
            get => _reverbDelay;
            set => _reverbDelay = Math.Clamp(value, 0f, 0.1f);
        }

        public float HFReference
        {
            get => _hfReference;
            set => _hfReference = Math.Clamp(value, 1000f, 20000f);
        }

        public float LFReference
        {
            get => _lfReference;
            set => _lfReference = Math.Clamp(value, 20f, 1000f);
        }

        public float roomRolloffFactor
        {
            get => _roomRolloffFactor;
            set => _roomRolloffFactor = Math.Clamp(value, 0f, 10f);
        }

        public float diffusion
        {
            get => _diffusion;
            set => _diffusion = Math.Clamp(value, 0f, 100f);
        }

        public float density
        {
            get => _density;
            set => _density = Math.Clamp(value, 0f, 100f);
        }

        internal override void OnEnabledChanged(bool isEnabled)
        {
        }
    }
}
