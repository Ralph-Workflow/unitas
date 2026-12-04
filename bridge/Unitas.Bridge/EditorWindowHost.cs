using System;
using System.Collections.Generic;
using UnityEditor;
using UnityEngine;

namespace Unitas.Bridge
{
    /// <summary>
    /// The host of the editor windows: it opens the windows the editor draws
    /// and draws them with the immediate-mode GUI.
    /// </summary>
    public static class EditorWindowHost
    {
        private static readonly object s_gate = new object();

        /// <summary>How many times the host drew a window.</summary>
        public static int DrawCount { get; private set; }

        /// <summary>The title of the window the host drew last.</summary>
        public static string LastDrawnWindow { get; private set; } = string.Empty;

        /// <summary>The windows the editor draws.</summary>
        public static IReadOnlyList<EditorWindow> Windows => EditorWindow.OpenWindows;

        /// <summary>Opens a window of the given type and shows it.</summary>
        public static EditorWindow OpenWindow<TWindow>() where TWindow : EditorWindow, new()
        {
            TWindow window = new TWindow();
            window.Show();
            return window;
        }

        /// <summary>Opens a window with the given title and shows it.</summary>
        public static EditorWindow OpenWindow(string title)
        {
            EditorWindow window = new EditorWindow { title = title };
            window.Show();
            return window;
        }

        /// <summary>Draws the open windows with the immediate-mode GUI.</summary>
        public static void DrawFrame()
        {
            IReadOnlyList<EditorWindow> windows = EditorWindow.OpenWindows;
            if (windows.Count == 0)
            {
                return;
            }

            Imgui.RunFrame(runScript =>
            {
                for (int index = 0; index < windows.Count; index++)
                {
                    EditorWindow window = windows[index];
                    runScript(() => DrawWindow(window));
                }
            });
        }

        private static void DrawWindow(EditorWindow window)
        {
            window.Draw();
            lock (s_gate)
            {
                DrawCount++;
                LastDrawnWindow = window.title;
            }
        }
    }

    /// <summary>
    /// The provider the editor draws its windows with when no runtime provider
    /// is present: the headless editor has no graphics device, so the provider
    /// keeps the control and the window rectangles and counts the draws.
    /// </summary>
    public sealed class HeadlessImguiProvider : IImguiProvider
    {
        private readonly Dictionary<int, Rect> controlRects = new Dictionary<int, Rect>();
        private readonly Dictionary<int, Rect> windowRects = new Dictionary<int, Rect>();

        /// <summary>How many frames the provider began.</summary>
        public int FrameCount { get; private set; }

        /// <summary>How many rectangles the provider drew.</summary>
        public int DrawRectCount { get; private set; }

        /// <summary>How many texts the provider drew.</summary>
        public int DrawTextCount { get; private set; }

        /// <summary>How many controls the provider placed.</summary>
        public int ControlCount => controlRects.Count;

        /// <summary>How many windows the provider placed.</summary>
        public int WindowCount => windowRects.Count;

        public void BeginFrame()
        {
            FrameCount++;
            controlRects.Clear();
        }

        public bool TryGetNextEvent(out Event guiEvent)
        {
            guiEvent = null!;
            return false;
        }

        public bool TryGetControlRect(int controlId, out Rect rect)
        {
            return controlRects.TryGetValue(controlId, out rect);
        }

        public void SetControlRect(int controlId, Rect rect)
        {
            controlRects[controlId] = rect;
        }

        public bool TryGetWindowRect(int windowId, out Rect rect)
        {
            return windowRects.TryGetValue(windowId, out rect);
        }

        public void SetWindowRect(int windowId, Rect rect)
        {
            windowRects[windowId] = rect;
        }

        public bool DragWindow(int windowId, Vector2 pointerPosition)
        {
            return false;
        }

        public void DrawRect(Rect rect, Color color)
        {
            DrawRectCount++;
        }

        public void DrawText(Rect rect, string text, Color color, float fontSize)
        {
            DrawTextCount++;
        }

        public void ConsumeInput(int kind, int code)
        {
        }
    }
}
