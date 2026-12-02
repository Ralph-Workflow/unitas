using System;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    public static class TextMetricsTests
    {
        private const ulong TextObjectId = 70707UL;
        private const float NativeResolvedFontSize = 17.6f;
        private const float NativeLayoutWidth = 320.25f;
        private const string MissingGlyphDiagnostic = "missing glyph \uE000 in family 'Inter'";

        public static void Run()
        {
            ProviderAnswersWithNativeMetrics();
            WithoutAnAnswerTheManagedFallbacksAnswer();
            MissingGlyphDiagnosticComesFromTheProvider();
            BestFitSettersPushTheWholeConfiguration();
        }

        private static void ProviderAnswersWithNativeMetrics()
        {
            IUiProvider? previous = Ui.Provider;
            RecordingUiProvider provider = new RecordingUiProvider
            {
                AnswersMetrics = true,
                NativeResolvedFontSize = NativeResolvedFontSize,
                NativeLayoutWidth = NativeLayoutWidth,
            };
            GameObject owner = new GameObject("MetricsLabel");
            try
            {
                Ui.Provider = provider;
                owner.AssignNativeEntityId(TextObjectId);
                Text label = owner.AddComponent<Text>();
                Check.That("The text component attaches to its game object", label != null);
                if (label == null)
                {
                    return;
                }

                label.fontSize = 30;
                label.bestFit = true;
                label.resizeTextMin = 12;
                label.resizeTextMax = 20;

                Check.Equal(
                    "The native resolved font size wins over the managed clamp",
                    18,
                    label.resolvedFontSize);
                Check.That("The native layout width is positive", label.layoutWidth > 0f);
                Check.Equal(
                    "The native layout width reaches the managed text",
                    NativeLayoutWidth,
                    label.layoutWidth);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        private static void WithoutAnAnswerTheManagedFallbacksAnswer()
        {
            IUiProvider? previous = Ui.Provider;
            GameObject owner = new GameObject("FallbackLabel");
            try
            {
                owner.AssignNativeEntityId(TextObjectId);
                Text label = owner.AddComponent<Text>();
                Check.That("The text component attaches to its game object", label != null);
                if (label == null)
                {
                    return;
                }

                label.fontSize = 30;

                Ui.Provider = null;
                Check.Equal(
                    "Without a provider the authored font size answers",
                    30,
                    label.resolvedFontSize);
                Check.Equal(
                    "Without a provider the layout width stays zero",
                    0f,
                    label.layoutWidth);

                label.bestFit = true;
                label.resizeTextMin = 12;
                label.resizeTextMax = 20;
                Check.Equal(
                    "Without a provider the best-fit clamp answers",
                    20,
                    label.resolvedFontSize);

                Ui.Provider = new RecordingUiProvider();
                Check.Equal(
                    "A provider that cannot answer falls back to the best-fit clamp",
                    20,
                    label.resolvedFontSize);
                Check.Equal(
                    "A provider that cannot answer leaves the layout width at zero",
                    0f,
                    label.layoutWidth);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        private static void MissingGlyphDiagnosticComesFromTheProvider()
        {
            IUiProvider? previous = Ui.Provider;
            RecordingUiProvider provider = new RecordingUiProvider
            {
                AnswersMissingGlyph = true,
                MissingGlyphDiagnostic = MissingGlyphDiagnostic,
            };
            GameObject owner = new GameObject("GlyphLabel");
            try
            {
                Ui.Provider = provider;
                owner.AssignNativeEntityId(TextObjectId);
                Text label = owner.AddComponent<Text>();
                Check.That("The text component attaches to its game object", label != null);
                if (label == null)
                {
                    return;
                }

                Check.Equal(
                    "The provider diagnostic reaches the managed text",
                    MissingGlyphDiagnostic,
                    label.lastFallbackDiagnostic);
                Check.That(
                    "The diagnostic names the private-use character",
                    label.lastFallbackDiagnostic.Contains('\uE000', StringComparison.Ordinal));

                provider.AnswersMissingGlyph = false;
                Check.Equal(
                    "A provider without a diagnostic answers the empty string",
                    string.Empty,
                    label.lastFallbackDiagnostic);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        private static void BestFitSettersPushTheWholeConfiguration()
        {
            IUiProvider? previous = Ui.Provider;
            RecordingUiProvider provider = new RecordingUiProvider();
            GameObject owner = new GameObject("BestFitLabel");
            try
            {
                Ui.Provider = provider;
                owner.AssignNativeEntityId(TextObjectId);
                Text label = owner.AddComponent<Text>();
                Check.That("The text component attaches to its game object", label != null);
                if (label == null)
                {
                    return;
                }

                label.bestFit = true;
                Check.Equal("The best-fit setter reaches the provider once", 1, provider.BestFitCallCount);
                Check.That("The best-fit setter carries the native object id", provider.BestFitObjectId == TextObjectId);
                Check.That("The best-fit setter carries the enabled flag", provider.BestFitEnabled);
                Check.Equal("The best-fit setter carries the minimum size", 10f, provider.BestFitMin);
                Check.Equal("The best-fit setter carries the maximum size", 40f, provider.BestFitMax);

                label.resizeTextMin = 14;
                Check.Equal("The minimum size setter reaches the provider again", 2, provider.BestFitCallCount);
                Check.That("The minimum size setter keeps the enabled flag", provider.BestFitEnabled);
                Check.Equal("The minimum size setter carries the minimum size", 14f, provider.BestFitMin);
                Check.Equal("The minimum size setter carries the maximum size", 40f, provider.BestFitMax);

                label.resizeTextMax = 28;
                Check.Equal("The maximum size setter reaches the provider again", 3, provider.BestFitCallCount);
                Check.That("The maximum size setter keeps the enabled flag", provider.BestFitEnabled);
                Check.Equal("The maximum size setter carries the minimum size", 14f, provider.BestFitMin);
                Check.Equal("The maximum size setter carries the maximum size", 28f, provider.BestFitMax);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        private sealed class RecordingUiProvider : IUiProvider
        {
            public bool AnswersMetrics { get; set; }

            public float NativeResolvedFontSize { get; set; }

            public float NativeLayoutWidth { get; set; }

            public bool AnswersMissingGlyph { get; set; }

            public string MissingGlyphDiagnostic { get; set; } = string.Empty;

            public int BestFitCallCount { get; private set; }

            public ulong BestFitObjectId { get; private set; }

            public bool BestFitEnabled { get; private set; }

            public float BestFitMin { get; private set; }

            public float BestFitMax { get; private set; }

            public int SetText(ulong objectId, string text)
            {
                return 0;
            }

            public int SetTextStyle(ulong objectId, float fontSize, Color color)
            {
                return 0;
            }

            public int SetTextLayout(
                ulong objectId,
                TextAnchor alignment,
                HorizontalWrapMode horizontalOverflow,
                VerticalWrapMode verticalOverflow,
                float lineSpacing)
            {
                return 0;
            }

            public bool TryGetTextMetrics(
                ulong objectId,
                out float resolvedFontSize,
                out float layoutWidth)
            {
                resolvedFontSize = NativeResolvedFontSize;
                layoutWidth = NativeLayoutWidth;
                return AnswersMetrics;
            }

            public bool TryGetTextMissingGlyph(ulong objectId, out string diagnostic)
            {
                diagnostic = MissingGlyphDiagnostic;
                return AnswersMissingGlyph;
            }

            public int SetTextBestFit(ulong objectId, bool enabled, float min, float max)
            {
                BestFitCallCount++;
                BestFitObjectId = objectId;
                BestFitEnabled = enabled;
                BestFitMin = min;
                BestFitMax = max;
                return 0;
            }

            public bool IsPointerOver()
            {
                return false;
            }

            public int PollPointerEvents(ulong[] events)
            {
                return 0;
            }
        }
    }
}
