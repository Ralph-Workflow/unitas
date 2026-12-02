using System;
using System.IO;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    public static class UiWidgetTests
    {
        private const double FrameSeconds = 0.016;
        private const string CanvasObjectName = "HudCanvas";
        private const string ButtonObjectName = "PlayButton";
        private const string LabelObjectName = "ScoreLabel";

        public static void Run()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_ui_widgets_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "ui_widgets.unity");
            File.WriteAllText(scenePath, WidgetSceneYaml);
            try
            {
                CanvasGroupRoundTripsThroughProvider(scenePath);
                CanvasScalerRoundTripsThroughProvider(scenePath);
                SliderRoundTripsAndPumpsNativeValueChanged(scenePath);
                SliderSilentNativeUpdateIsVisibleBeforePump(scenePath);
                ToggleRoundTripsAndPumpsNativeValueChanged(scenePath);
                ToggleSilentNativeUpdateIsVisibleBeforePump(scenePath);
                ScrollRectNormalizedPositionRoundTrips(scenePath);
                ScrollRectSilentNativeUpdateIsVisibleBeforePump(scenePath);
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void CanvasGroupRoundTripsThroughProvider(string scenePath)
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

                CanvasGroup? group = owner.AddComponent<CanvasGroup>();
                Check.That("CanvasGroup attaches to the scene button", group != null);
                if (group == null)
                {
                    return;
                }

                Check.That("CanvasGroup binds to the native scene object", group.NativeObjectId != 0UL);

                group.alpha = 0.5f;
                group.interactable = false;
                group.blocksRaycasts = false;
                group.ignoreParentGroups = true;

                Check.Equal("CanvasGroup keeps alpha", 0.5f, group.alpha);
                Check.That("CanvasGroup keeps interactable false", !group.interactable);
                Check.That("CanvasGroup keeps blocksRaycasts false", !group.blocksRaycasts);
                Check.That("CanvasGroup keeps ignoreParentGroups true", group.ignoreParentGroups);

                Check.Equal(
                    "SetCanvasGroup pushes the managed state to native",
                    0,
                    provider.SetCanvasGroup(
                        group.NativeObjectId,
                        group.alpha,
                        group.interactable,
                        group.blocksRaycasts,
                        group.ignoreParentGroups,
                        true));
            }
        }

        private static void CanvasScalerRoundTripsThroughProvider(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("The bridge host installs the native uGUI provider for CanvasScaler", provider != null);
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

                scaler.uiScaleMode = CanvasScaler.ScaleMode.ScaleWithScreenSize;
                scaler.screenMatchMode = CanvasScaler.ScreenMatchMode.MatchWidthOrHeight;
                scaler.referenceResolution = new Vector2(800f, 600f);
                scaler.matchWidthOrHeight = 0.5f;
                scaler.scaleFactor = 1f;
                scaler.physicalUnit = CanvasScaler.Unit.Inches;
                scaler.fallbackScreenDPI = 96f;

                Check.That(
                    "CanvasScaler keeps ScaleWithScreenSize",
                    scaler.uiScaleMode == CanvasScaler.ScaleMode.ScaleWithScreenSize);
                Check.Equal("CanvasScaler keeps reference width", 800f, scaler.referenceResolution.x);
                Check.Equal("CanvasScaler keeps reference height", 600f, scaler.referenceResolution.y);
                Check.Equal("CanvasScaler keeps matchWidthOrHeight", 0.5f, scaler.matchWidthOrHeight);

                Check.Equal(
                    "SetCanvasScaler pushes the managed state to native",
                    0,
                    provider.SetCanvasScaler(
                        scaler.NativeObjectId,
                        scaler.uiScaleMode,
                        scaler.scaleFactor,
                        scaler.referenceResolution,
                        scaler.screenMatchMode,
                        scaler.matchWidthOrHeight,
                        (uint)scaler.physicalUnit,
                        scaler.fallbackScreenDPI));
            }
        }

        private static void SliderRoundTripsAndPumpsNativeValueChanged(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("The bridge host installs the native uGUI provider for Slider", provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject? owner = GameObject.Find(LabelObjectName);
                Check.That("The scene label object exists for the slider", owner != null);
                if (owner == null)
                {
                    return;
                }

                Slider? slider = owner.AddComponent<Slider>();
                Check.That("Slider attaches to the scene label", slider != null);
                if (slider == null)
                {
                    return;
                }

                Check.That("Slider binds to the native scene object", slider.NativeObjectId != 0UL);

                float heard = float.NaN;
                int heardCount = 0;
                slider.onValueChanged.AddListener(value =>
                {
                    heard = value;
                    heardCount++;
                });

                slider.minValue = 0f;
                slider.maxValue = 1f;
                slider.wholeNumbers = false;
                slider.value = 0.25f;

                Check.Equal("Managed Slider.value sticks at 0.25", 0.25f, slider.value);
                Check.Equal("Setting Slider.value fires onValueChanged once", 1, heardCount);
                Check.Equal("onValueChanged carries 0.25", 0.25f, heard);

                Check.That(
                    "TryGetSliderValue reads the native value",
                    provider.TryGetSliderValue(slider.NativeObjectId, out float nativeValue));
                Check.Equal("Native slider value matches managed 0.25", 0.25f, nativeValue);

                Ui.PumpPointerEvents();
                heard = float.NaN;
                heardCount = 0;

                Check.Equal(
                    "Native SetSliderValue with notify enqueues a change",
                    0,
                    provider.SetSliderValue(slider.NativeObjectId, 0.75f, notify: true));
                Check.Equal(
                    "Slider.value reflects notified native update before pump",
                    0.75f,
                    slider.value);
                Check.Equal(
                    "Notified native slider update does not fire onValueChanged before pump",
                    0,
                    heardCount);
                Ui.PumpPointerEvents();

                Check.Equal("Native-originated slider change pumps onValueChanged", 1, heardCount);
                Check.Equal("Pumped slider onValueChanged carries 0.75", 0.75f, heard);
                Check.Equal("Managed Slider.value follows the native change", 0.75f, slider.value);
            }
        }

        private static void SliderSilentNativeUpdateIsVisibleBeforePump(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("Silent slider test installs the native uGUI provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject? owner = GameObject.Find(LabelObjectName);
                Check.That("Silent slider test finds the scene label", owner != null);
                if (owner == null)
                {
                    return;
                }

                Slider? slider = owner.AddComponent<Slider>();
                Check.That("Silent slider test attaches a Slider", slider != null);
                if (slider == null)
                {
                    return;
                }

                slider.minValue = 0f;
                slider.maxValue = 1f;
                slider.value = 0.25f;

                int heardCount = 0;
                slider.onValueChanged.AddListener(_ => heardCount++);

                Check.Equal(
                    "Silent native SetSliderValue returns success",
                    0,
                    provider.SetSliderValue(slider.NativeObjectId, 0.6f, notify: false));
                Check.Equal(
                    "Slider.value reflects silent native update before pump",
                    0.6f,
                    slider.value);
                Check.Equal(
                    "Silent native slider update does not fire onValueChanged before pump",
                    0,
                    heardCount);

                Ui.PumpPointerEvents();
                Check.Equal(
                    "Silent native slider update still does not fire onValueChanged after pump",
                    0,
                    heardCount);
                Check.Equal(
                    "Slider.value still matches silent native update after pump",
                    0.6f,
                    slider.value);
            }
        }

        private static void ToggleRoundTripsAndPumpsNativeValueChanged(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("The bridge host installs the native uGUI provider for Toggle", provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject? owner = GameObject.Find(ButtonObjectName);
                Check.That("The scene button object exists for the toggle", owner != null);
                if (owner == null)
                {
                    return;
                }

                Toggle? toggle = owner.AddComponent<Toggle>();
                Check.That("Toggle attaches to the scene button", toggle != null);
                if (toggle == null)
                {
                    return;
                }

                Check.That("Toggle binds to the native scene object", toggle.NativeObjectId != 0UL);

                bool heard = false;
                int heardCount = 0;
                toggle.onValueChanged.AddListener(value =>
                {
                    heard = value;
                    heardCount++;
                });

                toggle.isOn = true;
                Check.That("Managed Toggle.isOn sticks true", toggle.isOn);
                Check.Equal("Setting Toggle.isOn fires onValueChanged once", 1, heardCount);
                Check.That("onValueChanged carries true", heard);

                Check.That(
                    "TryGetToggleIsOn reads the native value",
                    provider.TryGetToggleIsOn(toggle.NativeObjectId, out bool nativeIsOn));
                Check.That("Native toggle value matches managed true", nativeIsOn);

                Ui.PumpPointerEvents();
                heard = true;
                heardCount = 0;

                Check.Equal(
                    "Native SetToggleValue with notify enqueues a change",
                    0,
                    provider.SetToggleValue(toggle.NativeObjectId, false, notify: true));
                Check.That(
                    "Toggle.isOn reflects notified native update before pump",
                    !toggle.isOn);
                Check.Equal(
                    "Notified native toggle update does not fire onValueChanged before pump",
                    0,
                    heardCount);
                Ui.PumpPointerEvents();

                Check.Equal("Native-originated toggle change pumps onValueChanged", 1, heardCount);
                Check.That("Pumped toggle onValueChanged carries false", !heard);
                Check.That("Managed Toggle.isOn follows the native change", !toggle.isOn);
            }
        }

        private static void ToggleSilentNativeUpdateIsVisibleBeforePump(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("Silent toggle test installs the native uGUI provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject? owner = GameObject.Find(ButtonObjectName);
                Check.That("Silent toggle test finds the scene button", owner != null);
                if (owner == null)
                {
                    return;
                }

                Toggle? toggle = owner.AddComponent<Toggle>();
                Check.That("Silent toggle test attaches a Toggle", toggle != null);
                if (toggle == null)
                {
                    return;
                }

                toggle.isOn = false;

                int heardCount = 0;
                toggle.onValueChanged.AddListener(_ => heardCount++);

                Check.Equal(
                    "Silent native SetToggleValue returns success",
                    0,
                    provider.SetToggleValue(toggle.NativeObjectId, true, notify: false));
                Check.That(
                    "Toggle.isOn reflects silent native update before pump",
                    toggle.isOn);
                Check.Equal(
                    "Silent native toggle update does not fire onValueChanged before pump",
                    0,
                    heardCount);

                Ui.PumpPointerEvents();
                Check.Equal(
                    "Silent native toggle update still does not fire onValueChanged after pump",
                    0,
                    heardCount);
                Check.That(
                    "Toggle.isOn still matches silent native update after pump",
                    toggle.isOn);
            }
        }

        private static void ScrollRectNormalizedPositionRoundTrips(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("The bridge host installs the native uGUI provider for ScrollRect", provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject? owner = GameObject.Find(LabelObjectName);
                Check.That("The scene label object exists for the scroll rect", owner != null);
                if (owner == null)
                {
                    return;
                }

                ScrollRect? scroll = owner.AddComponent<ScrollRect>();
                Check.That("ScrollRect attaches to the scene label", scroll != null);
                if (scroll == null)
                {
                    return;
                }

                Check.That("ScrollRect binds to the native scene object", scroll.NativeObjectId != 0UL);

                int heardCount = 0;
                Vector2 heard = Vector2.zero;
                scroll.onValueChanged.AddListener(position =>
                {
                    heard = position;
                    heardCount++;
                });

                scroll.normalizedPosition = new Vector2(0.3f, 0.7f);
                Check.Equal("Managed ScrollRect.normalizedPosition.x sticks", 0.3f, scroll.normalizedPosition.x);
                Check.Equal("Managed ScrollRect.normalizedPosition.y sticks", 0.7f, scroll.normalizedPosition.y);
                Check.Equal("Setting ScrollRect.normalizedPosition fires onValueChanged once", 1, heardCount);
                Check.Equal("onValueChanged carries horizontal 0.3", 0.3f, heard.x);
                Check.Equal("onValueChanged carries vertical 0.7", 0.7f, heard.y);

                Check.That(
                    "TryGetScrollRectNormalizedPosition reads the native position",
                    provider.TryGetScrollRectNormalizedPosition(
                        scroll.NativeObjectId,
                        out Vector2 nativePosition));
                Check.Equal("Native scroll horizontal matches 0.3", 0.3f, nativePosition.x);
                Check.Equal("Native scroll vertical matches 0.7", 0.7f, nativePosition.y);

                heardCount = 0;
                Check.Equal(
                    "Native SetScrollRectNormalizedPosition returns success",
                    0,
                    provider.SetScrollRectNormalizedPosition(scroll.NativeObjectId, 0.15f, 0.85f));
                Ui.PumpPointerEvents();
                Check.Equal(
                    "ScrollRect pull sync pumps onValueChanged for native position drift",
                    1,
                    heardCount);
                Check.Equal("Pumped ScrollRect onValueChanged carries horizontal 0.15", 0.15f, heard.x);
                Check.Equal("Pumped ScrollRect onValueChanged carries vertical 0.85", 0.85f, heard.y);
                Check.Equal(
                    "Managed ScrollRect.normalizedPosition.x follows native pull sync",
                    0.15f,
                    scroll.normalizedPosition.x);
                Check.Equal(
                    "Managed ScrollRect.normalizedPosition.y follows native pull sync",
                    0.85f,
                    scroll.normalizedPosition.y);
            }
        }

        private static void ScrollRectSilentNativeUpdateIsVisibleBeforePump(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("Silent scroll rect test installs the native uGUI provider", provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject? owner = GameObject.Find(LabelObjectName);
                Check.That("Silent scroll rect test finds the scene label", owner != null);
                if (owner == null)
                {
                    return;
                }

                ScrollRect? scroll = owner.AddComponent<ScrollRect>();
                Check.That("Silent scroll rect test attaches a ScrollRect", scroll != null);
                if (scroll == null)
                {
                    return;
                }

                scroll.normalizedPosition = new Vector2(0.3f, 0.7f);

                int heardCount = 0;
                scroll.onValueChanged.AddListener(_ => heardCount++);

                Check.Equal(
                    "Silent native SetScrollRectNormalizedPosition returns success",
                    0,
                    provider.SetScrollRectNormalizedPosition(scroll.NativeObjectId, 0.4f, 0.2f));
                Check.Equal(
                    "ScrollRect.normalizedPosition.x reflects silent native update before pump",
                    0.4f,
                    scroll.normalizedPosition.x);
                Check.Equal(
                    "ScrollRect.normalizedPosition.y reflects silent native update before pump",
                    0.2f,
                    scroll.normalizedPosition.y);
                Check.Equal(
                    "Silent native scroll update does not fire onValueChanged before pump",
                    0,
                    heardCount);

                Ui.PumpPointerEvents();
                Check.Equal(
                    "Silent native scroll update already mirrored by getter does not fire after pump",
                    0,
                    heardCount);
                Check.Equal(
                    "ScrollRect.normalizedPosition.x still matches silent native update after pump",
                    0.4f,
                    scroll.normalizedPosition.x);
                Check.Equal(
                    "ScrollRect.normalizedPosition.y still matches silent native update after pump",
                    0.2f,
                    scroll.normalizedPosition.y);
            }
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
