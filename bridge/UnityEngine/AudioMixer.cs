using System;
using System.Collections.Generic;
using System.IO;

namespace UnityEngine.Audio
{
    /// <summary>
    /// Native mixer operations the C# surface needs. The bridge host implements
    /// this over the pinned runtime ABI; tests may install their own.
    /// </summary>
    public interface IAudioMixerProvider
    {
        bool LoadMixer(string path);

        bool TransitionToSnapshot(string name, float seconds);

        bool SetMixerFloat(string name, float value);

        bool GetMixerFloat(string name, out float value);

        bool SetOutputGroup(ulong entityId, string groupPath);

        /// <summary>Group paths the mixer at <paramref name="path"/> exposes (may be empty).</summary>
        string[] GetMixerGroups(string path);

        /// <summary>Snapshot names the mixer at <paramref name="path"/> exposes (may be empty).</summary>
        string[] GetMixerSnapshots(string path);
    }

    /// <summary>
    /// A loaded audio mixer graph. Mirrors Unity 2022.3's
    /// UnityEngine.Audio.AudioMixer: parameters and snapshots are addressed by
    /// name, unknown names are reported instead of throwing.
    /// </summary>
    public sealed class AudioMixer
    {
        private static IAudioMixerProvider? _provider;

        private readonly string[] _groups;
        private readonly string[] _snapshots;

        /// <summary>
        /// Provider used by every mixer. When unset the mixer falls back to the
        /// host that published itself as the audio provider.
        /// </summary>
        public static IAudioMixerProvider? Provider
        {
            get => _provider ?? (AudioSource.Provider as IAudioMixerProvider);
            set => _provider = value;
        }

        public string name { get; }

        /// <summary>Path of the mixer asset this graph was loaded from.</summary>
        public string path { get; }

        private AudioMixer(string path, string[] groups, string[] snapshots)
        {
            this.path = path;
            name = Path.GetFileNameWithoutExtension(path);
            _groups = groups ?? Array.Empty<string>();
            _snapshots = snapshots ?? Array.Empty<string>();
        }

        /// <summary>
        /// Loads a mixer asset and returns the graph it describes, or null when
        /// the mixer could not be loaded.
        /// </summary>
        public static AudioMixer? Load(string path)
        {
            IAudioMixerProvider? provider = Provider;
            if (provider == null || string.IsNullOrEmpty(path))
            {
                return null;
            }

            if (!provider.LoadMixer(path))
            {
                return null;
            }

            return new AudioMixer(path, provider.GetMixerGroups(path), provider.GetMixerSnapshots(path));
        }

        /// <summary>Returns the snapshot with the given name, or null when the mixer has none.</summary>
        public AudioMixerSnapshot? FindSnapshot(string snapshotName)
        {
            if (string.IsNullOrEmpty(snapshotName))
            {
                return null;
            }

            foreach (string snapshot in _snapshots)
            {
                if (string.Equals(snapshot, snapshotName, StringComparison.OrdinalIgnoreCase))
                {
                    return new AudioMixerSnapshot(this, snapshot);
                }
            }

            return null;
        }

        /// <summary>
        /// Schedules a transition to the named snapshot. An unknown snapshot is
        /// reported, never thrown.
        /// </summary>
        public void TransitionToSnapshot(string snapshotName, float timeToReach)
        {
            if (string.IsNullOrEmpty(snapshotName))
            {
                return;
            }

            IAudioMixerProvider? provider = Provider;
            if (provider == null)
            {
                Debug.LogError($"Cannot transition to snapshot '{snapshotName}': no audio mixer is loaded.");
                return;
            }

            if (!provider.TransitionToSnapshot(snapshotName, timeToReach))
            {
                Debug.LogError($"Cannot transition to snapshot '{snapshotName}': the mixer has no such snapshot.");
            }
        }

        /// <summary>Sets an exposed parameter; false when the mixer has no such parameter.</summary>
        public bool SetFloat(string parameterName, float value)
        {
            IAudioMixerProvider? provider = Provider;
            if (provider == null || string.IsNullOrEmpty(parameterName))
            {
                return false;
            }

            return provider.SetMixerFloat(parameterName, value);
        }

        /// <summary>
        /// Reads an exposed parameter; false when the mixer has no such
        /// parameter, in which case the value is left at its default.
        /// </summary>
        public bool GetFloat(string parameterName, out float value)
        {
            float result = 0f;
            IAudioMixerProvider? provider = Provider;
            bool found = provider != null
                && !string.IsNullOrEmpty(parameterName)
                && provider.GetMixerFloat(parameterName, out result);
            value = result;
            return found;
        }

        /// <summary>Returns the groups whose name matches, empty when nothing matches.</summary>
        public AudioMixerGroup[] FindMatchingGroups(string groupName)
        {
            List<AudioMixerGroup> matches = new List<AudioMixerGroup>();
            if (string.IsNullOrEmpty(groupName))
            {
                return matches.ToArray();
            }

            foreach (string group in _groups)
            {
                if (group.Contains(groupName, StringComparison.OrdinalIgnoreCase))
                {
                    matches.Add(new AudioMixerGroup(this, group));
                }
            }

            return matches.ToArray();
        }
    }
}
