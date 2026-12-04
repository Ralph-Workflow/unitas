using System;
using System.Collections.Generic;

namespace UnityEngine
{
    /// The layout options of a control.
    public sealed class GUILayoutOption
    {
        internal enum Kind
        {
            Width,
            Height,
        }

        internal Kind kind { get; }

        internal float value { get; }

        internal GUILayoutOption(Kind kind, float value)
        {
            this.kind = kind;
            this.value = value;
        }
    }

    /// The immediate-mode GUI controls that take their places from the
    /// layout pass. The layout pass computes the places and the later
    /// passes reuse them.
    public static class GUILayout
    {
        /// The width a control takes when the script names none.
        internal const float DefaultWidth = 120f;

        /// The height a control takes when the script names none.
        internal const float DefaultHeight = 20f;

        /// The space between two controls.
        internal const float Spacing = 2f;

        /// The place a group of controls starts at.
        private struct LayoutGroup
        {
            internal float X;
            internal float Y;
        }

        private static readonly Stack<LayoutGroup> Groups = new Stack<LayoutGroup>();
        private static float _cursorX;
        private static float _cursorY;

        /// The width of a control.
        public static GUILayoutOption Width(float width)
        {
            return new GUILayoutOption(GUILayoutOption.Kind.Width, width);
        }

        /// The height of a control.
        public static GUILayoutOption Height(float height)
        {
            return new GUILayoutOption(GUILayoutOption.Kind.Height, height);
        }

        /// Draws a text label.
        public static void Label(string text, params GUILayoutOption[] options)
        {
            int id = GUI.NextControlId();
            GUI.LabelControl(id, LayoutRect(id, "Label", options), text);
        }

        /// Draws a box with a text label.
        public static void Box(string text, params GUILayoutOption[] options)
        {
            int id = GUI.NextControlId();
            GUI.BoxControl(id, LayoutRect(id, "Box", options), text);
        }

        /// Draws a button that returns true when the press is released over
        /// it.
        public static bool Button(string text, params GUILayoutOption[] options)
        {
            int id = GUI.NextControlId();
            return GUI.ButtonControl(id, LayoutRect(id, "Button", options), text);
        }

        /// Draws a button that returns true while it is held.
        public static bool RepeatButton(string text, params GUILayoutOption[] options)
        {
            int id = GUI.NextControlId();
            return GUI.RepeatButtonControl(id, LayoutRect(id, "RepeatButton", options), text);
        }

        /// Draws a toggle that returns the new value.
        public static bool Toggle(string text, bool value, params GUILayoutOption[] options)
        {
            int id = GUI.NextControlId();
            return GUI.ToggleControl(id, LayoutRect(id, "Toggle", options), value, text);
        }

        /// Draws a horizontal slider that returns the new value.
        public static float HorizontalSlider(
            float value,
            float leftValue,
            float rightValue,
            params GUILayoutOption[] options)
        {
            int id = GUI.NextControlId();
            return GUI.HorizontalSliderControl(
                id,
                LayoutRect(id, "HorizontalSlider", options),
                value,
                leftValue,
                rightValue);
        }

        /// Draws a window and runs its content. The window keeps its place
        /// between the frames and the pointer may drag it.
        public static Rect Window(int id, string text, GUI.WindowFunction func, params GUILayoutOption[] options)
        {
            return GUI.Window(id, NextRect(options), func, text);
        }

        /// Starts a group of controls: the controls that follow take their
        /// places under the ones before them.
        public static void BeginGroup(params GUILayoutOption[] options)
        {
            Groups.Push(new LayoutGroup { X = _cursorX, Y = _cursorY });
        }

        /// Ends the group of controls.
        public static void EndGroup()
        {
            if (Groups.Count > 0)
            {
                LayoutGroup group = Groups.Pop();
                _cursorX = group.X;
            }
        }

        /// Starts the layout of a frame: the cursor goes back to the top
        /// left corner.
        internal static void ResetLayout()
        {
            Groups.Clear();
            _cursorX = 0f;
            _cursorY = 0f;
        }

        /// The rectangle the next control takes.
        private static Rect NextRect(GUILayoutOption[] options)
        {
            float width = DefaultWidth;
            float height = DefaultHeight;
            if (options != null)
            {
                for (int index = 0; index < options.Length; index++)
                {
                    GUILayoutOption option = options[index];
                    if (option.kind == GUILayoutOption.Kind.Width)
                    {
                        width = option.value;
                    }
                    else if (option.kind == GUILayoutOption.Kind.Height)
                    {
                        height = option.value;
                    }
                }
            }

            Rect rect = new Rect(_cursorX, _cursorY, width, height);
            _cursorY += height + Spacing;
            return rect;
        }

        /// The rectangle a control takes. The layout pass computes it and
        /// the later passes reuse it, so a control sequence that differs
        /// between the passes is reported.
        private static Rect LayoutRect(int id, string description, GUILayoutOption[] options)
        {
            IImguiProvider? provider = Imgui.Provider;
            Event? current = Event.current;
            if (provider != null && current != null && current.type == EventType.Layout)
            {
                Rect rect = NextRect(options);
                provider.SetControlRect(id, rect);
                GUIUtility.LayoutControls[id] = description;
                return rect;
            }

            if (provider != null && provider.TryGetControlRect(id, out Rect stored))
            {
                if (GUIUtility.LayoutControls.TryGetValue(id, out string? expected)
                    && !string.Equals(expected, description, StringComparison.Ordinal))
                {
                    GUI.ReportLayoutMismatch(description, expected);
                }

                GUIUtility.LayoutControls[id] = description;
                return stored;
            }

            GUI.ReportLayoutMismatch(description, null);
            return NextRect(options);
        }
    }
}
