using System;
using UnityEngine;
using UnityEngine.UI;

namespace TMPro
{
    /// <summary>Managed TextMeshPro text: the TextMeshPro names Unity scripts
    /// use, pushed through the same shared native text engine legacy
    /// <see cref="UnityEngine.UI.Text"/> drives.</summary>
    public class TMP_Text : MonoBehaviour
    {
        private string _text = string.Empty;
        private float _fontSize = 14f;
        private Color _color = Color.white;
        private TextAnchor _alignment = TextAnchor.UpperLeft;
        private bool _richText;
        private Font? _font;

        /// <summary>The text the component renders.</summary>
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

        /// <summary>The size the glyphs render at.</summary>
        public float fontSize
        {
            get => _fontSize;
            set
            {
                _fontSize = value;
                ApplyStyle();
            }
        }

        /// <summary>The colour the glyphs render with.</summary>
        public Color color
        {
            get => _color;
            set
            {
                _color = value;
                ApplyStyle();
            }
        }

        /// <summary>The anchor the text is laid out against.</summary>
        public TextAnchor alignment
        {
            get => _alignment;
            set
            {
                _alignment = value;
                ApplyLayout();
            }
        }

        /// <summary>Whether the text renders rich text markup.</summary>
        public bool richText
        {
            get => _richText;
            set
            {
                _richText = value;
                ApplyRichText();
            }
        }

        /// <summary>The font the glyphs render with.</summary>
        public Font? font
        {
            get => _font;
            set
            {
                _font = value;
                ApplyFont();
            }
        }

        /// <summary>Native scene object id of the game object this text belongs to.</summary>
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

            // TextMeshPro shares the legacy overflow modes and line spacing.
            provider.SetTextLayout(
                objectId,
                _alignment,
                HorizontalWrapMode.Overflow,
                VerticalWrapMode.Overflow,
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
    }
}
