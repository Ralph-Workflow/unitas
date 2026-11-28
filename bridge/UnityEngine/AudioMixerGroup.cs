namespace UnityEngine.Audio
{
    /// <summary>
    /// A group of a loaded mixer graph. Mirrors Unity 2022.3's
    /// UnityEngine.Audio.AudioMixerGroup.
    /// </summary>
    public sealed class AudioMixerGroup
    {
        /// <summary>Name of the group.</summary>
        public string name { get; }

        /// <summary>Path of the group inside the mixer graph, used for routing.</summary>
        public string path { get; }

        /// <summary>The mixer this group belongs to.</summary>
        public AudioMixer audioMixer { get; }

        internal AudioMixerGroup(AudioMixer audioMixer, string path)
        {
            this.audioMixer = audioMixer;
            this.path = path;
            int separator = path.LastIndexOf('/');
            name = separator >= 0 ? path.Substring(separator + 1) : path;
        }
    }
}
