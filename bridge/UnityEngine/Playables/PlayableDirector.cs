namespace UnityEngine.Playables
{
    /// <summary>Instantiates a PlayableAsset and controls playback of Playable objects.</summary>
    public sealed class PlayableDirector : Behaviour
    {
        private double _time;
        private DirectorWrapMode _wrapMode = DirectorWrapMode.Hold;

        /// <summary>Host-supplied provider for native playable director operations.</summary>
        public static IPlayableDirectorProvider? Provider { get; set; }

        /// <summary>The current playback time in seconds.</summary>
        public double time
        {
            get => Provider != null ? Provider.GetTime(this) : _time;
            set
            {
                _time = value;
                Provider?.SetTime(this, value);
            }
        }

        /// <summary>The total duration of the playable in seconds.</summary>
        public double duration => Provider != null ? Provider.GetDuration(this) : 0.0;

        /// <summary>The current playback state.</summary>
        public PlayState state => Provider != null ? Provider.GetState(this) : PlayState.Paused;

        /// <summary>Controls how the playable behaves when it reaches the end of its duration.</summary>
        public DirectorWrapMode wrapMode
        {
            get => Provider != null ? Provider.GetWrapMode(this) : _wrapMode;
            set
            {
                _wrapMode = value;
                Provider?.SetWrapMode(this, value);
            }
        }

        /// <summary>Starts playback.</summary>
        public void Play() => Provider?.Play(this);

        /// <summary>Pauses playback.</summary>
        public void Pause() => Provider?.Pause(this);

        /// <summary>Stops playback and resets time to zero.</summary>
        public void Stop()
        {
            _time = 0.0;
            Provider?.Stop(this);
        }

        /// <summary>Evaluates the playable at the current time.</summary>
        public void Evaluate() => Provider?.Evaluate(this);
    }
}
