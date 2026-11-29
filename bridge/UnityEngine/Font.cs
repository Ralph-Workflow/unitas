using System;

namespace UnityEngine
{
    /// <summary>A font asset a text component renders with. The family name
    /// resolves the font in the runtime font registry; the bytes register it
    /// when the host carries the font file.</summary>
    public sealed class Font : Object
    {
        private byte[] _data = Array.Empty<byte>();

        public Font()
        {
            name = string.Empty;
            family = string.Empty;
        }

        public Font(string fontName)
        {
            name = fontName ?? string.Empty;
            family = fontName ?? string.Empty;
        }

        /// <summary>The family name the runtime resolves the font by.</summary>
        public string family { get; set; }

        /// <summary>The raw font bytes, empty when the host carries no font file.</summary>
        public byte[] data
        {
            get => (byte[])_data.Clone();
            set => _data = value != null ? (byte[])value.Clone() : Array.Empty<byte>();
        }
    }
}
