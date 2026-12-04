using System;
using Unitas.Bridge;
using Unitas.Bridge.Scripting;
using Unitas.PlayerHost.Web;
using UnityEngine;

namespace Unitas.PlayerHost.Web.Tests
{
    /// <summary>
    /// A packaged script that records the window messages the engine delivers to it.
    /// </summary>
    public sealed class WindowMessageProbe : MonoBehaviour
    {
        /// <summary>The guid the probe is packaged under.</summary>
        public const ulong GuidHi = 0x5052000000000000UL;

        public const ulong GuidLo = 0x0000000000000D01UL;

        /// <summary>How often the probe received the focus message.</summary>
        public static int FocusCount { get; set; }

        /// <summary>How often the probe received the pause message.</summary>
        public static int PauseCount { get; set; }

        /// <summary>The focus state the last focus message carried.</summary>
        public static bool LastFocus { get; set; }

        /// <inheritdoc />
        public override void OnApplicationFocus(bool hasFocus)
        {
            FocusCount++;
            LastFocus = hasFocus;
        }

        /// <inheritdoc />
        public override void OnApplicationPause(bool pauseStatus)
        {
            PauseCount++;
        }
    }

    /// <summary>
    /// The browser host's window delivery: the focus and pause messages reach the
    /// packaged scripts, and the host learns how many of them received the message.
    /// </summary>
    public static class WebFocusDispatchTests
    {
        public static void Run()
        {
            WindowMessageProbe.FocusCount = 0;
            WindowMessageProbe.PauseCount = 0;
            WindowMessageProbe.LastFocus = false;

            ScriptExecution execution = new ScriptExecution();
            ScriptGlueRegistry.Register<WindowMessageProbe>(
                WindowMessageProbe.GuidHi,
                WindowMessageProbe.GuidLo,
                () => new WindowMessageProbe());

            ulong handle = execution.CreateScript(31UL, WindowMessageProbe.GuidHi, WindowMessageProbe.GuidLo);
            Check.That("the window probe binds to a native scene entity", handle != 0UL);

            Check.Equal(
                "the focus message reaches the packaged script",
                1,
                execution.DispatchApplicationFocus(true));
            Check.Equal("the packaged script received the focus message", 1, WindowMessageProbe.FocusCount);
            Check.That("the packaged script saw the focus state", WindowMessageProbe.LastFocus);

            Check.Equal(
                "the pause message reaches the packaged script",
                1,
                execution.DispatchApplicationPause(true));
            Check.Equal("the packaged script received the pause message", 1, WindowMessageProbe.PauseCount);

            Check.Equal(
                "a host without a packaged script delivers no window message",
                0,
                new ScriptExecution().DispatchApplicationFocus(true));
        }
    }
}
