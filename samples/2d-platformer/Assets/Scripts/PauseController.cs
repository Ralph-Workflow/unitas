using System;
using UnityEngine;
using UnityEngine.Audio;

namespace Unitas.Samples.Platformer2D
{
    public class PauseController : MonoBehaviour
    {
        private const string PausedSnapshot = "Paused";
        private const string PlaySnapshot = "Play";
        private const float SnapshotTransitionSeconds = 0.3f;
        private const string MusicObjectName = "MusicLoop";

        private AudioMixer? _mixer;
        private bool _paused;

        private new void Awake()
        {
            _mixer = ResolveMixer();
            Debug.Log($"[platformer] mixer resolved={_mixer != null}");
        }

        private new void Update()
        {
            if (Input.GetKeyDown(KeyCode.Escape) || Input.GetKeyDown(KeyCode.P))
            {
                TogglePause();
            }
        }

        private void TogglePause()
        {
            if (_paused)
            {
                Resume();
            }
            else
            {
                Pause();
            }
        }

        private void Pause()
        {
            _paused = true;
            Time.timeScale = 0f;
            TransitionToSnapshot(PausedSnapshot);
            Debug.Log($"[platformer] paused snapshot={PausedSnapshot} transition={SnapshotTransitionSeconds:0.0}s timeScale={Time.timeScale:0.0}");
        }

        private void Resume()
        {
            _paused = false;
            Time.timeScale = 1f;
            TransitionToSnapshot(PlaySnapshot);
            Debug.Log($"[platformer] resumed snapshot={PlaySnapshot} transition={SnapshotTransitionSeconds:0.0}s timeScale={Time.timeScale:0.0}");
        }

        private void TransitionToSnapshot(string snapshot)
        {
            AudioMixer? mixer = _mixer;
            if (mixer == null)
            {
                Debug.Log($"[platformer] snapshot skipped snapshot={snapshot} reason=no-mixer");
                return;
            }
            mixer.TransitionToSnapshot(snapshot, SnapshotTransitionSeconds);
        }

        // The mixer that owns a group is reached through the group's owner, the
        // way Unity's AudioMixerGroup.audioMixer does; the lookup is reflective
        // so the sample keeps compiling when the group does not expose it.
        private static AudioMixer? ResolveMixer()
        {
            AudioSource? source = GameObject.Find(MusicObjectName)?.GetComponent<AudioSource>();
            object? group = source?.outputAudioMixerGroup;
            if (group == null)
            {
                return null;
            }
            foreach (System.Reflection.PropertyInfo property in group.GetType().GetProperties())
            {
                if (property.PropertyType == typeof(AudioMixer) && property.GetValue(group) is AudioMixer mixer)
                {
                    return mixer;
                }
            }
            foreach (System.Reflection.FieldInfo field in group.GetType().GetFields())
            {
                if (field.FieldType == typeof(AudioMixer) && field.GetValue(group) is AudioMixer mixer)
                {
                    return mixer;
                }
            }
            return null;
        }
    }
}
