using UnityEngine;
using UnityEngine.UIElements;

namespace Unitas.Bridge.Tests
{
    public static class UiToolkitTests
    {
        private const double FrameSeconds = 0.016;
        private const uint WidthStyleProperty = (uint)UiStyleProperty.Width;
        private const uint BackgroundColorStyleProperty = (uint)UiStyleProperty.BackgroundColor;
        private const float ButtonWidth = 120f;
        private const float LabelFontSize = 32f;

        public static void Run()
        {
            DocumentCreatesNativeRoot();
            QueryFindsLabelAndButton();
            TextRoundTripsThroughNativeRuntime();
            StyleWritesReachNativeLayout();
            NativeClickRaisesButtonClickedEvent();
        }

        private static void DocumentCreatesNativeRoot()
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.Tick(FrameSeconds);

                IUiToolkitProvider? provider = UiToolkitProvider.Current;
                Check.That("The bridge host installs the native UI Toolkit provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                UIDocument document = new UIDocument(0UL, 0, provider);
                Check.That("The UI Toolkit document owns a native document id", document.documentId != 0UL);

                VisualElement root = document.CreateElement<VisualElement>(0UL, "root");
                Check.That("The document root element exists in the native runtime", root.elementId != 0UL);
                Check.That(
                    "The document root element is the root of the native document",
                    document.rootVisualElement.elementId == root.elementId);
            }
        }

        private static void QueryFindsLabelAndButton()
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.Tick(FrameSeconds);

