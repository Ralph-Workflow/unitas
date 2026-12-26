using System;

namespace UnityEngine.UIElements
{
    public class VisualElement
    {
        private ulong m_ElementId;
        private string m_Name = string.Empty;
        private IUiToolkitProvider? m_Provider;

        public VisualElement()
        {
        }

        internal VisualElement(ulong elementId, string name, IUiToolkitProvider? provider)
        {
            m_ElementId = elementId;
            m_Name = name ?? string.Empty;
            m_Provider = provider;
        }

        public ulong elementId => m_ElementId;

        public string name => m_Name;

        internal IUiToolkitProvider? Provider => m_Provider;

        internal virtual uint kind => (uint)UiElementKind.VisualElement;

        public IStyle style => new InlineStyle(m_ElementId, m_Provider);

        public string text
        {
            get
            {
                IUiToolkitProvider? provider = m_Provider;
                if (provider == null)
                {
                    return string.Empty;
                }

                provider.GetText(m_ElementId, out string value);
                return value;
            }

            set => m_Provider?.SetText(m_ElementId, value);
        }

        public bool enabled
        {
            get => throw new NotSupportedException();
            set => m_Provider?.SetStyleF32(m_ElementId, (uint)UiStyleProperty.Enabled, value ? 1f : 0f);
        }

        public Rect layoutRect
        {
            get
            {
                float x = 0f;
                float y = 0f;
                float width = 0f;
                float height = 0f;
                IUiToolkitProvider? provider = m_Provider;
                if (provider != null)
                {
                    provider.GetLayoutRect(m_ElementId, out x, out y, out width, out height);
                }

                return new Rect(x, y, width, height);
            }
        }

        public void AddToClassList(string className) => m_Provider?.AddClass(m_ElementId, className);

        public bool RemoveFromClassList(string className) => m_Provider?.RemoveClass(m_ElementId, className) > 0;

        public T? Query<T>(string? name = null, string? className = null) where T : VisualElement, new() =>
            UQueryExtensions.Q<T>(this, name, className);

        public virtual void SendEvent(ClickEvent clickEvent)
        {
            clickEvent.target = this;
        }

        internal void Bind(ulong elementId, string name, IUiToolkitProvider? provider)
        {
            m_ElementId = elementId;
            m_Name = name ?? string.Empty;
            m_Provider = provider;
            OnBound();
        }

        internal virtual void OnBound()
        {
        }
    }
}
