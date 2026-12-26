namespace UnityEngine.Playables
{
    /// <summary>How a playable graph advances its time.</summary>
    public enum DirectorUpdateMode
    {
        /// <summary>The graph follows the audio clock.</summary>
        DSPClock = 0,

        /// <summary>The graph follows the scaled game time.</summary>
        GameTime = 1,

        /// <summary>The graph follows the unscaled game time.</summary>
        UnscaledGameTime = 2,

        /// <summary>The graph only advances when it is evaluated.</summary>
        Manual = 3,
    }
}
