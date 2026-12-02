namespace UnityEngine.Localization
{
    /// <summary>
    /// A locale with the identifier, display name, and fallback locale the
    /// Localization package gives it.
    /// </summary>
    public class Locale
    {
        public Locale(string identifier, string? name = null, string? fallbackLocale = null)
        {
            Identifier = identifier ?? string.Empty;
            Name = string.IsNullOrEmpty(name) ? Identifier : name;
            FallbackLocale = fallbackLocale;
        }

        /// <summary>The culture code of the locale, such as en-GB.</summary>
        public string Identifier { get; }

        /// <summary>The display name of the locale.</summary>
        public string Name { get; }

        /// <summary>The identifier of the locale the lookup falls back to.</summary>
        public string? FallbackLocale { get; }

        public override string ToString()
        {
            return Name;
        }
    }
}
