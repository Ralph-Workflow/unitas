using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Localization;

namespace Unitas.Samples.PresentationProbe
{
    public class ProbeLocalization : MonoBehaviour
    {
        private const string Table = "ProbeTable";
        private const string EnglishLocale = "en";
        private const string FrenchLocale = "fr";

        private new void Start()
        {
            Debug.Log("[probe] locale " + CurrentLocale());
            Locale? english = FindLocale(EnglishLocale);
            Locale? french = FindLocale(FrenchLocale);
            if (english == null || french == null)
            {
                Debug.Log("[probe] locales missing");
                return;
            }

            LocalizationSettings.SelectedLocale = english;
            Debug.Log("[probe] positional " + LocalizationSettings.StringDatabase.GetLocalizedString(Table, "greeting.positional", "Probe"));
            Debug.Log("[probe] named " + LocalizationSettings.StringDatabase.GetLocalizedString(Table, "greeting.named", new Dictionary<string, object> { { "name", "Probe" } }));
            Debug.Log("[probe] plural " + LocalizationSettings.StringDatabase.GetLocalizedString(Table, "greeting.plural", new Dictionary<string, object> { { "count", 2 } }));
            Debug.Log("[probe] fallback " + LocalizationSettings.StringDatabase.GetLocalizedString(Table, "greeting.fallback"));
            LocalizationSettings.SelectedLocale = french;
            Debug.Log("[probe] switched " + CurrentLocale());
            Debug.Log("[probe] localized " + LocalizationSettings.StringDatabase.GetLocalizedString(Table, "greeting.positional", "Probe"));
        }

        private static Locale? FindLocale(string identifier)
        {
            foreach (Locale locale in LocalizationSettings.StringDatabase.AvailableLocales)
            {
                if (locale.Identifier == identifier)
                {
                    return locale;
                }
            }

            return null;
        }

        private static string CurrentLocale()
        {
            Locale? locale = LocalizationSettings.SelectedLocale;
            return locale == null ? "none" : locale.Identifier;
        }
    }
}
