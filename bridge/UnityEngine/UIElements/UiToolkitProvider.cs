namespace UnityEngine.UIElements
{
    public interface IUiToolkitProvider
    {
        ulong CreateDocument(ulong entityId, int sortingOrder);

        ulong DocumentRoot(ulong docId);

        int LoadCookedUxml(ulong docId, byte[] bytes);

        int AddCookedUss(ulong docId, byte[] bytes);

        ulong CreateElement(ulong docId, ulong parentId, uint kind, string name);

        ulong QueryElement(ulong rootId, string name, string className, uint kindFilter);

        int SetText(ulong elementId, string text);

        int GetText(ulong elementId, out string text);

        int SetStyleF32(ulong elementId, uint propertyId, float value);

        int SetStyleColor(ulong elementId, uint propertyId, float r, float g, float b, float a);

        int AddClass(ulong elementId, string className);

        int RemoveClass(ulong elementId, string className) => 0;

        int GetLayoutRect(ulong elementId, out float x, out float y, out float width, out float height);

        int DispatchClick(float x, float y, ulong[] results);

        int TakePendingClicks(ulong[] results);
    }

    public enum UiStyleProperty
    {
        Width = 0,
        Height = 1,
        FlexGrow = 2,
        FontSize = 3,
        BorderWidth = 4,
        Opacity = 5,
        BackgroundColor = 6,
        Color = 7,
        BorderColor = 8,
        Display = 9,
        FlexDirection = 10,
        JustifyContent = 11,
        AlignItems = 12,
        Overflow = 13,
        MarginLeft = 14,
        MarginRight = 15,
        MarginTop = 16,
        MarginBottom = 17,
        PaddingLeft = 18,
        PaddingRight = 19,
        PaddingTop = 20,
        PaddingBottom = 21,
        Enabled = 22,
        PanelScale = 23,
        PanelReferenceWidth = 24,
        PanelReferenceHeight = 25,
    }

    public enum UiElementKind
    {
        None = 0,
        VisualElement = 1,
        TextElement = 2,
        Label = 3,
        Button = 4,
    }

    public static class UiToolkitProvider
    {
        public static IUiToolkitProvider? Current { get; set; }
    }
}
