using System;
using UnityEngine;
using UnityEngine.UI;

namespace TMPro
{
    public enum TextOverflowModes
    {
        Truncate = 0,
        Overflow = 1,
        Ellipsis = 2,
    }

    public class TMP_Text : MonoBehaviour
    {
        private string _text = string.Empty;
        private float _fontSize = 14f;
        private Color _color = Color.white;
        private TextAnchor _alignment = TextAnchor.UpperLeft;
        private TextOverflowModes _overflowMode = TextOverflowModes.Overflow;
        private bool _richText;
        private Font? _font;
        private readonly TMP_TextInfo _textInfo = new TMP_TextInfo();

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

        public float fontSize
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

        public TextOverflowModes overflowMode
        {
            get => _overflowMode;
            set
            {
                _overflowMode = value;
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

        public TMP_TextInfo textInfo
        {
            get
            {
                RefreshTextInfo();
                return _textInfo;
            }
        }

        public float preferredWidth
        {
            get
            {
                IUiProvider? provider = Ui.Provider;
                ulong objectId = NativeObjectId;
                if (provider != null
                    && objectId != 0UL
                    && provider.TryGetTextMetrics(objectId, out _, out float layoutWidth))
                {
                    return layoutWidth;
                }

                return 0f;
            }
        }

        public float preferredHeight
        {
            get
            {
                IUiProvider? provider = Ui.Provider;
                ulong objectId = NativeObjectId;
                if (provider != null
                    && objectId != 0UL
                    && provider.TryGetTextMetrics(
                        objectId,
                        out float resolvedFontSize,
                        out _,
                        out _,
                        out _,
                        out uint lineCount))
                {
                    return lineCount > 0 ? resolvedFontSize * lineCount : 0f;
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

        public override void OnEnable()
        {
            base.OnEnable();
            PushNativeState();
        }

        internal override void OnEnabledChanged(bool isEnabled)
        {
            base.OnEnabledChanged(isEnabled);
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetActiveEnabled(objectId, isEnabled);
            if (isEnabled)
            {
                PushNativeState();
            }
        }

        private void PushNativeState()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetText(objectId, _text);
            ApplyStyle();
            ApplyLayout();
            ApplyRichText();
            ApplyFont();
            provider.SetActiveEnabled(objectId, enabled);
        }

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
                HorizontalWrapMode.Overflow,
                (VerticalWrapMode)(int)_overflowMode,
                1f);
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

        private void RefreshTextInfo()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider != null
                && objectId != 0UL
                && provider.TryGetTextMetrics(
                    objectId,
                    out _,
                    out _,
                    out uint characterCount,
                    out uint wordCount,
                    out uint lineCount))
            {
                _textInfo.characterCount = (int)characterCount;
                _textInfo.wordCount = (int)wordCount;
                _textInfo.lineCount = (int)lineCount;
                return;
            }

            _textInfo.Clear();
        }
    }
}
