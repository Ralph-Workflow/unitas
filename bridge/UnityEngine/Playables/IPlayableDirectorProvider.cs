namespace UnityEngine.Playables
{
    /// <summary>Playback state of a <see cref="PlayableDirector"/>.</summary>
    public enum PlayState
    {
        Paused = 0,
        Playing = 1,
        Delayed = 2,
    }

    /// <summary>Behavior when a <see cref="PlayableDirector"/> reaches the end of its duration.</summary>
    public enum DirectorWrapMode
    {
        Hold = 0,
        Loop = 1,
        None = 2,
    }

    /// <summary>Native host operations for <see cref="PlayableDirector"/>.</summary>
    public interface IPlayableDirectorProvider
    {
        void Play(PlayableDirector director);
        void Pause(PlayableDirector director);
        void Stop(PlayableDirector director);
        void Evaluate(PlayableDirector director);
        double GetTime(PlayableDirector director);
        void SetTime(PlayableDirector director, double time);
        double GetDuration(PlayableDirector director);
        PlayState GetState(PlayableDirector director);
        DirectorWrapMode GetWrapMode(PlayableDirector director);
        void SetWrapMode(PlayableDirector director, DirectorWrapMode wrapMode);

        /// <summary>Releases the native director the provider holds.</summary>
        void Destroy(PlayableDirector director);
    }
}
