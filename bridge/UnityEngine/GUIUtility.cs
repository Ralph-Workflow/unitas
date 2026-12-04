using System.Collections.Generic;

namespace UnityEngine
{
    /// The state the immediate-mode GUI keeps between the scripts and the
    /// frames.
    public static class GUIUtility
    {
        /// The input of a mouse button.
        public const int InputKindMouse = 1;

        /// The input of a key.
        public const int InputKindKey = 2;

        /// The control that holds the mouse.
        public static int hotControl { get; internal set; }

        /// The control that holds the keyboard focus.
        public static int keyboardControl { get; internal set; }

        /// The name of the script whose GUI code runs, so a layout mismatch
        /// can name it.
        public static string CurrentScriptName { get; set; } = string.Empty;

        /// The offset of the group the controls are placed in.
        internal struct GroupState
        {
            internal float OffsetX;
            internal float OffsetY;
        }

        /// The groups the controls are placed in, the innermost last.
        private static readonly List<GroupState> Groups = new List<GroupState>();

        /// The controls the layout pass placed, by control id, so the later
        /// passes can tell whether the control sequence stayed the same.
        internal static readonly Dictionary<int, string> LayoutControls = new Dictionary<int, string>();

        /// The index of the next control of the pass. The index is the same
        /// in every pass of the frame, so the control ids match.
        internal static int ControlIndex;

        /// The name the next control takes.
        internal static string NextControlName = string.Empty;

        /// The name of the control that takes the keyboard focus.
        internal static string FocusRequest = string.Empty;

        /// The window whose content the GUI code draws.
        internal static int CurrentWindowId;

        /// The window the pointer may drag.
        internal static int DraggableWindowId;

        /// Starts a pass of the frame: the control index restarts, so the
        /// control ids are the same in every pass.
        internal static void BeginPass()
        {
            ControlIndex = 0;
            if (Event.current != null && Event.current.type == EventType.Layout)
            {
                // The layout pass records the controls, the later passes
                // compare against them.
                LayoutControls.Clear();
                GUILayout.ResetLayout();
            }
        }

        /// Starts the GUI code of one script: the per-script state rests,
        /// so the depth, the enabled flag and the changed flag of one script
        /// never reach the next.
        internal static void BeginScript()
        {
            Groups.Clear();
            NextControlName = string.Empty;
            FocusRequest = string.Empty;
            CurrentWindowId = 0;
            GUI.depth = 0;
            GUI.enabled = true;
            GUI.changed = false;
            GUI.color = Color.white;
            GUI.backgroundColor = Color.white;
            GUI.contentColor = Color.white;
        }

        /// Pushes a group: the controls that follow are placed relative to
        /// the group rectangle.
        internal static void PushGroup(Rect screenRect)
        {
            Groups.Add(new GroupState { OffsetX = screenRect.x, OffsetY = screenRect.y });
        }

        /// Pops the group the controls are placed in.
        internal static void PopGroup()
        {
            if (Groups.Count > 0)
            {
                Groups.RemoveAt(Groups.Count - 1);
            }
        }

        /// The offset of the group the controls are placed in.
        internal static GroupState CurrentGroup =>
            Groups.Count > 0 ? Groups[Groups.Count - 1] : new GroupState { OffsetX = 0f, OffsetY = 0f };
    }
}
