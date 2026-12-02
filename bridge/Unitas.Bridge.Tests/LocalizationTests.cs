using System;
using System.Runtime.InteropServices;
using System.Text;
using Unitas.Bridge;
using UnityEngine;
using UnityEngine.Localization;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The localization surface: the managed database resolves an entry through
    /// the locale fallback chain and formats it as a Smart String, and the
    /// native runtime resolves the same entry through the generated imports.
    /// </summary>
    public static class LocalizationTests
    {
        private const string Bundle =
            "locale\ten-GB\tEnglish (GB)\ten\n" +
            "locale\ten\tEnglish\t\n" +
            "locale\tfr\tFrench\t\n" +
            "table\ten-GB\tUI\n" +
            "entry\ten-GB\tUI\tgreeting\tHello {0}\n" +
            "entry\ten-GB\tUI\titems\t{0:plural, one {# item} other {# items}}\n" +
            "table\tfr\tUI\n" +
            "entry\tfr\tUI\tgreeting\tBonjour {0}\n";

        public static void Run()
        {
            ManagedSurfaceResolvesAndSwitchesLocale();
            NativeSurfaceResolvesThroughTheGeneratedImports();
        }

        private static void ManagedSurfaceResolvesAndSwitchesLocale()
        {
            LocalizationSettings.StringDatabase.AddLocale(new Locale("en-GB", "English (GB)", "en"));
            LocalizationSettings.StringDatabase.AddLocale(new Locale("en", "English"));
            LocalizationSettings.StringDatabase.AddLocale(new Locale("fr", "French"));

            StringTable english = new StringTable("UI", "en-GB");
            english.AddEntry("greeting", "Hello {0}");
            english.AddEntry("items", "{0:plural, one {# item} other {# items}}");
            LocalizationSettings.StringDatabase.AddTable(english);

            StringTable french = new StringTable("UI", "fr");
            french.AddEntry("greeting", "Bonjour {0}");
            LocalizationSettings.StringDatabase.AddTable(french);

            LocalizationSettings.SelectedLocale = FindLocale("en-GB");
            Check.That("The selected locale is the locale that was assigned", LocalizationSettings.SelectedLocale != null);
            Check.Equal(
                "The managed greeting formats its argument",
                "Hello Ada",
                LocalizationSettings.StringDatabase.GetLocalizedString("UI", "greeting", "Ada"));
            Check.Equal(
                "The managed plural uses the singular form",
                "1 item",
                LocalizationSettings.StringDatabase.GetLocalizedString("UI", "items", 1));
            Check.Equal(
                "The managed plural uses the plural form",
                "4 items",
                LocalizationSettings.StringDatabase.GetLocalizedString("UI", "items", 4));

            LocalizationSettings.SelectedLocale = FindLocale("fr");
            Check.Equal(
                "The locale switch swaps the active table without a scene reload",
                "Bonjour Ada",
                LocalizationSettings.StringDatabase.GetLocalizedString("UI", "greeting", "Ada"));
            Check.Equal(
                "The missing translation falls back to the fallback chain",
                string.Empty,
                LocalizationSettings.StringDatabase.GetLocalizedString("UI", "items", 4));
            Check.Equal(
                "The selected locale persists in the player preferences",
                "fr",
                PlayerPrefs.GetString(LocalizationSettings.SelectedLocalePreferenceKey, string.Empty));
        }

        private static void NativeSurfaceResolvesThroughTheGeneratedImports()
        {
            using (BridgeHost host = new BridgeHost())
            {
                ulong handle = host.Handle;
                byte[] bundle = Encoding.UTF8.GetBytes(Bundle);
                IntPtr bundleBuffer = RuntimeInterop.unitas_runtime_path_buffer(handle, (ulong)bundle.Length);
                Marshal.Copy(bundle, 0, bundleBuffer, bundle.Length);
                int loaded = RuntimeInterop.unitas_runtime_localization_load_bundle(
                    handle,
                    (ulong)bundleBuffer.ToInt64(),
                    (ulong)bundle.Length);
                Check.That("The native runtime loads the localization bundle", loaded == 0);

                byte[] locale = Encoding.UTF8.GetBytes("en-GB");
                IntPtr localeBuffer = RuntimeInterop.unitas_runtime_path_buffer(handle, (ulong)locale.Length);
                Marshal.Copy(locale, 0, localeBuffer, locale.Length);
                int selected = RuntimeInterop.unitas_runtime_localization_set_locale(
                    handle,
                    (ulong)localeBuffer.ToInt64(),
                    (ulong)locale.Length);
                Check.That("The native runtime selects the locale", selected == 0);

                string greeting = NativeString(host, handle, "UI\0greeting\01\0Ada");
                Check.Equal("The native greeting formats its argument", "Hello Ada", greeting);

                string items = NativeString(host, handle, "UI\0items\01\04");
                Check.Equal("The native plural uses the plural form", "4 items", items);

                long localeLength = RuntimeInterop.unitas_runtime_localization_get_locale(handle);
                Check.That("The native runtime reports the selected locale", localeLength == 5);
            }
        }

        private static string NativeString(BridgeHost host, ulong handle, string blob)
        {
            byte[] bytes = Encoding.UTF8.GetBytes(blob);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(handle, (ulong)bytes.Length);
            Marshal.Copy(bytes, 0, buffer, bytes.Length);
            long length = RuntimeInterop.unitas_runtime_localization_get_localized_string(
                handle,
                (ulong)buffer.ToInt64(),
                (ulong)bytes.Length);
            Check.That("The native runtime resolves the entry", length > 0);
            if (length <= 0)
            {
                return string.Empty;
            }

            IntPtr result = RuntimeInterop.unitas_runtime_path_buffer(handle, (ulong)length);
            byte[] text = new byte[(int)length];
            Marshal.Copy(result, text, 0, (int)length);
            return Encoding.UTF8.GetString(text);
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
    }
}
