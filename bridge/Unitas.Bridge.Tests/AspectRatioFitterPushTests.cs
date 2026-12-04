using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The managed aspect ratio fitter pushes its mode, its aspect ratio and
    /// its enabled flag to the native canvas.
    /// </summary>
    public static class AspectRatioFitterPushTests
    {
        private const ulong FitterObjectId = 90909UL;

        public static void Run()
        {
            TheFitterPushesItsModeRatioAndEnabledFlag();
        }

        private static void TheFitterPushesItsModeRatioAndEnabledFlag()
        {
            IUiProvider? previous = Ui.Provider;
            RecordingProvider provider = new RecordingProvider();
            GameObject owner = new GameObject("AspectFitter");
            try
            {
                Ui.Provider = provider;
                owner.AssignNativeEntityId(FitterObjectId);
                AspectRatioFitter? fitter = owner.AddComponent<AspectRatioFitter>();
                Check.That("The fitter component attaches to its game object", fitter != null);
                if (fitter == null)
                {
                    return;
                }

                Check.Equal("The fitter binds to the native scene object", (int)FitterObjectId, (int)fitter.NativeObjectId);

                fitter.aspectMode = AspectRatioFitter.AspectMode.FitInParent;
                Check.Equal("The fitter pushes the mode", 3, provider.LastMode);
                Check.Equal("The fitter pushes the aspect ratio", 1.0f, provider.LastAspectRatio);
                Check.That("The fitter pushes the enabled flag", provider.LastEnabled);

                fitter.aspectRatio = 2.5f;
                Check.Equal("The fitter pushes the new aspect ratio", 2.5f, provider.LastAspectRatio);
                Check.Equal("The fitter keeps the pushed mode", 3, provider.LastMode);

                fitter.enabled = false;
                Check.That("The fitter pushes the disabled flag", !provider.LastEnabled);
                Check.Equal("The fitter pushes the mode with the flag", 3, provider.LastMode);
                Check.Equal("The fitter pushes the ratio with the flag", 2.5f, provider.LastAspectRatio);

                Check.Equal("The fitter pushes the object id", (int)FitterObjectId, (int)provider.LastObjectId);
                Check.Equal("The fitter pushes its state once per change", 3, provider.PushCount);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        /// <summary>
        /// Records what the managed fitter pushes.
        /// </summary>
        private sealed class RecordingProvider : IUiProvider
        {
            internal int PushCount;
            internal ulong LastObjectId;
            internal int LastMode = -1;
            internal float LastAspectRatio;
            internal bool LastEnabled;

            public int SetText(ulong objectId, string text) => 0;

            public int SetTextStyle(ulong objectId, float fontSize, Color color) => 0;

            public int SetTextLayout(
                ulong objectId,
                TextAnchor alignment,
                HorizontalWrapMode horizontalOverflow,
                VerticalWrapMode verticalOverflow,
                float lineSpacing) => 0;

            public bool IsPointerOver() => false;

            public int PollPointerEvents(ulong[] events) => 0;

            public int SetAspectRatioFitter(
                ulong objectId,
                int mode,
                float aspectRatio,
                bool enabled)
            {
                PushCount++;
                LastObjectId = objectId;
                LastMode = mode;
                LastAspectRatio = aspectRatio;
                LastEnabled = enabled;
                return 0;
            }
        }
    }
}
