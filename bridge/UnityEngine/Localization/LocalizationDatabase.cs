using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace UnityEngine.Localization
{
    /// <summary>
    /// The loaded locales and string tables, the lookup that resolves an entry
    /// through the locale fallback chain, and the Smart String formatting.
    /// </summary>
    public class LocalizationDatabase
    {
        private readonly List<Locale> _locales = new List<Locale>();
        private readonly Dictionary<string, Dictionary<string, Dictionary<string, string>>> _tables =
            new Dictionary<string, Dictionary<string, Dictionary<string, string>>>();

        /// <summary>The locales the database holds.</summary>
        public IReadOnlyList<Locale> AvailableLocales => _locales;

        /// <summary>The identifier of the locale the lookup starts from.</summary>
        public string SelectedLocale { get; set; } = string.Empty;

        /// <summary>Adds a locale the lookup can select.</summary>
        public void AddLocale(Locale? locale)
        {
            if (locale == null)
            {
                return;
            }

            _locales.Add(locale);
        }

        /// <summary>Adds a string table, replacing the entries of a table already present.</summary>
        public void AddTable(StringTable? table)
        {
            if (table == null)
            {
                return;
            }

            Dictionary<string, Dictionary<string, string>> tables = TablesFor(table.LocaleIdentifier);

            Dictionary<string, string> entries;
            if (!tables.TryGetValue(table.Name, out Dictionary<string, string>? existing) || existing == null)
            {
                entries = new Dictionary<string, string>();
                tables[table.Name] = entries;
            }
            else
            {
                entries = existing;
            }

            foreach (KeyValuePair<string, string> entry in table.Entries)
            {
                entries[entry.Key] = entry.Value;
            }
        }

        /// <summary>
        /// The locales the lookup of a table falls back to, in the order the
        /// lookup walks them.
        /// </summary>
        public List<string> FallbackChain(string localeIdentifier)
        {
            List<string> chain = new List<string>();
            AddToChain(chain, localeIdentifier);
            Locale? locale = FindLocale(localeIdentifier);
            if (locale != null && !string.IsNullOrEmpty(locale.FallbackLocale))
            {
                AddToChain(chain, locale.FallbackLocale);
            }

            AddToChain(chain, DefaultLocale());
            return chain;
        }

        /// <summary>
        /// Resolves an entry and formats it with the arguments, or returns an
        /// empty string when no locale of the chain holds the key.
        /// </summary>
        public string GetLocalizedString(string table, string key, params object[] args)
        {
            foreach (string locale in FallbackChain(SelectedLocale))
            {
                if (!_tables.TryGetValue(locale, out Dictionary<string, Dictionary<string, string>>? tables) || tables == null)
                {
                    continue;
                }

                if (!tables.TryGetValue(table ?? string.Empty, out Dictionary<string, string> entries))
                {
                    continue;
                }

                if (!entries.TryGetValue(key ?? string.Empty, out string value))
                {
                    continue;
                }

                return Format(value, args, locale);
            }

            return string.Empty;
        }

        /// <summary>Formats a template with the arguments as a Smart String.</summary>
        public string Format(string template, params object[] args)
        {
            return Format(template, args, SelectedLocale);
        }

        /// <summary>Formats a template with the arguments as a Smart String.</summary>
        public static string Format(string template, object[] args, string localeIdentifier)
        {
            if (string.IsNullOrEmpty(template))
            {
                return string.Empty;
            }

            List<string> positional = new List<string>();
            Dictionary<string, string> named = new Dictionary<string, string>();
            SplitArguments(args, positional, named);
            return FormatTemplate(template, positional, named, localeIdentifier);
        }

        private static void SplitArguments(
            object[] args,
            List<string> positional,
            Dictionary<string, string> named)
        {
            if (args == null)
            {
                return;
            }

            foreach (var arg in args)
            {
                if (arg is IDictionary dictionary)
                {
                    foreach (DictionaryEntry entry in dictionary)
                    {
                        named[Convert.ToString(entry.Key, CultureInfo.InvariantCulture)] =
                            FormatArgument(entry.Value);
                    }

                    continue;
                }

                positional.Add(FormatArgument(arg));
            }
        }

        private static string FormatArgument<T>(T value)
        {
            if (value is null)
            {
                return string.Empty;
            }

            if (value is string text)
            {
                return text;
            }

            if (value is IFormattable formattable)
            {
                return formattable.ToString(null, CultureInfo.InvariantCulture);
            }

            return value.ToString();
        }

        private static string FormatTemplate(
            string template,
            List<string> positional,
            Dictionary<string, string> named,
            string localeIdentifier)
        {
            StringBuilder output = new StringBuilder();
            int index = 0;
            while (index < template.Length)
            {
                char current = template[index];
                if (current == '{' && index + 1 < template.Length && template[index + 1] == '{')
                {
                    output.Append('{');
                    index += 2;
                    continue;
                }

                if (current == '}' && index + 1 < template.Length && template[index + 1] == '}')
                {
                    output.Append('}');
                    index += 2;
                    continue;
                }

                if (current == '{')
                {
                    int end = FindPlaceholderEnd(template, index);
                    if (end < 0)
                    {
                        output.Append('{');
                        index++;
                        continue;
                    }

                    output.Append(RenderPlaceholder(
                        template.Substring(index + 1, end - index - 1),
                        positional,
                        named,
                        localeIdentifier));
                    index = end + 1;
                    continue;
                }

                output.Append(current);
                index++;
            }

            return output.ToString();
        }

        private static int FindPlaceholderEnd(string template, int start)
        {
            int depth = 0;
            for (int index = start; index < template.Length; index++)
            {
                if (template[index] == '{')
                {
                    depth++;
                }
                else if (template[index] == '}')
                {
                    depth--;
                    if (depth == 0)
                    {
                        return index;
                    }
                }
            }

            return -1;
        }

        private static string RenderPlaceholder(
            string inner,
            List<string> positional,
            Dictionary<string, string> named,
            string localeIdentifier)
        {
            string name = inner;
            string spec = string.Empty;
            int separator = inner.IndexOf(':', StringComparison.Ordinal);
            if (separator >= 0)
            {
                name = inner.Substring(0, separator).Trim();
                spec = inner.Substring(separator + 1).Trim();
            }
            else
            {
                name = name.Trim();
            }

            string value;
            if (!TryResolveArgument(name, positional, named, out value))
            {
                return "{" + inner + "}";
            }

            if (spec.Length == 0)
            {
                return value;
            }

            if (spec.StartsWith("plural", StringComparison.Ordinal))
            {
                return RenderPlural(name, spec.Substring("plural".Length), value, positional, named, localeIdentifier);
            }

            return "{" + inner + "}";
        }

        private static bool TryResolveArgument(
            string name,
            List<string> positional,
            Dictionary<string, string> named,
            out string value)
        {
            value = string.Empty;
            if (name.Length > 0 && IsDigits(name))
            {
                int index = int.Parse(name, CultureInfo.InvariantCulture);
                if (index < 0 || index >= positional.Count)
                {
                    return false;
                }

                value = positional[index];
                return true;
            }

            return named.TryGetValue(name, out value);
        }

        private static bool IsDigits(string text)
        {
            foreach (char character in text)
            {
                if (character < '0' || character > '9')
                {
                    return false;
                }
            }

            return true;
        }

        private static string RenderPlural(
            string name,
            string body,
            string value,
            List<string> positional,
            Dictionary<string, string> named,
            string localeIdentifier)
        {
            List<KeyValuePair<string, string>> branches = ParsePluralBranches(body.TrimStart(',').Trim());
            if (branches.Count == 0)
            {
                return "{" + name + ":plural}";
            }

            string category = PluralCategory(localeIdentifier, value);
            KeyValuePair<string, string>? chosen = null;
            foreach (KeyValuePair<string, string> branch in branches)
            {
                if (branch.Key == category)
                {
                    chosen = branch;
                    break;
                }
            }

            if (chosen == null)
            {
                foreach (KeyValuePair<string, string> branch in branches)
                {
                    if (branch.Key == "other")
                    {
                        chosen = branch;
                        break;
                    }
                }
            }

            if (chosen == null)
            {
                chosen = branches[0];
            }

            string replaced = chosen.Value.Value.Replace("#", value, StringComparison.Ordinal);
            return FormatTemplate(replaced, positional, named, localeIdentifier);
        }

        private static List<KeyValuePair<string, string>> ParsePluralBranches(string text)
        {
            List<KeyValuePair<string, string>> branches = new List<KeyValuePair<string, string>>();
            int index = 0;
            while (index < text.Length)
            {
                while (index < text.Length && char.IsWhiteSpace(text[index]))
                {
                    index++;
                }

                int start = index;
                while (index < text.Length && !char.IsWhiteSpace(text[index]) && text[index] != '{')
                {
                    index++;
                }

                string category = text.Substring(start, index - start);
                while (index < text.Length && char.IsWhiteSpace(text[index]))
                {
                    index++;
                }

                if (index >= text.Length || text[index] != '{')
                {
                    break;
                }

                int bodyStart = index + 1;
                int depth = 1;
                index++;
                while (index < text.Length && depth > 0)
                {
                    if (text[index] == '{')
                    {
                        depth++;
                    }
                    else if (text[index] == '}')
                    {
                        depth--;
                    }

                    index++;
                }

                int bodyEnd = depth == 0 ? index - 1 : index;
                if (category.Length > 0)
                {
                    branches.Add(new KeyValuePair<string, string>(
                        category,
                        text.Substring(bodyStart, bodyEnd - bodyStart)));
                }
            }

            return branches;
        }

        /// <summary>
        /// The plural category of a value. English uses the cardinal rule of
        /// the ICU plural rules, where one is the whole number one and every
        /// other value is other. Every other locale uses the same numeric
        /// fallback until its own plural rules are supplied.
        /// </summary>
        public static string PluralCategory(string localeIdentifier, string value)
        {
            string trimmed = (value ?? string.Empty).Trim();
            double number;
            if (!double.TryParse(trimmed, NumberStyles.Float, CultureInfo.InvariantCulture, out number))
            {
                return "other";
            }

            bool hasFraction = trimmed.Contains('.', StringComparison.Ordinal)
                || trimmed.Contains('e', StringComparison.Ordinal)
                || trimmed.Contains('E', StringComparison.Ordinal);
            if (Language(localeIdentifier) == "en")
            {
                return number == 1.0 && !hasFraction ? "one" : "other";
            }

            return number == 1.0 ? "one" : "other";
        }

        private static string Language(string localeIdentifier)
        {
            string trimmed = (localeIdentifier ?? string.Empty).Trim();
            int separator = trimmed.IndexOfAny(new[] { '-', '_' });
            if (separator <= 0)
            {
                return trimmed;
            }

            return trimmed.Substring(0, separator);
        }

        private Dictionary<string, Dictionary<string, string>> TablesFor(string localeIdentifier)
        {
            if (_tables.TryGetValue(localeIdentifier, out Dictionary<string, Dictionary<string, string>>? found) && found != null)
            {
                return found;
            }

            Dictionary<string, Dictionary<string, string>> created =
                new Dictionary<string, Dictionary<string, string>>();
            _tables[localeIdentifier] = created;
            return created;
        }

        private void AddToChain(List<string> chain, string localeIdentifier)
        {
            string trimmed = (localeIdentifier ?? string.Empty).Trim();
            if (trimmed.Length == 0 || chain.Contains(trimmed))
            {
                return;
            }

            chain.Add(trimmed);
            string parent = Language(trimmed);
            if (parent != trimmed && !chain.Contains(parent))
            {
                chain.Add(parent);
            }
        }

        private string DefaultLocale()
        {
            foreach (Locale locale in _locales)
            {
                if (string.IsNullOrEmpty(locale.FallbackLocale))
                {
                    return locale.Identifier;
                }
            }

            return _locales.Count > 0 ? _locales[0].Identifier : string.Empty;
        }

        private Locale? FindLocale(string localeIdentifier)
        {
            foreach (Locale locale in _locales)
            {
                if (locale.Identifier == localeIdentifier)
                {
                    return locale;
                }
            }

            return null;
        }
    }
}
