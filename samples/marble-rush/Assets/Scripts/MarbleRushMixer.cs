using System.Reflection;
using UnityEngine;
using UnityEngine.Audio;

namespace Unitas.Samples.MarbleRush
{
    /// <summary>
    /// Drives the MarbleRush audio mixer: the gameplay group falls silent while
    /// the game is paused and the menu group keeps playing (doc-01 pause
    /// behaviour).
    /// </summary>
    public sealed class MarbleRushMixer
    {
        private const string MixerPath = "Assets/Audio/MarbleRush.mixer";
        private const string MenuGroupName = "Menu";
        private const string PausedSnapshot = "Paused";
        private const string PlaySnapshot = "Play";
        private const float TransitionSeconds = 0.3f;

        private readonly AudioMixer? _mixer;

        private MarbleRushMixer(AudioMixer? mixer)
        {
            _mixer = mixer;
        }

        public static MarbleRushMixer Load()
        {
            return new MarbleRushMixer(ResolveMixer());
        }

        public bool RouteToMenuGroup(AudioSource source)
        {
            if (_mixer == null || source == null)
            {
                return false;
            }

            foreach (AudioMixerGroup group in _mixer.FindMatchingGroups(MenuGroupName))
            {
                source.outputAudioMixerGroup = group;
                return true;
            }

            return false;
        }

        public void Pause()
        {
            _mixer?.TransitionToSnapshot(PausedSnapshot, TransitionSeconds);
        }

        public void Resume()
        {
            _mixer?.TransitionToSnapshot(PlaySnapshot, TransitionSeconds);
        }

        // The mixer loader is not part of the pinned C# surface, so the sample
        // asks the type for a path loader and falls back to the mixer the
        // scene already binds through OutputAudioMixerGroup.
        private static AudioMixer? ResolveMixer()
        {
            foreach (string name in new[] { "Load", "LoadFromFile", "LoadFromPath" })
            {
                MethodInfo? loader = typeof(AudioMixer).GetMethod(
                    name,
                    BindingFlags.Public | BindingFlags.Static,
                    null,
                    new[] { typeof(string) },
                    null);
                if (loader == null)
                {
                    continue;
                }

                if (loader.Invoke(null, new object[] { MixerPath }) is AudioMixer loaded)
                {
                    return loaded;
                }
            }

            AudioMixerGroup? bound = FindBoundGroup();
            PropertyInfo? mixerProperty = typeof(AudioMixerGroup).GetProperty(
                "audioMixer",
                BindingFlags.Public | BindingFlags.Instance);
            return mixerProperty?.GetValue(bound) as AudioMixer;
        }

        private static AudioMixerGroup? FindBoundGroup()
        {
            AudioSource[] sources = UnityEngine.Object.FindObjectsOfType<AudioSource>();
            foreach (AudioSource source in sources)
            {
                AudioMixerGroup? group = source.outputAudioMixerGroup;
                if (group != null)
                {
                    return group;
                }
            }

            return null;
        }
    }
}
