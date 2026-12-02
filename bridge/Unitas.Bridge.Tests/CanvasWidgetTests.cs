using System;
using System.IO;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    public static class CanvasWidgetTests
    {
        private const double FrameSeconds = 0.016;
        private const string CanvasObjectName = "HudCanvas";
        private const string ButtonObjectName = "PlayButton";
        private const double ButtonCenterX = 400.0;
        private const double ButtonCenterY = 300.0;

        public static void Run()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_canvas_widgets_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "canvas_widgets.unity");
            File.WriteAllText(scenePath, WidgetSceneYaml);
            try
            {
                CanvasGroupPublicWritesReachNative(scenePath);
                CanvasScalerPublicWritesReachNative(scenePath);
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void CanvasGroupPublicWritesReachNative(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("The bridge host installs the native uGUI provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject? owner = GameObject.Find(ButtonObjectName);
                Check.That("The scene button object exists once the scene loads", owner != null);
                if (owner == null)
                {
                    return;
                }

                Button? button = owner.GetComponent<Button>();
                Check.That("The scene button object carries a managed Button", button != null);
                if (button == null)
                {
                    return;
                }

                CanvasGroup? group = owner.AddComponent<CanvasGroup>();
                Check.That("CanvasGroup attaches to the scene button", group != null);
                if (group == null)
                {
                    return;
                }

                Check.That("CanvasGroup binds to the native scene object", group.NativeObjectId != 0UL);

                int clicks = 0;
                button.onClick.AddListener(() => clicks++);

                host.InjectPointerPosition(ButtonCenterX, ButtonCenterY);
                host.Tick(FrameSeconds);
                Check.That(
                    "Pointer over the button counts as pointer over UI before group changes",
                    provider.IsPointerOver());
                ClickOnce(host);
                Check.Equal("Baseline click reaches the managed Button", 1, clicks);

                group.alpha = 0.5f;
                group.interactable = true;
                group.blocksRaycasts = false;
                group.ignoreParentGroups = true;

                Check.Equal("CanvasGroup keeps alpha after public write", 0.5f, group.alpha);
                Check.That("CanvasGroup keeps interactable true after public write", group.interactable);
                Check.That("CanvasGroup keeps blocksRaycasts false after public write", !group.blocksRaycasts);
                Check.That(
                    "CanvasGroup keeps ignoreParentGroups true after public write",
                    group.ignoreParentGroups);

                host.InjectPointerPosition(ButtonCenterX, ButtonCenterY);
                host.Tick(FrameSeconds);
                Check.That(
                    "Native blocksRaycasts false stops pointer-over after public write",
                    !provider.IsPointerOver());

                clicks = 0;
                ClickOnce(host);
                Check.Equal(
                    "Native blocksRaycasts false blocks the click after public write",
                    0,
                    clicks);

                group.blocksRaycasts = true;
                group.interactable = false;

                Check.That(
                    "CanvasGroup keeps interactable false after public write",
                    !group.interactable);
                Check.That(
                    "CanvasGroup keeps blocksRaycasts true after public write",
                    group.blocksRaycasts);

                host.InjectPointerPosition(ButtonCenterX, ButtonCenterY);
                host.Tick(FrameSeconds);
                Check.That(
                    "Native blocksRaycasts true restores pointer-over after public write",
                    provider.IsPointerOver());

                clicks = 0;
                ClickOnce(host);
                Check.Equal(
                    "Native interactable false blocks the click after public write",
                    0,
                    clicks);
            }
        }

        private static void CanvasScalerPublicWritesReachNative(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That(
                    "The bridge host installs the native uGUI provider for CanvasScaler",
                    provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject? canvas = GameObject.Find(CanvasObjectName);
                Check.That("The scene canvas object exists once the scene loads", canvas != null);
                CanvasScaler? scaler = canvas != null ? canvas.GetComponent<CanvasScaler>() : null;
                Check.That("The scene canvas object carries a managed CanvasScaler", scaler != null);
                if (scaler == null)
                {
                    return;
                }

                Check.That("CanvasScaler binds to the native canvas object", scaler.NativeObjectId != 0UL);

                GameObject? button = GameObject.Find(ButtonObjectName);
                Check.That("The scene button object exists for scaler layout", button != null);
                if (button == null)
                {
                    return;
                }

                RectTransform? buttonRect = button.GetComponent<RectTransform>()
                    ?? button.AddComponent<RectTransform>();
                Check.That("The scene button exposes a RectTransform for native corners", buttonRect != null);
                if (buttonRect == null)
                {
                    return;
                }

                Check.That(
                    "go.transform is the RectTransform after attach",
                    ReferenceEquals(buttonRect, button.transform as RectTransform));

                buttonRect.anchorMin = new Vector2(0.5f, 0.5f);
                buttonRect.anchorMax = new Vector2(0.5f, 0.5f);
                buttonRect.pivot = new Vector2(0.5f, 0.5f);
                buttonRect.anchoredPosition = Vector2.zero;
                buttonRect.sizeDelta = new Vector2(200f, 60f);

                Vector3[] corners = new Vector3[4];
                buttonRect.GetWorldCorners(corners);
                float baselineWidth = corners[2].x - corners[0].x;
                float baselineHeight = corners[1].y - corners[0].y;
                Check.Equal("Baseline button rect width is 200", 200f, baselineWidth);
                Check.Equal("Baseline button rect height is 60", 60f, baselineHeight);

                scaler.uiScaleMode = CanvasScaler.ScaleMode.ConstantPixelSize;
                scaler.screenMatchMode = CanvasScaler.ScreenMatchMode.MatchWidthOrHeight;
                scaler.referenceResolution = new Vector2(800f, 600f);
                scaler.matchWidthOrHeight = 0.5f;
                scaler.scaleFactor = 2f;
                scaler.physicalUnit = CanvasScaler.Unit.Inches;
                scaler.fallbackScreenDPI = 96f;

                Check.That(
                    "CanvasScaler keeps ConstantPixelSize after public write",
                    scaler.uiScaleMode == CanvasScaler.ScaleMode.ConstantPixelSize);
                Check.Equal("CanvasScaler keeps scaleFactor 2 after public write", 2f, scaler.scaleFactor);
                Check.Equal(
                    "CanvasScaler keeps reference width after public write",
                    800f,
                    scaler.referenceResolution.x);
                Check.Equal(
                    "CanvasScaler keeps reference height after public write",
                    600f,
                    scaler.referenceResolution.y);
                Check.Equal(
                    "CanvasScaler keeps matchWidthOrHeight after public write",
                    0.5f,
                    scaler.matchWidthOrHeight);

                buttonRect.GetWorldCorners(corners);
                float scaledWidth = corners[2].x - corners[0].x;
                float scaledHeight = corners[1].y - corners[0].y;
                Check.Equal(
                    "Native scaleFactor 2 doubles button rect width after public write",
                    400f,
                    scaledWidth);
                Check.Equal(
                    "Native scaleFactor 2 doubles button rect height after public write",
                    120f,
                    scaledHeight);
            }
        }

        private static void ClickOnce(BridgeHost host)
        {
            host.InjectMouseButton(0, true);
            host.Tick(FrameSeconds);
            host.InjectMouseButton(0, false);
            host.Tick(FrameSeconds);
        }

        private const string WidgetSceneYaml = @"%YAML 1.1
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
--- !u!114 &5
MonoBehaviour:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 0cd44c1031e13a943bb63640046fad76, type: 3}
  m_UiScaleMode: 1
  m_ReferenceResolution: {x: 800, y: 600}
  m_ScreenMatchMode: 0
  m_MatchWidthOrHeight: 0.5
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
  m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}
  m_Text: Score 0
  m_FontSize: 18
  m_Color: {r: 1, g: 1, b: 1, a: 1}
--- !u!1 &30
GameObject:
  m_Name: PlayButton
  m_Layer: 5
--- !u!4 &31
Transform:
  m_GameObject: {fileID: 30}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 2}
--- !u!224 &32
RectTransform:
  m_GameObject: {fileID: 30}
  m_Father: {fileID: 3}
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: 0, y: 0}
  m_SizeDelta: {x: 200, y: 60}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!114 &33
MonoBehaviour:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}
  m_Color: {r: 0.2, g: 0.5, b: 0.9, a: 1}
  m_Sprite: {fileID: 0}
--- !u!114 &34
MonoBehaviour:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 4e29b1a8efbd4b44bb3f3716e73f07ff, type: 3}
  m_TargetGraphic: {fileID: 33}
  m_Interactable: 1
";
    }
}
