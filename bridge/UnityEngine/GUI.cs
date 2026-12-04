using System;
using System.Collections.Generic;

namespace UnityEngine
{
    /// The service the runtime installs so the GUI code can lay the
    /// controls out, draw them and consume the input they take.
    public interface IImguiProvider
    {
        /// Starts a GUI frame: the control rectangles and the draw list of
        /// the last frame go away.
        void BeginFrame();

        /// Takes the next input event of the frame. The call returns false
        /// when the frame has no more events.
        bool TryGetNextEvent(out Event guiEvent);

        /// The rectangle a control took in the frame.
        bool TryGetControlRect(int controlId, out Rect rect);

        /// Places a control of the frame.
        void SetControlRect(int controlId, Rect rect);

        /// The rectangle of a window, which stays between the frames.
        bool TryGetWindowRect(int windowId, out Rect rect);

        /// Moves a window.
        void SetWindowRect(int windowId, Rect rect);

        /// Moves the window the pointer holds. The call returns false when
        /// the window did not move.
        bool DragWindow(int windowId, Vector2 pointerPosition);

        /// Draws a filled rectangle in screen coordinates.
        void DrawRect(Rect rect, Color color);

        /// Draws a text run in screen coordinates.
        void DrawText(Rect rect, string text, Color color, float fontSize);

        /// Reports that the GUI took the input, so the input system never
        /// sees it.
        void ConsumeInput(int kind, int code);
    }

    /// The action that runs the OnGUI code of one script.
    public delegate void ImguiScriptAction();

    /// The dispatcher that hands the GUI code of the scripts to the
    /// runtime. The callback receives the action that runs the OnGUI code
    /// of one script and calls it once per script.
    public delegate void ImguiScriptDispatcher(Action<ImguiScriptAction> runScript);

    /// The immediate-mode GUI of the runtime. The host installs the
    /// provider and runs the frame.
    public static class Imgui
    {
        /// The provider the runtime installs.
        public static IImguiProvider? Provider { get; set; }

        /// Runs the GUI frame: a layout pass, the input events of the frame
        /// and a repaint pass.
        public static void RunFrame(ImguiScriptDispatcher dispatch)
        {
            IImguiProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            provider.BeginFrame();
            RunPass(EventType.Layout, dispatch, null);
            while (provider.TryGetNextEvent(out Event guiEvent))
            {
                RunPass(guiEvent.type, dispatch, guiEvent);
            }
            RunPass(EventType.Repaint, dispatch, null);
        }

        private static void RunPass(EventType type, ImguiScriptDispatcher dispatch, Event? source)
        {
            Event current = source ?? new Event();
            current.type = type;
            Event.current = current;
            GUIUtility.BeginPass();
            dispatch(runScript =>
            {
                GUIUtility.BeginScript();
                runScript();
            });
        }
    }

    /// The immediate-mode GUI controls. The controls take their places from
    /// the layout pass, take the input they cover and draw themselves when
    /// the frame is painted.
    public static class GUI
    {
        /// The function a window runs to draw its content.
        public delegate void WindowFunction(int id);

        /// The height of the text the controls draw.
        internal const float FontSize = 13f;

        /// The height of the title bar of a window.
        internal const float TitleHeight = 18f;

        /// The drawing order of the controls: the lower depth draws on top
        /// and receives the input first.
        public static int depth { get; set; }

        /// Whether the controls that follow take input.
        public static bool enabled { get; set; } = true;

        /// The tint of the controls.
        public static Color color { get; set; } = Color.white;

        /// The tint of the control backgrounds.
        public static Color backgroundColor { get; set; } = Color.white;

        /// The tint of the text.
        public static Color contentColor { get; set; } = Color.white;

        /// Whether a control changed its value.
        public static bool changed { get; set; }

        /// Draws a text label.
        public static void Label(Rect position, string text)
        {
            LabelControl(NextControlId(), AbsoluteRect(position), text);
        }

        /// Draws a box with a text label.
        public static void Box(Rect position, string text)
        {
            BoxControl(NextControlId(), AbsoluteRect(position), text);
        }

