namespace UnityEngine.Audio
{
    /// <summary>
    /// A snapshot of a loaded mixer graph. Mirrors Unity 2022.3's
    /// UnityEngine.Audio.AudioMixerSnapshot.
    /// </summary>
    public sealed class AudioMixerSnapshot
    {
        /// <summary>Name of the snapshot.</summary>
        public string name { get; }

        /// <summary>The mixer this snapshot belongs to.</summary>
        public AudioMixer audioMixer { get; }

        internal AudioMixerSnapshot(AudioMixer audioMixer, string name)
        {
            this.audioMixer = audioMixer;
            this.name = name;
        }

        /// <summary>Schedules a transition to this snapshot.</summary>
        public void TransitionTo(float timeToReach)
        {
            audioMixer.TransitionToSnapshot(name, timeToReach);
        }
    }
}
