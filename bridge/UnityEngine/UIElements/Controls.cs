using System;
using System.Collections.Generic;

namespace UnityEngine.UIElements
{
    public class TextElement : VisualElement
    {
        internal override uint kind => (uint)UiElementKind.TextElement;
    }

    public class Label : TextElement
    {
        internal override uint kind => (uint)UiElementKind.Label;
    }

    public class Button : TextElement
    {
        internal override uint kind => (uint)UiElementKind.Button;

        public event Action<ClickEvent>? clicked;

        public void Click() => SendEvent(new ClickEvent(this));

        public override void SendEvent(ClickEvent clickEvent)
        {
            base.SendEvent(clickEvent);
            clicked?.Invoke(clickEvent);
        }

        internal override void OnBound() => UiToolkitButtons.Register(elementId, this);
    }

    public class ClickEvent
    {
        public ClickEvent(VisualElement target)
        {
            this.target = target;
        }

        public VisualElement target { get; internal set; }

        public bool stopPropagation { get; set; }
    }

    public static class UQueryExtensions
    {
        public static T? Q<T>(VisualElement root, string? name = null, string? className = null)
            where T : VisualElement, new()
        {
            IUiToolkitProvider? provider = root.Provider;
            if (provider == null)
            {
                return null;
            }

            T element = new T();
            uint filter = element.kind == (uint)UiElementKind.VisualElement
                ? (uint)UiElementKind.None
                : element.kind;
            ulong elementId = provider.QueryElement(root.elementId, name ?? string.Empty, className ?? string.Empty, filter);
            if (elementId == 0UL)
            {
                return null;
            }

            element.Bind(elementId, name ?? string.Empty, provider);
            return element;
        }
    }

    internal static class UiToolkitButtons
    {
        private static readonly Dictionary<ulong, Button> Buttons = new Dictionary<ulong, Button>();

        internal static void Register(ulong elementId, Button button) => Buttons[elementId] = button;

        internal static Button? Find(ulong elementId) =>
            Buttons.TryGetValue(elementId, out Button? button) ? button : null;
    }

    public static class UiToolkitEvents
    {
        private const int ClickResultCapacity = 64;

        private static readonly ulong[] ClickResults = new ulong[ClickResultCapacity];

        public static int PumpClicks(float x, float y)
        {
            IUiToolkitProvider? provider = UiToolkitProvider.Current;
            if (provider == null)
            {
                return 0;
            }

            return DeliverClicks(provider.DispatchClick(x, y, ClickResults));
        }

        public static int PumpPendingClicks()
        {
            IUiToolkitProvider? provider = UiToolkitProvider.Current;
            if (provider == null)
            {
                return 0;
            }

            return DeliverClicks(provider.TakePendingClicks(ClickResults));
        }

        private static int DeliverClicks(int count)
        {
            int limit = Math.Min(count, ClickResults.Length);
            int delivered = 0;
            for (int index = 0; index < limit; index++)
            {
                Button? button = UiToolkitButtons.Find(ClickResults[index]);
                if (button == null)
                {
                    continue;
                }

                ClickEvent clickEvent = new ClickEvent(button);
                button.SendEvent(clickEvent);
                delivered++;
                if (clickEvent.stopPropagation)
                {
                    break;
                }
            }

            return delivered;
        }
    }
}
