using System;
using System.IO;
using System.Runtime.InteropServices;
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
        private const string LabelObjectName = "MissingGlyphLabel";
        private const string NormalLabelText = "Score 0";
        private const double FrameSeconds = 0.016;

        public static void Run()
        {
            ProviderAnswersWithNativeMetrics();
            WithoutAnAnswerTheManagedFallbacksAnswer();
            MissingGlyphDiagnosticComesFromTheProvider();
            BestFitSettersPushTheWholeConfiguration();
            NativeDiagnosticFollowsTheTextTransition();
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

        /// The diagnostic the runtime computes for the text it holds now: a
        /// private-use character names itself and the diagnostic clears when the
        /// text returns to renderable content.
        private static void NativeDiagnosticFollowsTheTextTransition()
        {
            string? libraryPath = Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY");
            if (!RuntimeLibraryExports(libraryPath, "unitas_runtime_ui_text_missing_glyph_get"))
            {
                Console.WriteLine(
                    "DEFERRED: The missing-glyph diagnostic follows the live text — the runtime library at "
                    + (libraryPath ?? "<default library search path>")
                    + " does not export unitas_runtime_ui_text_missing_glyph_get; rebuild it with: cargo build -p unitas-runtime");
                return;
            }

            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_text_metrics_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "text_metrics.unity");
            File.WriteAllText(scenePath, LabelSceneYaml);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(FrameSeconds);

                    GameObject? owner = GameObject.Find(LabelObjectName);
                    Check.That("The scene label exists once the scene loads", owner != null);
                    if (owner == null)
                    {
                        return;
                    }

                    Text? label = owner.GetComponent<Text>();
                    Check.That("The scene label carries a managed text", label != null);
                    if (label == null)
                    {
                        return;
                    }

                    Check.That("The scene label binds to the native scene object", label.NativeObjectId != 0UL);
                    Check.Equal(
                        "The authored text reports no missing glyph",
                        string.Empty,
                        label.lastFallbackDiagnostic);

                    label.text = "\uE000";
                    string diagnostic = label.lastFallbackDiagnostic;
                    Console.WriteLine("DIAG native missing-glyph diagnostic: " + diagnostic);
                    Check.That(
                        "The diagnostic names the private-use character the runtime holds",
                        diagnostic.Contains('\uE000', StringComparison.Ordinal));

                    label.text = NormalLabelText;
                    Check.Equal(
                        "The diagnostic clears when the text returns to renderable content",
                        string.Empty,
                        label.lastFallbackDiagnostic);
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static bool RuntimeLibraryExports(string? libraryPath, string exportName)
        {
            if (!string.IsNullOrEmpty(libraryPath) && NativeLibrary.TryLoad(libraryPath, out IntPtr loaded))
            {
                return NativeLibrary.TryGetExport(loaded, exportName, out _);
            }

            return NativeLibrary.TryLoad("unitas_runtime", out IntPtr fallback)
                && NativeLibrary.TryGetExport(fallback, exportName, out _);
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

        /// A canvas with one label, the shape the runtime reads a text
        /// element from.
        private const string LabelSceneYaml = @"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject:
  m_Name: HudCanvas
  m_Layer: 5
--- !u!4 &2
Transform:
  m_GameObject: {fileID: 1}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!224 &3
RectTransform:
  m_GameObject: {fileID: 1}
  m_Father: {fileID: 0}
  m_AnchorMin: {x: 0, y: 0}
  m_AnchorMax: {x: 1, y: 1}
  m_AnchoredPosition: {x: 0, y: 0}
  m_SizeDelta: {x: 0, y: 0}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!223 &4
Canvas:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_RenderMode: 0
  m_SortingOrder: 0
--- !u!1 &10
GameObject:
  m_Name: MissingGlyphLabel
  m_Layer: 5
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 2}
--- !u!224 &12
RectTransform:
  m_GameObject: {fileID: 10}
  m_Father: {fileID: 3}
  m_AnchorMin: {x: 0, y: 1}
  m_AnchorMax: {x: 0, y: 1}
  m_AnchoredPosition: {x: 16, y: -12}
  m_SizeDelta: {x: 320, y: 28}
  m_Pivot: {x: 0, y: 1}
--- !u!114 &13
MonoBehaviour:
  m_GameObject: {fileID: 10}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}
  m_Text: Score 0
  m_FontSize: 18
  m_Color: {r: 1, g: 1, b: 1, a: 1}
";
    }
}
