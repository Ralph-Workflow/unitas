using System;

namespace UnityEngine.Localization
{
    /// <summary>
    /// The selected locale and the database the localized strings come from.
    /// </summary>
    public static class LocalizationSettings
    {
        /// <summary>The player preference the selected locale persists in.</summary>
        public const string SelectedLocalePreferenceKey = "UnityEngine.LocalizationSettings.SelectedLocale";

        private static readonly LocalizationDatabase Database = new LocalizationDatabase();
        private static Locale? _selectedLocale;

        /// <summary>Raised once after the selected locale changed.</summary>
        public static event Action<Locale?>? SelectedLocaleChanged;

        /// <summary>The database the localized strings come from.</summary>
        public static LocalizationDatabase StringDatabase => Database;

        /// <summary>
        /// The selected locale. Assigning it swaps the active table of every
        /// lookup at once, without a scene reload, and persists the choice in
        /// the player preferences.
        /// </summary>
        public static Locale? SelectedLocale
        {
            get
            {
                if (_selectedLocale == null)
                {
                    _selectedLocale = RestoreSelectedLocale();
                }

                return _selectedLocale;
            }

            set
            {
                _selectedLocale = value;
                if (value != null)
                {
                    Database.SelectedLocale = value.Identifier;
                    PlayerPrefs.SetString(SelectedLocalePreferenceKey, value.Identifier);
                    PlayerPrefs.Save();
                }

                SelectedLocaleChanged?.Invoke(value);
            }
        }

        private static Locale? RestoreSelectedLocale()
        {
            string stored = PlayerPrefs.GetString(SelectedLocalePreferenceKey, string.Empty);
            foreach (Locale locale in Database.AvailableLocales)
            {
                if (locale.Identifier == stored)
                {
                    Database.SelectedLocale = locale.Identifier;
                    return locale;
                }
            }

            if (Database.AvailableLocales.Count == 0)
            {
                return null;
            }

            Locale fallback = Database.AvailableLocales[0];
            Database.SelectedLocale = fallback.Identifier;
            return fallback;
        }
    }
}
