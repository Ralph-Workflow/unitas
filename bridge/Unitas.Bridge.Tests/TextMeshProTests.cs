using System;
using System.IO;
using TMPro;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    public static class TextMeshProTests
    {
        private const ulong TmpObjectId = 4242UL;
        private const double FrameSeconds = 0.016;
        private const string LabelObjectName = "ScoreLabel";
        private const string EmptySceneYaml = @"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject:
  m_Name: Bootstrap
  m_Layer: 0
--- !u!4 &2
Transform:
  m_GameObject: {fileID: 1}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
";

        public static void Run()
        {
            TmpSettersReachTheProvider();
            LegacyAndTmpTextShareOneProvider();
            RichTextReachesTheNativeTextEngine();
            AttachedTmpBindsNativeTextItem();
            OverflowModeReachesTheProvider();
            TmpTextInfoAndPreferredMetricsReflectNativeAbi();
        }

        private static void TmpSettersReachTheProvider()
        {
            IUiProvider? previous = Ui.Provider;
            CapturingUiProvider provider = new CapturingUiProvider();
            GameObject owner = new GameObject("TmpLabel");
            try
            {
                Ui.Provider = provider;
                owner.AssignNativeEntityId(TmpObjectId);
                TextMeshProUGUI label = owner.AddComponent<TextMeshProUGUI>();
                Check.That("The TextMeshPro component attaches to its game object", label != null);
                if (label == null)
                {
                    return;
                }

                label.text = "Score <b>10</b>";
                Check.Equal("The TMP text setter reaches the provider once", 1, provider.TextCallCount);
                Check.Equal("The TMP text setter carries the text", "Score <b>10</b>", provider.ObservedText);
                Check.That("The TMP text setter carries the native object id", provider.ObservedTextObjectId == TmpObjectId);

                label.fontSize = 24f;
                Check.Equal("The TMP font size setter reaches the provider once", 1, provider.StyleCallCount);
                Check.Equal("The TMP font size setter carries the size", 24f, provider.ObservedFontSize);
                Check.That("The TMP font size setter carries the native object id", provider.ObservedStyleObjectId == TmpObjectId);

                label.color = new Color(0.25f, 0.5f, 0.75f, 1f);
                Check.Equal("The TMP color setter reaches the provider again", 2, provider.StyleCallCount);
                Check.Equal("The TMP color setter carries the colour red", 0.25f, provider.ObservedColor.r);
                Check.Equal("The TMP color setter carries the colour green", 0.5f, provider.ObservedColor.g);
                Check.Equal("The TMP color setter carries the colour blue", 0.75f, provider.ObservedColor.b);
                Check.Equal("The TMP color setter carries the colour alpha", 1f, provider.ObservedColor.a);
                Check.Equal("The TMP color setter keeps the font size", 24f, provider.ObservedFontSize);

                label.alignment = TextAnchor.MiddleCenter;
                Check.Equal("The TMP alignment setter reaches the provider once", 1, provider.LayoutCallCount);
                Check.That("The TMP alignment setter carries the alignment", provider.ObservedAlignment == TextAnchor.MiddleCenter);
                Check.That("The TMP alignment setter carries the native object id", provider.ObservedLayoutObjectId == TmpObjectId);

                Font font = new Font("Inter");
                font.data = new byte[] { 0x00, 0x01, 0x02 };
                label.font = font;
                Check.Equal("The TMP font setter registers the font once", 1, provider.RegisterFontCallCount);
                Check.Equal("The TMP font setter registers the family", "Inter", provider.ObservedRegisteredFamily);
                Check.Equal("The TMP font setter reaches the provider once", 1, provider.FontCallCount);
                Check.Equal("The TMP font setter carries the family", "Inter", provider.ObservedFontFamily);
                Check.That("The TMP font setter carries the native object id", provider.ObservedFontObjectId == TmpObjectId);

                label.richText = true;
                Check.Equal("The TMP rich text setter reaches the provider once", 1, provider.RichTextCallCount);
                Check.That("The TMP rich text setter carries the flag", provider.ObservedRichText);
                Check.That("The TMP rich text setter carries the native object id", provider.ObservedRichTextObjectId == TmpObjectId);

                label.richText = false;
                Check.Equal("The TMP rich text setter reaches the provider again", 2, provider.RichTextCallCount);
                Check.That("The TMP rich text setter carries the cleared flag", !provider.ObservedRichText);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        private static void LegacyAndTmpTextShareOneProvider()
        {
            IUiProvider? previous = Ui.Provider;
            CapturingUiProvider provider = new CapturingUiProvider();
            GameObject owner = new GameObject("SharedTextLabel");
            try
            {
                Ui.Provider = provider;
                owner.AssignNativeEntityId(TmpObjectId);
                Text legacy = owner.AddComponent<Text>();
                TextMeshProUGUI tmp = owner.AddComponent<TextMeshProUGUI>();
                Check.That("The legacy uGUI text attaches to its game object", legacy != null);
                Check.That("The TextMeshPro text attaches to its game object", tmp != null);
                if (legacy == null || tmp == null)
                {
                    return;
                }

                legacy.richText = true;
                Check.Equal("The legacy uGUI text reaches the provider once", 1, provider.RichTextCallCount);
                Check.That("The legacy uGUI text carries the flag", provider.ObservedRichText);

                tmp.richText = false;
                Check.Equal("The TextMeshPro text reaches the same provider", 2, provider.RichTextCallCount);
                Check.That("The TextMeshPro text carries the cleared flag", !provider.ObservedRichText);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        private static void RichTextReachesTheNativeTextEngine()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_tmp_rich_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "tmp_rich.unity");
            File.WriteAllText(scenePath, TmpUiSceneYaml);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(FrameSeconds);

                    IUiProvider? provider = Ui.Provider;
                    Check.That("The bridge host installs the native uGUI provider", provider != null);
                    Check.That("The bridge provider forwards the rich text flag", provider is IRichTextUiProvider);
                    IRichTextUiProvider? rich = provider as IRichTextUiProvider;
                    if (provider == null || rich == null)
                    {
                        return;
                    }

                    GameObject? label = GameObject.Find(LabelObjectName);
                    TextMeshProUGUI? text = label != null ? label.GetComponent<TextMeshProUGUI>() : null;
                    Check.That("The scene label object carries a managed TextMeshProUGUI", text != null);
                    if (text == null)
                    {
                        return;
                    }

                    Check.That("The scene label object is bound to the native scene object", text.NativeObjectId != 0UL);
                    Check.Equal(
                        "The imported TextMeshProUGUI text reaches the native text engine",
                        0,
                        provider.SetText(text.NativeObjectId, "Score <b>10</b>"));
                    Check.Equal(
                        "The imported TextMeshProUGUI style reaches the native text engine",
                        0,
                        provider.SetTextStyle(text.NativeObjectId, 22f, new Color(0.2f, 0.4f, 0.6f, 1f)));
                    Check.Equal(
                        "The imported TextMeshProUGUI layout reaches the native text engine",
                        0,
                        provider.SetTextLayout(
                            text.NativeObjectId,
                            TextAnchor.MiddleCenter,
                            HorizontalWrapMode.Overflow,
                            VerticalWrapMode.Overflow,
                            1f));
                    Check.Equal(
                        "The imported TextMeshProUGUI font reaches the native text engine",
                        0,
                        provider.SetTextFont(text.NativeObjectId, string.Empty));
                    Check.Equal(
                        "The rich text flag reaches the native text engine",
                        0,
                        rich.SetTextRichText(text.NativeObjectId, true));
                    Check.Equal(
                        "The imported TextMeshProUGUI enabled state reaches the native text engine",
                        0,
                        provider.SetActiveEnabled(text.NativeObjectId, true));
                    Check.Equal(
                        "The native text engine refuses an unknown text object",
                        -4,
                        rich.SetTextRichText(999999UL, true));
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void TmpTextInfoAndPreferredMetricsReflectNativeAbi()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_tmp_textinfo_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "tmp_textinfo.unity");
            File.WriteAllText(scenePath, EmptySceneYaml);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(FrameSeconds);

                    GameObject owner = new GameObject("TmpTextInfoLabel");
                    TextMeshProUGUI label = owner.AddComponent<TextMeshProUGUI>();
                    Check.That("AddComponent attaches TextMeshProUGUI for textInfo", label != null);
                    if (label == null)
                    {
                        return;
                    }

                    label.fontSize = 20f;
                    label.text = "Hello world\nSecond line";
                    host.Tick(FrameSeconds);

                    TMP_TextInfo info = label.textInfo;
                    Check.That("TMP_Text.textInfo is non-null", info != null);
                    if (info == null)
                    {
                        return;
                    }

                    Check.Equal("TMP textInfo characterCount matches native ABI", 23, info.characterCount);
                    Check.Equal("TMP textInfo wordCount matches native ABI", 4, info.wordCount);
                    Check.Equal("TMP textInfo lineCount matches native ABI", 2, info.lineCount);
                    Check.That("TMP preferredWidth is positive for non-empty text", label.preferredWidth > 0f);
                    Check.Equal("TMP preferredHeight reflects resolvedFontSize * lineCount", 40f, label.preferredHeight);
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void OverflowModeReachesTheProvider()
        {
            IUiProvider? previous = Ui.Provider;
            CapturingUiProvider provider = new CapturingUiProvider();
            GameObject owner = new GameObject("TmpOverflowLabel");
            try
            {
                Ui.Provider = null;
                owner.AssignNativeEntityId(TmpObjectId);
                TextMeshProUGUI label = owner.AddComponent<TextMeshProUGUI>();
                Check.That("The TextMeshPro component attaches to its game object", label != null);
                if (label == null)
                {
                    return;
                }

                label.overflowMode = TextOverflowModes.Ellipsis;
                Check.That(
                    "The TMP overflow mode caches without a provider",
                    label.overflowMode == TextOverflowModes.Ellipsis);
                Check.Equal(
                    "The TMP overflow mode without a provider sends no layout",
                    0,
                    provider.LayoutCallCount);

                Ui.Provider = provider;
                label.overflowMode = TextOverflowModes.Ellipsis;
                Check.Equal("The TMP overflow mode reaches the provider once", 1, provider.LayoutCallCount);
                Check.Equal(
                    "The TMP overflow mode carries the ellipsis transport value",
                    2,
                    (int)provider.ObservedVerticalOverflow);
                Check.That(
                    "The TMP overflow mode carries the native object id",
                    provider.ObservedLayoutObjectId == TmpObjectId);

                label.overflowMode = TextOverflowModes.Truncate;
                Check.Equal("The TMP overflow mode reaches the provider again", 2, provider.LayoutCallCount);
                Check.Equal(
                    "The TMP truncate overflow mode carries the truncate transport value",
                    0,
                    (int)provider.ObservedVerticalOverflow);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        private static void AttachedTmpBindsNativeTextItem()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_tmp_attached_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "tmp_attached.unity");
            File.WriteAllText(scenePath, EmptySceneYaml);
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(FrameSeconds);

                    IUiProvider? provider = Ui.Provider;
                    Check.That("The bridge host installs the native uGUI provider for attached TMP", provider != null);
                    Check.That("The bridge provider exposes rich text for attached TMP", provider is IRichTextUiProvider);
                    IRichTextUiProvider? rich = provider as IRichTextUiProvider;
                    if (provider == null || rich == null)
                    {
                        return;
                    }

                    GameObject owner = new GameObject("AttachedTmpLabel");
                    Check.That("The attached TMP owner receives a native entity", owner.NativeEntityId != 0UL);

                    TextMeshProUGUI label = owner.AddComponent<TextMeshProUGUI>();
                    Check.That("AddComponent attaches TextMeshProUGUI", label != null);
                    if (label == null)
                    {
                        return;
                    }

                    Check.That("Attached TextMeshProUGUI binds a nonzero native item", label.NativeObjectId != 0UL);
                    Check.That(
                        "Attached TextMeshProUGUI reuses the owner native entity",
                        label.NativeObjectId == owner.NativeEntityId);

                    label.text = "Attached <b>TMP</b>";
                    Check.Equal(
                        "Attached TMP text mutation reaches the native text engine",
                        0,
                        provider.SetText(label.NativeObjectId, "Attached <b>TMP</b>"));

                    label.fontSize = 28f;
                    label.color = new Color(1f, 0.5f, 0.25f, 1f);
                    Check.Equal(
                        "Attached TMP style mutation reaches the native text engine",
                        0,
                        provider.SetTextStyle(label.NativeObjectId, 28f, new Color(1f, 0.5f, 0.25f, 1f)));

                    label.alignment = TextAnchor.LowerRight;
                    Check.Equal(
                        "Attached TMP layout mutation reaches the native text engine",
                        0,
                        provider.SetTextLayout(
                            label.NativeObjectId,
                            TextAnchor.LowerRight,
                            HorizontalWrapMode.Overflow,
                            VerticalWrapMode.Overflow,
                            1f));

                    label.richText = true;
                    Check.Equal(
                        "Attached TMP rich-text mutation reaches the native text engine",
                        0,
                        rich.SetTextRichText(label.NativeObjectId, true));

                    Check.Equal(
                        "Attached TMP font mutation reaches the native text engine",
                        0,
                        provider.SetTextFont(label.NativeObjectId, string.Empty));

                    label.enabled = false;
                    Check.Equal(
                        "Attached TMP disabled state reaches the native text engine",
                        0,
                        provider.SetActiveEnabled(label.NativeObjectId, false));
                    label.enabled = true;
                    Check.Equal(
                        "Attached TMP enabled state reaches the native text engine",
                        0,
                        provider.SetActiveEnabled(label.NativeObjectId, true));

                    Check.Equal(
                        "Attached TMP native text engine refuses an unknown text object",
                        -4,
                        provider.SetText(999999UL, "missing"));
                }
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private sealed class CapturingUiProvider : IUiProvider, IRichTextUiProvider
        {
            public int TextCallCount { get; private set; }

            public ulong ObservedTextObjectId { get; private set; }

            public string ObservedText { get; private set; } = string.Empty;

            public int StyleCallCount { get; private set; }

            public ulong ObservedStyleObjectId { get; private set; }

            public float ObservedFontSize { get; private set; }

            public Color ObservedColor { get; private set; }

            public int LayoutCallCount { get; private set; }

            public ulong ObservedLayoutObjectId { get; private set; }

            public TextAnchor ObservedAlignment { get; private set; }

            public HorizontalWrapMode ObservedHorizontalOverflow { get; private set; }

            public VerticalWrapMode ObservedVerticalOverflow { get; private set; }

            public float ObservedLineSpacing { get; private set; }

            public int FontCallCount { get; private set; }

            public ulong ObservedFontObjectId { get; private set; }

            public string ObservedFontFamily { get; private set; } = string.Empty;

            public int RegisterFontCallCount { get; private set; }

            public string ObservedRegisteredFamily { get; private set; } = string.Empty;

            public int RichTextCallCount { get; private set; }

            public ulong ObservedRichTextObjectId { get; private set; }

            public bool ObservedRichText { get; private set; }

            public int SetText(ulong objectId, string text)
            {
                TextCallCount++;
                ObservedTextObjectId = objectId;
                ObservedText = text;
                return 0;
            }

            public int SetTextStyle(ulong objectId, float fontSize, Color color)
            {
                StyleCallCount++;
                ObservedStyleObjectId = objectId;
                ObservedFontSize = fontSize;
                ObservedColor = color;
                return 0;
            }

            public int SetTextLayout(
                ulong objectId,
                TextAnchor alignment,
                HorizontalWrapMode horizontalOverflow,
                VerticalWrapMode verticalOverflow,
                float lineSpacing)
            {
                LayoutCallCount++;
                ObservedLayoutObjectId = objectId;
                ObservedAlignment = alignment;
                ObservedHorizontalOverflow = horizontalOverflow;
                ObservedVerticalOverflow = verticalOverflow;
                ObservedLineSpacing = lineSpacing;
                return 0;
            }

            public int SetTextRichText(ulong objectId, bool richText)
            {
                RichTextCallCount++;
                ObservedRichTextObjectId = objectId;
                ObservedRichText = richText;
                return 0;
            }

            public int SetTextFont(ulong objectId, string family)
            {
                FontCallCount++;
                ObservedFontObjectId = objectId;
                ObservedFontFamily = family;
                return 0;
            }

            public int RegisterFont(string family, byte[] data)
            {
                RegisterFontCallCount++;
                ObservedRegisteredFamily = family;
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

        private const string TmpUiSceneYaml = @"%YAML 1.1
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
--- !u!1 &20
GameObject:
  m_Name: ScoreLabel
  m_Layer: 5
--- !u!4 &21
Transform:
  m_GameObject: {fileID: 20}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 2}
--- !u!224 &22
RectTransform:
  m_GameObject: {fileID: 20}
  m_Father: {fileID: 3}
  m_AnchorMin: {x: 0, y: 1}
  m_AnchorMax: {x: 0, y: 1}
  m_AnchoredPosition: {x: 16, y: -12}
  m_SizeDelta: {x: 320, y: 28}
  m_Pivot: {x: 0, y: 1}
--- !u!114 &23
MonoBehaviour:
  m_GameObject: {fileID: 20}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: f4688fdb7df04437aeb418b961361dc5, type: 3}
  m_Text: Score 0
  m_FontSize: 18
  m_Color: {r: 1, g: 1, b: 1, a: 1}
";
    }
}
