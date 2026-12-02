using System;

namespace UnityEngine
{
    public enum TextAnchor
    {
        UpperLeft = 0,
        UpperCenter = 1,
        UpperRight = 2,
        MiddleLeft = 3,
        MiddleCenter = 4,
        MiddleRight = 5,
        LowerLeft = 6,
        LowerCenter = 7,
        LowerRight = 8,
    }

    public enum HorizontalWrapMode
    {
        Wrap = 0,
        Overflow = 1,
    }

    public enum VerticalWrapMode
    {
        Truncate = 0,
        Overflow = 1,
        Ellipsis = 2,
    }
}

namespace UnityEngine.UI
{
    /// <summary>
    /// Optional <see cref="IUiProvider"/> capability for rich text markup
    /// (`&lt;b&gt;`, `&lt;i&gt;`, `&lt;color=#RRGGBB&gt;`). Bridges that support
    /// styled spans implement this in addition to <see cref="IUiProvider"/>.
    /// </summary>
    public interface IRichTextUiProvider
    {
        int SetTextRichText(ulong objectId, bool richText);
    }

    public class Text : MonoBehaviour
    {
        private string _text = string.Empty;
        private int _fontSize = 14;
        private Color _color = Color.white;
        private TextAnchor _alignment = TextAnchor.UpperLeft;
        private HorizontalWrapMode _horizontalOverflow = HorizontalWrapMode.Overflow;
        private VerticalWrapMode _verticalOverflow = VerticalWrapMode.Overflow;
        private float _lineSpacing = 1f;
        private bool _richText;
        private Font? _font;
        private bool _bestFit;
        private int _resizeTextMin = 10;
        private int _resizeTextMax = 40;

        public string text
        {
            get => _text;
            set
            {
                _text = value ?? string.Empty;
                IUiProvider? provider = Ui.Provider;
                ulong objectId = NativeObjectId;
                if (provider != null && objectId != 0UL)
                {
                    provider.SetText(objectId, _text);
                }
            }
        }

        public int fontSize
        {
            get => _fontSize;
            set
            {
                _fontSize = value;
                ApplyStyle();
            }
        }

        public Color color
        {
            get => _color;
            set
            {
                _color = value;
                ApplyStyle();
            }
        }

        public TextAnchor alignment
        {
            get => _alignment;
            set
            {
                _alignment = value;
                ApplyLayout();
            }
        }

        public HorizontalWrapMode horizontalOverflow
        {
            get => _horizontalOverflow;
            set
            {
                _horizontalOverflow = value;
                ApplyLayout();
            }
        }

        public VerticalWrapMode verticalOverflow
        {
            get => _verticalOverflow;
            set
            {
                _verticalOverflow = value;
                ApplyLayout();
            }
        }

        public float lineSpacing
        {
            get => _lineSpacing;
            set
            {
                _lineSpacing = value;
                ApplyLayout();
            }
        }

        public bool richText
        {
            get => _richText;
            set
            {
                _richText = value;
                ApplyRichText();
            }
        }

        public Font? font
        {
            get => _font;
            set
            {
                _font = value;
                ApplyFont();
            }
        }

        public bool bestFit
        {
            get => _bestFit;
            set
            {
                _bestFit = value;
                ApplyBestFit();
            }
        }

        public int resizeTextMin
        {
            get => _resizeTextMin;
            set
            {
                _resizeTextMin = value;
                ApplyBestFit();
            }
        }

        public int resizeTextMax
        {
            get => _resizeTextMax;
            set
            {
                _resizeTextMax = value;
                ApplyBestFit();
            }
        }

        public int resolvedFontSize
        {
            get
            {
                IUiProvider? provider = Ui.Provider;
                ulong objectId = NativeObjectId;
                if (provider != null
                    && objectId != 0UL
                    && provider.TryGetTextMetrics(objectId, out float resolved, out _))
                {
                    return Mathf.RoundToInt(resolved);
                }

                return _bestFit ? Math.Clamp(_fontSize, _resizeTextMin, _resizeTextMax) : _fontSize;
            }
        }

        public string lastFallbackDiagnostic
        {
            get
            {
                IUiProvider? provider = Ui.Provider;
                ulong objectId = NativeObjectId;
                if (provider != null
                    && objectId != 0UL
                    && provider.TryGetTextMissingGlyph(objectId, out string diagnostic))
                {
                    return diagnostic;
                }

                return string.Empty;
            }
        }

        public float layoutWidth
        {
            get
            {
                IUiProvider? provider = Ui.Provider;
                ulong objectId = NativeObjectId;
                if (provider != null
                    && objectId != 0UL
                    && provider.TryGetTextMetrics(objectId, out _, out float width))
                {
                    return width;
                }

                return 0f;
            }
        }

        public ulong NativeObjectId
        {
            get
            {
                GameObject? owner = Owner;
                return owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
            }
        }

        internal GameObject? Owner => OwnerOrNull;

        private void ApplyStyle()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetTextStyle(objectId, _fontSize, _color);
        }

        private void ApplyLayout()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetTextLayout(
                objectId,
                _alignment,
                _horizontalOverflow,
                _verticalOverflow,
                _lineSpacing);
        }

        private void ApplyBestFit()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetTextBestFit(objectId, _bestFit, _resizeTextMin, _resizeTextMax);
        }

        private void ApplyRichText()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider is IRichTextUiProvider richProvider && objectId != 0UL)
            {
                richProvider.SetTextRichText(objectId, _richText);
            }
        }

        private void ApplyFont()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            byte[] data = _font?.data ?? Array.Empty<byte>();
            if (data.Length > 0)
            {
                provider.RegisterFont(_font?.family ?? string.Empty, data);
            }

            provider.SetTextFont(objectId, _font?.family ?? string.Empty);
        }
    }
}
