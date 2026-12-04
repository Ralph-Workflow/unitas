using System;

namespace UnityEngine
{
    /// The kinds of event the immediate-mode GUI dispatches.
    public enum EventType
    {
        /// The pointer went down on a control.
        MouseDown = 0,

        /// The pointer came up.
        MouseUp = 1,

        /// The pointer moved without a button held.
        MouseMove = 2,

        /// The pointer moved with a button held.
        MouseDrag = 3,

        /// A key went down.
        KeyDown = 4,

        /// A key came up.
        KeyUp = 5,

        /// The wheel turned.
        ScrollWheel = 6,

        /// The frame is drawn.
        Repaint = 7,

        /// The controls take their places.
        Layout = 8,

        /// A control took the event, so the later controls ignore it.
        Used = 9,

        /// The event does not concern the controls.
        Ignore = 10,
    }

    /// The modifier keys that were down when the event happened.
    [Flags]
    public enum EventModifiers
    {
        /// No modifier key was down.
        None = 0,

        /// The shift key was down.
        Shift = 1,

        /// The control key was down.
        Control = 2,

        /// The alt key was down.
        Alt = 4,

        /// The command key was down.
        Command = 8,

        /// The caps lock was on.
        CapsLock = 16,

        /// The num lock was on.
        NumLock = 32,

        /// The scroll lock was on.
        ScrollLock = 64,
    }

    /// One event of the immediate-mode GUI. The event the GUI code runs with
    /// is <see cref="current"/>.
    public class Event
    {
        private EventType _type = EventType.Layout;

        /// The kind of the event. A used event reads as
        /// <see cref="EventType.Used"/>.
        public EventType type
        {
            get => _type;
            set
            {
                _type = value;
                rawType = value;
            }
        }

        /// The kind of the event before it was used.
        public EventType rawType { get; private set; } = EventType.Layout;

        /// Where the pointer stands, in screen pixels with the origin at the
        /// top left.
        public Vector2 mousePosition { get; set; }

        /// The mouse button the event belongs to.
        public int button { get; set; }

        /// The key the event belongs to.
        public KeyCode keyCode { get; set; }

        /// The character the key typed.
        public char character { get; set; }

        /// The modifier keys that were down when the event happened.
        public EventModifiers modifiers { get; set; }

        /// Whether a control took the event.
        public bool used { get; private set; }

        /// The event the GUI code runs with.
        public static Event? current { get; set; }

        /// Marks the event as used, so the later controls and the later
        /// scripts ignore it.
        public void Use()
        {
            used = true;
            _type = EventType.Used;
        }
    }
}