        /// Draws a button that returns true when the press is released over
        /// it.
        public static bool Button(Rect position, string text)
        {
            return ButtonControl(NextControlId(), AbsoluteRect(position), text);
        }

        /// Draws a button that returns true while it is held.
        public static bool RepeatButton(Rect position, string text)
        {
            return RepeatButtonControl(NextControlId(), AbsoluteRect(position), text);
        }

        /// Draws a toggle that returns the new value.
        public static bool Toggle(Rect position, bool value, string text)
        {
            return ToggleControl(NextControlId(), AbsoluteRect(position), value, text);
        }

        /// Draws a horizontal slider that returns the new value.
        public static float HorizontalSlider(Rect position, float value, float leftValue, float rightValue)
        {
            return HorizontalSliderControl(NextControlId(), AbsoluteRect(position), value, leftValue, rightValue);
        }

        /// Draws a window and runs its content. The window keeps its place
        /// between the frames and the pointer may drag it.
        public static Rect Window(int id, Rect clientRect, WindowFunction func, string text)
        {
            IImguiProvider? provider = Imgui.Provider;
            Rect rect = clientRect;
            if (provider != null)
            {
                if (provider.TryGetWindowRect(id, out Rect stored))
                {
                    rect = stored;
                }
                else
                {
                    provider.SetWindowRect(id, rect);
                }
            }

            Event? current = Event.current;
            if (provider != null && GUIUtility.DraggableWindowId == id && current != null)
            {
                provider.DragWindow(id, current.mousePosition);
                if (provider.TryGetWindowRect(id, out Rect moved))
                {
                    rect = moved;
                }
            }

            if (provider != null && IsRepaint)
            {
                provider.DrawRect(rect, GUI.backgroundColor * 0.6f);
                provider.DrawText(
                    new Rect(rect.x, rect.y, rect.width, TitleHeight),
                    text ?? string.Empty,
                    GUI.contentColor,
                    FontSize);
            }

            GUIUtility.CurrentWindowId = id;
            try
            {
                func(id);
            }
            finally
            {
                GUIUtility.CurrentWindowId = 0;
            }

            // A press that landed on the window but on no control stays
            // inside the overlay.
            if (current != null && !current.used && current.type == EventType.MouseDown
                && rect.Contains(current.mousePosition))
            {
                current.Use();
                ConsumeMouse(current.button);
            }

            return rect;
        }

        /// Lets the pointer drag the window the code runs in.
        public static void DragWindow()
        {
            GUIUtility.DraggableWindowId = GUIUtility.CurrentWindowId;
        }

        /// Starts a group: the controls that follow are placed relative to
        /// the group rectangle.
        public static void BeginGroup(Rect screenRect)
        {
            GUIUtility.PushGroup(screenRect);
        }

        /// Ends the group the controls are placed in.
        public static void EndGroup()
        {
            GUIUtility.PopGroup();
        }

        /// Names the control that comes next, so the keyboard focus can
        /// reach it.
        public static void SetNextControlName(string name)
        {
            GUIUtility.NextControlName = name ?? string.Empty;
        }

        /// Gives the keyboard focus to the next control with the name.
        public static void FocusControl(string name)
        {
            GUIUtility.FocusRequest = name ?? string.Empty;
        }

        /// The id of the control that comes next. The id holds the place of
        /// the control in the pass, so the same control takes the same id
        /// in every pass of the frame.
        internal static int NextControlId()
        {
            int index = GUIUtility.ControlIndex++;
            string name = GUIUtility.NextControlName;
            GUIUtility.NextControlName = string.Empty;
            int id = (index * 397) ^ NameHash(name);
            if (!string.IsNullOrEmpty(GUIUtility.FocusRequest)
                && string.Equals(name, GUIUtility.FocusRequest, StringComparison.Ordinal))
            {
                GUIUtility.keyboardControl = id;
                GUIUtility.FocusRequest = string.Empty;
            }
            return id;
        }

