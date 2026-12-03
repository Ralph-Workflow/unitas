using System;

namespace UnityEngine
{
    public enum AudioReverbPreset
    {
        Off = 0,
        Generic = 1,
        PaddedCell = 2,
        Room = 3,
        Bathroom = 4,
        Livingroom = 5,
        Stoneroom = 6,
        Auditorium = 7,
        Concerthall = 8,
        Cave = 9,
        Arena = 10,
        Hangar = 11,
        CarpetedHallway = 12,
        Hallway = 13,
        StoneCorridor = 14,
        Alley = 15,
        Forest = 16,
        City = 17,
        Mountains = 18,
        Quarry = 19,
        Plain = 20,
        ParkingLot = 21,
        SewerPipe = 22,
        Underwater = 23,
        Drugged = 24,
        Dizzy = 25,
        Psychotic = 26,
        User = 27
    }

    public sealed class AudioReverbFilter : Behaviour
    {
        private AudioReverbPreset _reverbPreset = AudioReverbPreset.Generic;
        private float _dryLevel;
        private float _room = -1000f;
        private float _roomHF = -100f;
        private float _roomLF;
        private float _decayTime = 1.49f;
        private float _decayHFRatio = 0.83f;
        private float _reflectionsLevel = -2602f;
        private float _reflectionsDelay = 0.007f;
        private float _reverbLevel = 200f;
        private float _reverbDelay = 0.011f;
        private float _diffusion = 100f;
        private float _density = 100f;
        private float _hfReference = 5000f;
        private float _lfReference = 250f;

        public AudioReverbPreset reverbPreset
        {
            get => _reverbPreset;
            set => _reverbPreset = value;
        }

        public float dryLevel
        {
            get => _dryLevel;
            set => _dryLevel = Math.Clamp(value, -10000f, 0f);
        }

        public float room
        {
            get => _room;
            set => _room = Math.Clamp(value, -10000f, 0f);
        }

        public float roomHF
        {
            get => _roomHF;
            set => _roomHF = Math.Clamp(value, -10000f, 0f);
        }

        public float roomLF
        {
            get => _roomLF;
            set => _roomLF = Math.Clamp(value, -10000f, 0f);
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

        public float reflectionsLevel
        {
            get => _reflectionsLevel;
            set => _reflectionsLevel = Math.Clamp(value, -10000f, 1000f);
        }

        public float reflectionsDelay
        {
            get => _reflectionsDelay;
            set => _reflectionsDelay = Math.Clamp(value, 0f, 0.3f);
        }

        public float reverbLevel
        {
            get => _reverbLevel;
            set => _reverbLevel = Math.Clamp(value, -10000f, 2000f);
        }

        public float reverbDelay
        {
            get => _reverbDelay;
            set => _reverbDelay = Math.Clamp(value, 0f, 0.1f);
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

        public float hfReference
        {
            get => _hfReference;
            set => _hfReference = Math.Clamp(value, 1000f, 20000f);
        }

        public float lfReference
        {
            get => _lfReference;
            set => _lfReference = Math.Clamp(value, 20f, 1000f);
        }

        internal override void OnEnabledChanged(bool isEnabled)
        {
        }
    }
}
