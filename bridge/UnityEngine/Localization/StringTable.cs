using System.Collections.Generic;

namespace UnityEngine.Localization
{
    /// <summary>
    /// A table of localized strings for one locale.
    /// </summary>
    public class StringTable
    {
        private readonly Dictionary<string, string> _entries = new Dictionary<string, string>();

        public StringTable(string name, string localeIdentifier)
        {
            Name = name ?? string.Empty;
            LocaleIdentifier = localeIdentifier ?? string.Empty;
        }

        /// <summary>The name of the table.</summary>
        public string Name { get; }

        /// <summary>The identifier of the locale the table holds the strings of.</summary>
        public string LocaleIdentifier { get; }

        /// <summary>The entries of the table, keyed by their key.</summary>
        public IReadOnlyDictionary<string, string> Entries => _entries;

        /// <summary>Adds an entry, replacing the value of a key that is already present.</summary>
        public void AddEntry(string key, string value)
        {
            _entries[key ?? string.Empty] = value ?? string.Empty;
        }

        /// <summary>Reads the value of a key.</summary>
        public bool TryGetEntry(string key, out string value)
        {
            return _entries.TryGetValue(key ?? string.Empty, out value);
        }
    }
}