        /// The hash of a control name.
        internal static int NameHash(string name)
        {
            if (string.IsNullOrEmpty(name))
            {
                return 0;
            }

            uint hash = 2166136261u;
            for (int index = 0; index < name.Length; index++)
            {
                hash = (hash ^ name[index]) * 16777619u;
            }
            return (int)hash;
        }

        /// The rectangle of a control, relative to the group it is placed
        /// in.
        internal static Rect AbsoluteRect(Rect position)
        {
            GUIUtility.GroupState group = GUIUtility.CurrentGroup;
            return new Rect(
                position.x + group.OffsetX,
                position.y + group.OffsetY,
                position.width,
                position.height);
        }

        /// Places a control of the frame. The rectangle is the one the
        /// control takes on the screen.
        internal static void RegisterControl(int id, Rect absolute)
        {
            IImguiProvider? provider = Imgui.Provider;
            provider?.SetControlRect(id, absolute);
        }

        /// Notes the control the layout pass placed, so the later passes
        /// can tell whether the control sequence stayed the same.
        internal static void RecordControl(int id, string description)
        {
            Event? current = Event.current;
            if (current == null || current.type == EventType.Layout)
            {
                GUIUtility.LayoutControls[id] = description;
                return;
            }

            if (!GUIUtility.LayoutControls.TryGetValue(id, out string? expected))
            {
                ReportLayoutMismatch(description, null);
            }
            else if (!string.Equals(expected, description, StringComparison.Ordinal))
            {
                ReportLayoutMismatch(description, expected);
            }

            GUIUtility.LayoutControls[id] = description;
        }

        /// Reports that the control sequence of the passes differs.
        internal static void ReportLayoutMismatch(string description, string? expected)
        {
            string script = string.IsNullOrEmpty(GUIUtility.CurrentScriptName)
                ? "the script"
                : GUIUtility.CurrentScriptName;
            string message = expected == null
                ? "Immediate-mode GUI layout mismatch in " + script + ": the control " + description
                    + " has no place from the layout pass."
                : "Immediate-mode GUI layout mismatch in " + script + ": the control " + description
                    + " took the place of " + expected + ".";
            Debug.LogError(message);
        }

        /// Draws a text label.
        internal static void LabelControl(int id, Rect absolute, string text)
        {
            RegisterControl(id, absolute);
            RecordControl(id, "Label");
            DrawControlBody(absolute, text, false);
        }

        /// Draws a box with a text label.
        internal static void BoxControl(int id, Rect absolute, string text)
        {
            RegisterControl(id, absolute);
            RecordControl(id, "Box");
            DrawControlBody(absolute, text, true);
        }

        /// Draws a button that returns true when the press is released over
        /// it.
        internal static bool ButtonControl(int id, Rect absolute, string text)
        {
            RegisterControl(id, absolute);
            RecordControl(id, "Button");
            Event? current = Event.current;
            bool pressed = false;
            bool consumed = false;
            if (current != null && !current.used && GUI.enabled)
            {
                bool over = absolute.Contains(current.mousePosition);
                if (current.type == EventType.MouseDown && current.button == 0 && over)
                {
                    GUIUtility.hotControl = id;
                    current.Use();
                    consumed = true;
                }
                else if (current.type == EventType.MouseUp && current.button == 0
                    && GUIUtility.hotControl == id && over)
                {
                    pressed = true;
                    current.Use();
                    consumed = true;
                }
            }

            if (current != null && current.type == EventType.MouseUp && GUIUtility.hotControl == id)
            {
                GUIUtility.hotControl = 0;
            }

            if (consumed)
            {
                ConsumeMouse(current!.button);
            }

            DrawControlBody(absolute, text, true);
            return pressed;
        }