                IUiToolkitProvider? provider = UiToolkitProvider.Current;
                Check.That("The bridge host installs the native UI Toolkit provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                UIDocument document = new UIDocument(0UL, 0, provider);
                VisualElement root = document.CreateElement<VisualElement>(0UL, "root");
                Label label = document.CreateElement<Label>(root.elementId, "score");
                Button button = document.CreateElement<Button>(root.elementId, "play");

                Check.That("The label element exists in the native runtime", label.elementId != 0UL);
                Check.That("The button element exists in the native runtime", button.elementId != 0UL);

                Label? foundLabel = UQueryExtensions.Q<Label>(root);
                Check.That(
                    "The query finds the label of the document",
                    foundLabel != null && foundLabel.elementId == label.elementId);

                Label? namedLabel = UQueryExtensions.Q<Label>(root, "score");
                Check.That(
                    "The query finds the label by its name",
                    namedLabel != null && namedLabel.elementId == label.elementId);

                Check.That(
                    "The query finds no label under an unknown name",
                    UQueryExtensions.Q<Label>(root, "missing") == null);

                Button? foundButton = UQueryExtensions.Q<Button>(root);
                Check.That(
                    "The query finds the button of the document",
                    foundButton != null && foundButton.elementId == button.elementId);

                Button? namedButton = UQueryExtensions.Q<Button>(root, "play");
                Check.That(
                    "The query finds the button by its name",
                    namedButton != null && namedButton.elementId == button.elementId);

                Check.That(
                    "The query finds no button under the label name",
                    UQueryExtensions.Q<Button>(root, "score") == null);

                label.AddToClassList("hud");
                Label? classedLabel = UQueryExtensions.Q<Label>(root, null, "hud");
                Check.That(
                    "The class filter finds the label",
                    classedLabel != null && classedLabel.elementId == label.elementId);

                Check.That(
                    "The class filter finds no button",
                    UQueryExtensions.Q<Button>(root, null, "hud") == null);
            }
        }

        private static void TextRoundTripsThroughNativeRuntime()
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.Tick(FrameSeconds);

                IUiToolkitProvider? provider = UiToolkitProvider.Current;
                Check.That("The bridge host installs the native UI Toolkit provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                UIDocument document = new UIDocument(0UL, 0, provider);
                VisualElement root = document.CreateElement<VisualElement>(0UL, "root");
                Label label = document.CreateElement<Label>(root.elementId, "score");
                Button button = document.CreateElement<Button>(root.elementId, "play");

                label.text = "Score 42";
                Check.Equal("The label text round-trips through the native runtime", "Score 42", label.text);

                button.text = "Play";
                Check.Equal("The button text round-trips through the native runtime", "Play", button.text);
            }
        }

        private static void StyleWritesReachNativeLayout()
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.Tick(FrameSeconds);

                IUiToolkitProvider? provider = UiToolkitProvider.Current;
                Check.That("The bridge host installs the native UI Toolkit provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                UIDocument document = new UIDocument(0UL, 0, provider);
                VisualElement root = document.CreateElement<VisualElement>(0UL, "root");
                Label label = document.CreateElement<Label>(root.elementId, "score");
                Button button = document.CreateElement<Button>(root.elementId, "play");
                label.text = "Score";
                button.text = "Play";

                label.style.fontSize = LabelFontSize;
                button.style.flexGrow = 1f;
                button.style.width = new Length(ButtonWidth, LengthUnit.Pixel);
                button.style.backgroundColor = new Color(0.25f, 0.5f, 0.75f, 1f);

                Check.Equal(
                    "The native runtime accepts the background color write",
                    0,
                    provider.SetStyleColor(
                        button.elementId,
                        BackgroundColorStyleProperty,
                        0.25f,
                        0.5f,
                        0.75f,
                        1f));
                Check.Equal(
                    "The native runtime accepts the width write",
                    0,
                    provider.SetStyleF32(button.elementId, WidthStyleProperty, ButtonWidth));

                Check.Equal(
                    "A click outside the panel reaches no element",
                    0,
                    UiToolkitEvents.PumpClicks(-1f, -1f));

                Rect rootRect = document.rootVisualElement.layoutRect;
                Rect labelRect = label.layoutRect;
                Rect buttonRect = button.layoutRect;

                Check.Equal("The font size write reaches the native layout", LabelFontSize, labelRect.height);
                Check.Equal("The width write reaches the native layout", ButtonWidth, buttonRect.width);
                Check.Equal(
                    "The flex grow write fills the native layout height",
                    rootRect.height - labelRect.height,
                    buttonRect.height);
            }
        }

        private static void NativeClickRaisesButtonClickedEvent()
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.Tick(FrameSeconds);

                IUiToolkitProvider? provider = UiToolkitProvider.Current;
                Check.That("The bridge host installs the native UI Toolkit provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                UIDocument document = new UIDocument(0UL, 0, provider);
                VisualElement root = document.CreateElement<VisualElement>(0UL, "root");
                Button button = document.CreateElement<Button>(root.elementId, "play");
                button.text = "Play";

                Check.Equal(
                    "The native runtime accepts the width write",
                    0,
                    provider.SetStyleF32(button.elementId, WidthStyleProperty, ButtonWidth));

                int clicks = 0;
                ulong? clickedElementId = null;
                VisualElement? clickedTarget = null;
                button.clicked += clickEvent =>
                {
                    clicks++;
                    clickedElementId = clickEvent.target.elementId;
                    clickedTarget = clickEvent.target;
                };

                int outsideClicks = UiToolkitEvents.PumpClicks(-1f, -1f);
                Check.Equal("A click outside the panel reaches no element", 0, outsideClicks);

                Rect buttonRect = button.layoutRect;
                int delivered = UiToolkitEvents.PumpClicks(
                    buttonRect.x + (buttonRect.width / 2f),
                    buttonRect.y + (buttonRect.height / 2f));

                Check.Equal("The native click reaches the managed button", 1, clicks);
                Check.Equal("The native click is delivered to a single button", 1, delivered);
                Check.That(
                    "The click event carries the native element id of the button",
                    clickedElementId == button.elementId);
                Check.That("The click event targets the button", ReferenceEquals(clickedTarget, button));
            }
        }
    }
}
