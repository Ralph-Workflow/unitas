using System;
using System.Collections.Generic;
using UnityEngine;

namespace UnityEditor
{
    /// <summary>
    /// An editor window: a panel of the editor that draws its content with the
    /// immediate-mode GUI. The window opens with <see cref="Show"/> and the
    /// editor draws every open window.
    /// </summary>
    public class EditorWindow
    {
        private static readonly object s_gate = new object();
        private static readonly List<EditorWindow> s_openWindows = new List<EditorWindow>();
        private static int s_nextWindowId;

        public EditorWindow()
        {
            title = GetType().Name;
            position = new Rect(0f, 0f, DefaultWidth, DefaultHeight);
            maxSize = new Vector2(MaxSizeLimit, MaxSizeLimit);
            windowId = ++s_nextWindowId;
        }

        /// <summary>The width a window opens with.</summary>
        public const float DefaultWidth = 400f;

        /// <summary>The height a window opens with.</summary>
        public const float DefaultHeight = 300f;

        /// <summary>The largest size a window may take.</summary>
        public const float MaxSizeLimit = 10000f;

        /// <summary>The rectangle of the window in the editor.</summary>
        public Rect position { get; set; }

        /// <summary>The smallest size the window may take.</summary>
        public Vector2 minSize { get; set; }

        /// <summary>The largest size the window may take.</summary>
        public Vector2 maxSize { get; set; }

        /// <summary>The text of the title bar.</summary>
        public string title { get; set; }

        /// <summary>The object the window draws the inspector of.</summary>
        public UnityEngine.Object? target { get; set; }

        /// <summary>Whether the window is open.</summary>
        public bool IsOpen { get; private set; }

        /// <summary>The windows the editor draws.</summary>
        public static IReadOnlyList<EditorWindow> OpenWindows
        {
            get
            {
                lock (s_gate)
                {
                    return new List<EditorWindow>(s_openWindows);
                }
            }
        }

        /// <summary>The id the window draws with; it holds between the frames.</summary>
        internal int windowId { get; }

        /// <summary>Opens the window: the editor draws it from then on.</summary>
        public void Show()
        {
            lock (s_gate)
            {
                if (!s_openWindows.Contains(this))
                {
                    s_openWindows.Add(this);
                }
            }

            IsOpen = true;
        }

        /// <summary>Closes the window: the editor stops drawing it.</summary>
        public void Close()
        {
            lock (s_gate)
            {
                s_openWindows.Remove(this);
            }

            IsOpen = false;
        }

        /// <summary>
        /// Draws the window with the immediate-mode GUI. The editor calls it
        /// once per pass of the frame.
        /// </summary>
        public void Draw()
        {
            GUI.Window(windowId, ClampedPosition(), DrawContent, title);
        }

        /// <summary>Draws the content of the window.</summary>
        protected virtual void OnGUI()
        {
            GUI.Label(new Rect(0f, 0f, position.width, 20f), target == null ? title : target.name);
        }

        private void DrawContent(int id)
        {
            OnGUI();
            if (target == null)
            {
                return;
            }

            Editor? inspector = Editor.CreateEditor(target);
            inspector?.OnInspectorGUI();
        }

        private Rect ClampedPosition()
        {
            Rect rect = position;
            if (rect.width < minSize.x)
            {
                rect.width = minSize.x;
            }

            if (rect.height < minSize.y)
            {
                rect.height = minSize.y;
            }

            if (rect.width > maxSize.x)
            {
                rect.width = maxSize.x;
            }

            if (rect.height > maxSize.y)
            {
                rect.height = maxSize.y;
            }

            return rect;
        }
    }
}
