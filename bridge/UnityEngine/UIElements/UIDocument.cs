using System;
using System.Collections.Generic;

namespace UnityEngine.UIElements
{
    public class VisualTreeAsset
    {
        private byte[] m_CookedData = Array.Empty<byte>();

        public byte[] cookedData
        {
            get => (byte[])m_CookedData.Clone();
            set => m_CookedData = value != null ? (byte[])value.Clone() : Array.Empty<byte>();
        }

        public static VisualTreeAsset LoadFromBytes(byte[] bytes)
        {
            VisualTreeAsset asset = new VisualTreeAsset();
            asset.cookedData = bytes;
            return asset;
        }
    }

    public class StyleSheet
    {
        private byte[] m_CookedData = Array.Empty<byte>();

        public byte[] cookedData
        {
            get => (byte[])m_CookedData.Clone();
            set => m_CookedData = value != null ? (byte[])value.Clone() : Array.Empty<byte>();
        }

        public static StyleSheet LoadFromBytes(byte[] bytes)
        {
            StyleSheet sheet = new StyleSheet();
            sheet.cookedData = bytes;
            return sheet;
        }
    }

    public class PanelSettings
    {
        public float scale { get; set; } = 1f;

        public Vector2 referenceResolution { get; set; } = new Vector2(1920f, 1080f);
    }

    public class UIDocument
    {
        private readonly IUiToolkitProvider m_Provider;
        private readonly ulong m_DocumentId;
        private readonly int m_SortingOrder;
        private readonly List<StyleSheet> m_StyleSheets = new List<StyleSheet>();
        private VisualTreeAsset? m_VisualTreeAsset;
        private PanelSettings? m_PanelSettings;

        public UIDocument(ulong entityId, int sortingOrder, IUiToolkitProvider provider)
        {
            m_Provider = provider;
            m_SortingOrder = sortingOrder;
            m_DocumentId = provider.CreateDocument(entityId, sortingOrder);
        }

        public ulong documentId => m_DocumentId;

        public int sortingOrder => m_SortingOrder;

        public VisualTreeAsset? visualTreeAsset
        {
            get => m_VisualTreeAsset;

            set
            {
                m_VisualTreeAsset = value;
                if (value != null)
                {
                    m_Provider.LoadCookedUxml(m_DocumentId, value.cookedData);
                }
            }
        }

        public IReadOnlyList<StyleSheet> styleSheets => m_StyleSheets;

        public PanelSettings? panelSettings
        {
            get => m_PanelSettings;

            set
            {
                m_PanelSettings = value;
                ApplyPanelSettings();
            }
        }

        public VisualElement rootVisualElement =>
            new VisualElement(m_Provider.DocumentRoot(m_DocumentId), string.Empty, m_Provider);

        public void AddStyleSheet(StyleSheet styleSheet)
        {
            m_StyleSheets.Add(styleSheet);
            m_Provider.AddCookedUss(m_DocumentId, styleSheet.cookedData);
        }

        public T CreateElement<T>(ulong parentId, string name) where T : VisualElement, new()
        {
            T element = new T();
            ulong elementId = m_Provider.CreateElement(m_DocumentId, parentId, element.kind, name);
            element.Bind(elementId, name, m_Provider);
            return element;
        }

        private void ApplyPanelSettings()
        {
            PanelSettings? settings = m_PanelSettings;
            if (settings == null)
            {
                return;
            }

            ulong rootId = m_Provider.DocumentRoot(m_DocumentId);
            m_Provider.SetStyleF32(rootId, (uint)UiStyleProperty.PanelScale, settings.scale);
            m_Provider.SetStyleF32(rootId, (uint)UiStyleProperty.PanelReferenceWidth, settings.referenceResolution.x);
            m_Provider.SetStyleF32(rootId, (uint)UiStyleProperty.PanelReferenceHeight, settings.referenceResolution.y);
        }
    }
}
