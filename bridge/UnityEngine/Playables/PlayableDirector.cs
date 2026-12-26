namespace UnityEngine.Playables
{
    /// <summary>Instantiates a PlayableAsset and controls playback of Playable objects.</summary>
    public sealed class PlayableDirector : Behaviour
    {
        /// <summary>Host-supplied provider for native playable director operations.</summary>
        public static IPlayableDirectorProvider? Provider { get; set; }

        /// <summary>The current playback time in seconds.</summary>
        public double time
        {
            get
            {
                ThrowIfDestroyed();
                IPlayableDirectorProvider? provider = Provider;
                return provider != null ? provider.GetTime(this) : 0.0;
            }

            set
            {
                ThrowIfDestroyed();
                Provider?.SetTime(this, value);
            }
        }

        /// <summary>The total duration of the playable in seconds.</summary>
        public double duration
        {
            get
            {
                ThrowIfDestroyed();
                IPlayableDirectorProvider? provider = Provider;
                return provider != null ? provider.GetDuration(this) : 0.0;
            }
        }

        /// <summary>The current playback state.</summary>
        public PlayState state
        {
            get
            {
                ThrowIfDestroyed();
                IPlayableDirectorProvider? provider = Provider;
                return provider != null ? provider.GetState(this) : PlayState.Paused;
            }
        }

        /// <summary>Controls how the playable behaves when it reaches the end of its duration.</summary>
        public DirectorWrapMode wrapMode
        {
            get
            {
                ThrowIfDestroyed();
                IPlayableDirectorProvider? provider = Provider;
                return provider != null ? provider.GetWrapMode(this) : DirectorWrapMode.Hold;
            }

            set
            {
                ThrowIfDestroyed();
                Provider?.SetWrapMode(this, value);
            }
        }

        /// <summary>Starts playback.</summary>
        public void Play()
        {
            ThrowIfDestroyed();
            Provider?.Play(this);
        }

        /// <summary>Pauses playback.</summary>
        public void Pause()
        {
            ThrowIfDestroyed();
            Provider?.Pause(this);
        }

        /// <summary>Stops playback and resets time to zero.</summary>
        public void Stop()
        {
            ThrowIfDestroyed();
            Provider?.Stop(this);
        }

        /// <summary>Evaluates the playable at the current time.</summary>
        public void Evaluate()
        {
            ThrowIfDestroyed();
            Provider?.Evaluate(this);
        }

        internal void OnComponentDestroyed()
        {
            Provider?.Destroy(this);
        }
    }
}