        /// Draws a button that returns true while it is held.
        internal static bool RepeatButtonControl(int id, Rect absolute, string text)
        {
            RegisterControl(id, absolute);
            RecordControl(id, "RepeatButton");
            Event? current = Event.current;
            bool down = false;
            bool consumed = false;
            if (current != null && !current.used && GUI.enabled)
            {
                bool over = absolute.Contains(current.mousePosition);
                if (current.type == EventType.MouseDown && current.button == 0 && over)
                {
                    GUIUtility.hotControl = id;
                    current.Use();
                    consumed = true;
                }

                if (GUIUtility.hotControl == id && current.type != EventType.MouseUp)
                {
                    down = true;
                }
            }

            if (current != null && current.type == EventType.MouseUp && GUIUtility.hotControl == id)
            {
                GUIUtility.hotControl = 0;
            }

            if (consumed)
            {
                ConsumeMouse(current!.button);
            }

            DrawControlBody(absolute, text, true);
            return down;
        }

        /// Draws a toggle that returns the new value.
        internal static bool ToggleControl(int id, Rect absolute, bool value, string text)
        {
            RegisterControl(id, absolute);
            RecordControl(id, "Toggle");
            Event? current = Event.current;
            bool result = value;
            bool consumed = false;
            if (current != null && !current.used && GUI.enabled)
            {
                bool over = absolute.Contains(current.mousePosition);
                if (current.type == EventType.MouseDown && current.button == 0 && over)
                {
                    GUIUtility.hotControl = id;
                    current.Use();
                    consumed = true;
                }
                else if (current.type == EventType.MouseUp && current.button == 0
                    && GUIUtility.hotControl == id && over)
                {
                    result = !value;
                    GUI.changed = true;
                    current.Use();
                    consumed = true;
                }
            }

            if (current != null && current.type == EventType.MouseUp && GUIUtility.hotControl == id)
            {
                GUIUtility.hotControl = 0;
            }

            if (consumed)
            {
                ConsumeMouse(current!.button);
            }

            DrawControlBody(absolute, text, true);
            return result;
        }

        /// Draws a horizontal slider that returns the new value.
        internal static float HorizontalSliderControl(
            int id,
            Rect absolute,
            float value,
            float leftValue,
            float rightValue)
        {
            RegisterControl(id, absolute);
            RecordControl(id, "HorizontalSlider");
            Event? current = Event.current;
            float result = value;
            bool consumed = false;
            if (current != null && !current.used && GUI.enabled && current.button == 0)
            {
                bool over = absolute.Contains(current.mousePosition);
                if (current.type == EventType.MouseDown && over)
                {
                    GUIUtility.hotControl = id;
                    current.Use();
                    consumed = true;
                }

                bool dragging = current.type == EventType.MouseDrag
                    || current.type == EventType.MouseMove
                    || current.type == EventType.MouseDown;
                if (GUIUtility.hotControl == id && dragging)
                {
                    float range = absolute.width;
                    float t = range > 0f ? Mathf.Clamp01((current.mousePosition.x - absolute.x) / range) : 0f;
                    result = leftValue + ((rightValue - leftValue) * t);
                    if (result != value)
                    {
                        GUI.changed = true;
                    }
                    current.Use();
                    consumed = true;
                }
            }

            if (current != null && current.type == EventType.MouseUp && GUIUtility.hotControl == id)
            {
                GUIUtility.hotControl = 0;
            }

            if (consumed)
            {
                ConsumeMouse(current!.button);
            }

            DrawControlBody(absolute, string.Empty, true);
            return result;
        }

        /// Draws the body of a control.
        private static void DrawControlBody(Rect absolute, string text, bool box)
        {
            IImguiProvider? provider = Imgui.Provider;
            if (provider == null || !IsRepaint)
            {
                return;
            }

            if (box)
            {
                provider.DrawRect(absolute, GUI.backgroundColor * 0.5f);
            }
            provider.DrawText(absolute, text ?? string.Empty, GUI.contentColor, FontSize);
        }

        /// Reports that the GUI took the input of a mouse button, so the
        /// input system never sees it.
        private static void ConsumeMouse(int button)
        {
            Imgui.Provider?.ConsumeInput(GUIUtility.InputKindMouse, button);
        }

        /// Whether the frame is being painted.
        private static bool IsRepaint => Event.current != null && Event.current.type == EventType.Repaint;
    }
}
