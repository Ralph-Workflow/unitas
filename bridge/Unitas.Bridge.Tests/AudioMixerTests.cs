using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;
using UnityEngine.Audio;

namespace Unitas.Bridge.Tests
{
    public static class AudioMixerTests
    {
        private sealed class FakeMixerProvider : IAudioMixerProvider
        {
            public readonly Dictionary<string, float> Parameters = new Dictionary<string, float>();

            public readonly List<string> Transitions = new List<string>();

            public readonly List<string> Routings = new List<string>();

            public string[] Groups = { "Master", "Master/Sfx", "Master/Music" };

            public string[] Snapshots = { "Default", "Paused" };

            public bool LoadMixer(string path)
            {
                return true;
            }

            public bool TransitionToSnapshot(string name, float seconds)
            {
                foreach (string snapshot in Snapshots)
                {
                    if (string.Equals(snapshot, name, StringComparison.OrdinalIgnoreCase))
                    {
                        Transitions.Add(name + "@" + seconds);
                        return true;
                    }
                }
                return false;
            }

            public bool SetMixerFloat(string name, float value)
            {
                if (!Parameters.ContainsKey(name))
                {
                    return false;
                }
                Parameters[name] = value;
                return true;
            }

            public bool GetMixerFloat(string name, out float value)
            {
                if (Parameters.TryGetValue(name, out float stored))
                {
                    value = stored;
                    return true;
                }
                value = 0f;
                return false;
            }

            public bool SetOutputGroup(ulong entityId, string groupPath)
            {
                Routings.Add(entityId + ":" + groupPath);
                return true;
            }

            public string[] GetMixerGroups(string path)
            {
                return Groups;
            }

            public string[] GetMixerSnapshots(string path)
            {
                return Snapshots;
            }
        }

        public static void Run()
        {
            TestWithoutProviderTheSurfaceIsInert();
            TestMixerLoadAndParameterRoundTrip();
            TestSnapshotLookupAndTransition();
            TestFindMatchingGroups();
            TestAudioSourceOutputMixerGroup();
        }

        private static void TestWithoutProviderTheSurfaceIsInert()
        {
            IAudioMixerProvider? savedProvider = AudioMixer.Provider;
            AudioMixer.Provider = null;
            try
            {
                Check.That("mixer load without provider returns null", AudioMixer.Load("Master.mixer") == null);
            }
            finally
            {
                AudioMixer.Provider = savedProvider;
            }
        }

        private static void TestMixerLoadAndParameterRoundTrip()
        {
            FakeMixerProvider provider = new FakeMixerProvider();
            provider.Parameters["MusicVolume"] = 0.25f;
            IAudioMixerProvider? savedProvider = AudioMixer.Provider;
            AudioMixer.Provider = provider;
            try
            {
                AudioMixer? mixer = AudioMixer.Load("Assets/Audio/Master.mixer");
                Check.That("mixer load returns a mixer", mixer != null);
                if (mixer == null)
                {
                    return;
                }

                Check.Equal("mixer name is the asset file name", "Master", mixer.name);
                Check.That("set float on an exposed parameter succeeds", mixer.SetFloat("MusicVolume", 0.5f));
                Check.That("set float on an unknown parameter fails", !mixer.SetFloat("Unknown", 0.5f));
                Check.That("get float on an exposed parameter succeeds", mixer.GetFloat("MusicVolume", out float value));
                Check.Equal("get float returns the parameter value", 0.5f, value);
                Check.That("get float on an unknown parameter fails", !mixer.GetFloat("Unknown", out float missing));
                Check.Equal("get float on an unknown parameter leaves the value at its default", 0f, missing);
            }
            finally
            {
                AudioMixer.Provider = savedProvider;
            }
        }

        private static void TestSnapshotLookupAndTransition()
        {
            FakeMixerProvider provider = new FakeMixerProvider();
            IAudioMixerProvider? savedProvider = AudioMixer.Provider;
            AudioMixer.Provider = provider;
            try
            {
                AudioMixer? mixer = AudioMixer.Load("Assets/Audio/Master.mixer");
                Check.That("mixer load returns a mixer", mixer != null);
                if (mixer == null)
                {
                    return;
                }

                Check.That("find snapshot returns the snapshot", mixer.FindSnapshot("Paused") != null);
                Check.That("find snapshot is case insensitive", mixer.FindSnapshot("paused") != null);
                Check.That("find snapshot of an unknown name returns null", mixer.FindSnapshot("Missing") == null);

                AudioMixerSnapshot? snapshot = mixer.FindSnapshot("Paused");
                Check.That("snapshot belongs to the mixer", snapshot != null && ReferenceEquals(snapshot.audioMixer, mixer));
                snapshot?.TransitionTo(0.25f);
                Check.Equal("snapshot transition reaches the mixer", 1, provider.Transitions.Count);
                Check.Equal("snapshot transition carries the snapshot name", "Paused@0.25", provider.Transitions.Count > 0 ? provider.Transitions[0] : string.Empty);

                // An unknown snapshot is reported, not thrown.
                mixer.TransitionToSnapshot("Missing", 1f);
                Check.Equal("an unknown snapshot does not transition", 1, provider.Transitions.Count);
            }
            finally
            {
                AudioMixer.Provider = savedProvider;
            }
        }

        private static void TestFindMatchingGroups()
        {
            FakeMixerProvider provider = new FakeMixerProvider();
            IAudioMixerProvider? savedProvider = AudioMixer.Provider;
            AudioMixer.Provider = provider;
            try
            {
                AudioMixer? mixer = AudioMixer.Load("Assets/Audio/Master.mixer");
                Check.That("mixer load returns a mixer", mixer != null);
                if (mixer == null)
                {
                    return;
                }

                AudioMixerGroup[] matches = mixer.FindMatchingGroups("Sfx");
                Check.Equal("find matching groups returns the matching group", 1, matches.Length);
                Check.Equal("the matching group carries its name", "Sfx", matches.Length > 0 ? matches[0].name : string.Empty);
                Check.Equal("the matching group carries its path", "Master/Sfx", matches.Length > 0 ? matches[0].path : string.Empty);
                Check.Equal("find matching groups returns nothing when nothing matches", 0, mixer.FindMatchingGroups("Missing").Length);
            }
            finally
            {
                AudioMixer.Provider = savedProvider;
            }
        }

        private static void TestAudioSourceOutputMixerGroup()
        {
            FakeMixerProvider provider = new FakeMixerProvider();
            IAudioMixerProvider? savedProvider = AudioMixer.Provider;
            AudioMixer.Provider = provider;
            try
            {
                AudioMixer? mixer = AudioMixer.Load("Assets/Audio/Master.mixer");
                Check.That("mixer load returns a mixer", mixer != null);
                if (mixer == null)
                {
                    return;
                }

                AudioSource source = new AudioSource();
                Check.That("a source has no output group by default", source.outputAudioMixerGroup == null);

                AudioMixerGroup? group = mixer.FindMatchingGroups("Sfx").FirstOrDefault();
                Check.That("the mixer exposes the sfx group", group != null);
                source.outputAudioMixerGroup = group;
                Check.That("the source keeps the assigned group", ReferenceEquals(source.outputAudioMixerGroup, group));

                source.outputAudioMixerGroup = null;
                Check.That("the group can be cleared", source.outputAudioMixerGroup == null);
            }
            finally
            {
                AudioMixer.Provider = savedProvider;
            }
        }
    }
}
