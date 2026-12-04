using System.Runtime.Versioning;
using UnityEngine;

namespace Unitas.PlayerHost.Web
{
    /// <summary>
    /// The browser player's application surface: the packaged scripts read the window focus
    /// and pause state through Application, so the host keeps those flags current.
    /// </summary>
    [SupportedOSPlatform("browser")]
    public sealed class WebApplicationHost : IApplicationHost
    {
        public bool IsPlaying => true;

        public bool IsFocused => Host.IsWindowFocused;

        public bool IsPaused => Host.IsWindowPaused;

        public ApplicationBuildKind BuildKind => ApplicationBuildKind.ReleasePlayer;

        public string DataPath => string.Empty;

        public string StreamingAssetsPath => string.Empty;

        public string CompanyName => string.Empty;

        public string ProductName => string.Empty;

        public string Version => string.Empty;

        /// <summary>
        /// A browser page cannot close its own window, so a quit request only tells the
        /// scripts that the session ends.
        /// </summary>
        public void EndSession()
        {
            Application.RaiseQuitting();
        }
    }
}
