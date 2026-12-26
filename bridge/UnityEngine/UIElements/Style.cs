using System;

namespace UnityEngine.UIElements
{
    public enum LengthUnit
    {
        Pixel = 0,
        Percent = 1,
    }

    public enum StyleKeyword
    {
        Unset = 0,
        Auto = 1,
    }

    public enum OverflowStyle
    {
        Visible = 0,
        Hidden = 1,
    }

    public enum FlexDirection
    {
        Row = 0,
        Column = 1,
        RowReverse = 2,
        ColumnReverse = 3,
    }

    public enum Justify
    {
        FlexStart = 0,
        Center = 1,
        FlexEnd = 2,
        SpaceBetween = 3,
        SpaceAround = 4,
        SpaceEvenly = 5,
    }

    public enum Align
    {
        FlexStart = 0,
        Center = 1,
        FlexEnd = 2,
        Stretch = 3,
    }

    public enum DisplayStyle
    {
        Flex = 0,
        None = 1,
    }

    public readonly struct Length
    {
        public Length(float value, LengthUnit unit)
        {
            Value = value;
            Unit = unit;
        }

        public float Value { get; }

        public LengthUnit Unit { get; }

        public static implicit operator Length(float value) => new Length(value, LengthUnit.Pixel);
    }

    public readonly struct StyleLength
    {
        public StyleLength(Length length)
        {
            this.length = length;
            keyword = StyleKeyword.Unset;
        }

        public StyleLength(StyleKeyword keyword)
        {
            length = default;
            this.keyword = keyword;
        }

        public Length length { get; }

        public StyleKeyword keyword { get; }

        public static implicit operator StyleLength(Length length) => new StyleLength(length);

        public static implicit operator StyleLength(StyleKeyword keyword) => new StyleLength(keyword);

        internal float ToScalar()
        {
            if (keyword == StyleKeyword.Unset)
            {
                return float.NaN;
            }

            if (keyword == StyleKeyword.Auto)
            {
                return float.PositiveInfinity;
            }

            return length.Unit == LengthUnit.Percent ? -length.Value : length.Value;
        }
    }

    public readonly struct StyleColor
    {
        public StyleColor(Color color)
        {
            value = color;
        }

        public Color value { get; }

        public static implicit operator StyleColor(Color color) => new StyleColor(color);
    }

    public interface IStyle
    {
        DisplayStyle display { get; set; }

        FlexDirection flexDirection { get; set; }

        Justify justifyContent { get; set; }

        Align alignItems { get; set; }

        float flexGrow { get; set; }

        StyleLength width { get; set; }

        StyleLength height { get; set; }

        StyleLength marginLeft { get; set; }

        StyleLength marginRight { get; set; }

        StyleLength marginTop { get; set; }

        StyleLength marginBottom { get; set; }

        StyleLength paddingLeft { get; set; }

        StyleLength paddingRight { get; set; }

        StyleLength paddingTop { get; set; }

        StyleLength paddingBottom { get; set; }

        StyleColor backgroundColor { get; set; }

        StyleColor color { get; set; }

        float fontSize { get; set; }

        StyleLength borderLeftWidth { get; set; }

        StyleLength borderTopWidth { get; set; }

        StyleLength borderRightWidth { get; set; }

        StyleLength borderBottomWidth { get; set; }

        StyleColor borderColor { get; set; }

        float opacity { get; set; }

        OverflowStyle overflow { get; set; }
    }

    internal sealed class InlineStyle : IStyle
    {
        private readonly ulong m_ElementId;
        private readonly IUiToolkitProvider? m_Provider;

        internal InlineStyle(ulong elementId, IUiToolkitProvider? provider)
        {
            m_ElementId = elementId;
            m_Provider = provider;
        }

        public DisplayStyle display
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.Display, (int)value);
        }

        public FlexDirection flexDirection
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.FlexDirection, (int)value);
        }

        public Justify justifyContent
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.JustifyContent, (int)value);
        }

        public Align alignItems
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.AlignItems, (int)value);
        }

        public float flexGrow
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.FlexGrow, value);
        }

        public StyleLength width
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.Width, value.ToScalar());
        }

        public StyleLength height
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.Height, value.ToScalar());
        }

        public StyleLength marginLeft
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.MarginLeft, value.ToScalar());
        }

        public StyleLength marginRight
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.MarginRight, value.ToScalar());
        }

        public StyleLength marginTop
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.MarginTop, value.ToScalar());
        }

        public StyleLength marginBottom
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.MarginBottom, value.ToScalar());
        }

        public StyleLength paddingLeft
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.PaddingLeft, value.ToScalar());
        }

        public StyleLength paddingRight
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.PaddingRight, value.ToScalar());
        }

        public StyleLength paddingTop
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.PaddingTop, value.ToScalar());
        }

        public StyleLength paddingBottom
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.PaddingBottom, value.ToScalar());
        }

        public StyleColor backgroundColor
        {
            get => throw new NotSupportedException();
            set => SetColor(UiStyleProperty.BackgroundColor, value.value);
        }

        public StyleColor color
        {
            get => throw new NotSupportedException();
            set => SetColor(UiStyleProperty.Color, value.value);
        }

        public float fontSize
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.FontSize, value);
        }

        public StyleLength borderLeftWidth
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.BorderWidth, value.ToScalar());
        }

        public StyleLength borderTopWidth
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.BorderWidth, value.ToScalar());
        }

        public StyleLength borderRightWidth
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.BorderWidth, value.ToScalar());
        }

        public StyleLength borderBottomWidth
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.BorderWidth, value.ToScalar());
        }

        public StyleColor borderColor
        {
            get => throw new NotSupportedException();
            set => SetColor(UiStyleProperty.BorderColor, value.value);
        }

        public float opacity
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.Opacity, value);
        }

        public OverflowStyle overflow
        {
            get => throw new NotSupportedException();
            set => SetScalar(UiStyleProperty.Overflow, (int)value);
        }

        private void SetScalar(UiStyleProperty property, float value)
        {
            m_Provider?.SetStyleF32(m_ElementId, (uint)property, value);
        }

        private void SetColor(UiStyleProperty property, Color color)
        {
            m_Provider?.SetStyleColor(m_ElementId, (uint)property, color.r, color.g, color.b, color.a);
        }
    }
}
