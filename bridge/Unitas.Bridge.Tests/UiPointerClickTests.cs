using System;
using System.IO;
using Unitas.Bridge.Scripting;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// A scenario-injected pointer click over a scene button must reach the
    /// managed uGUI button and fire its <c>onClick</c> listeners.
    ///
    /// The scene here is shaped like the title screen of the marble-rush
    /// sample: a canvas with a scaler, a panel that sits off the middle of the
    /// canvas and a button that sits off the middle of the panel. The sample
    /// injects the pointer at the button and expects the button's handler to
    /// run, so the native raycast has to place the button where the managed
    /// side believes it is.
    /// </summary>
    public static class UiPointerClickTests
    {
        private const string CanvasObjectName = "HudCanvas";
        private const string PanelObjectName = "TitlePanel";
        private const string ButtonObjectName = "PlayButton";
        private const double FrameSeconds = 0.016;

        // The button of the panel below: the centre of the play button of the
        // scene this test drives, in screen pixels.
        private const double ButtonCenterX = 510.0;
        private const double ButtonCenterY = 340.0;

        private const string PausePanelObjectName = "PausePanel";
        private const string QuitButtonObjectName = "QuitButton";
        private const string ResumeButtonObjectName = "ResumeButton";

        // The centre of the resume button of the pause overlay, in screen
        // pixels. The quit button of the title panel covers the same point, so
        // the overlay owns the click only while it is open.
        private const double ResumePointX = 400.0;
        private const double ResumePointY = 370.0;

        public static void Run()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_ui_pointer_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "pointer_ui.unity");
            File.WriteAllText(scenePath, TitleScreenSceneYaml);
            try
            {
                ScriptGlueRegistry.Clear();
                PointerClickReachesTheButton(scenePath);
                SecondSceneTakesTheClick(scenePath);
                OpenedPauseOverlayTakesTheClick(scenePath);
            }
            finally
            {
                ScriptGlueRegistry.Clear();
                Directory.Delete(tempDir, true);
            }
        }

        private static void PointerClickReachesTheButton(string scenePath)
        {
            int clicks = 0;
            using (BridgeHost host = new BridgeHost())
            {
                Check.That("The bridge host installs the native uGUI provider", Ui.Provider != null);
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject? canvas = GameObject.Find(CanvasObjectName);
                Check.That("The scene canvas object exists once the scene loads", canvas != null);
                GameObject? panel = GameObject.Find(PanelObjectName);
                Check.That("The scene panel object exists once the scene loads", panel != null);
                GameObject? owner = GameObject.Find(ButtonObjectName);
                Check.That("The scene button object exists once the scene loads", owner != null);
                Button? button = owner != null ? owner.GetComponent<Button>() : null;
                Check.That("The scene button object carries a managed uGUI button", button != null);
                if (button == null)
                {
                    return;
                }

                Check.That("The managed uGUI button is bound to the native scene object", button.NativeObjectId != 0UL);
                Check.That("The managed uGUI button stays interactable", button.interactable);
                button.onClick.AddListener(() =>
                {
                    clicks++;
                    Debug.Log("Title play clicked");
                });

                // The pointer has to reach the button before the press, so the
                // native raycast sees the button under the pointer.
                host.InjectPointerPosition(ButtonCenterX, ButtonCenterY);
                host.Tick(FrameSeconds);
                Check.That("The pointer over the button counts as pointer over the interface", Ui.Provider != null && Ui.Provider.IsPointerOver());

                // A press alone is not a click.
                host.InjectMouseButton(0, true);
                host.Tick(FrameSeconds);
                Check.Equal("The press alone takes no click", 0, clicks);

                // The release is the frame that turns the press into a click.
                host.InjectMouseButton(0, false);
                host.Tick(FrameSeconds);
                Check.Equal("The pumped click reaches the managed onClick handler", 1, clicks);
            }
        }

        private static void SecondSceneTakesTheClick(string scenePath)
        {
            int firstClicks = 0;
            int secondClicks = 0;
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);
                Button? first = GameObject.Find(ButtonObjectName)?.GetComponent<Button>();
                Check.That("The first scene button exists", first != null);
                if (first != null)
                {
                    first.onClick.AddListener(() => firstClicks++);
                }

                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);
                Button? second = GameObject.Find(ButtonObjectName)?.GetComponent<Button>();
                Check.That("The second scene button exists", second != null);
                if (second != null)
                {
                    second.onClick.AddListener(() => secondClicks++);
                }

                host.InjectPointerPosition(ButtonCenterX, ButtonCenterY);
                host.Tick(FrameSeconds);
                host.InjectMouseButton(0, true);
                host.Tick(FrameSeconds);
                host.InjectMouseButton(0, false);
                host.Tick(FrameSeconds);
                Check.Equal("The first scene button takes no click", 0, firstClicks);
                Check.Equal("The second scene button takes the click", 1, secondClicks);
            }
        }

        private static void OpenedPauseOverlayTakesTheClick(string scenePath)
        {
            int quitClicks = 0;
            int resumeClicks = 0;
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject? pausePanel = GameObject.Find(PausePanelObjectName);
                Check.That("The pause panel object exists once the scene loads", pausePanel != null);
                GameObject? quitOwner = GameObject.Find(QuitButtonObjectName);
                Check.That("The quit button object exists once the scene loads", quitOwner != null);
                GameObject? resumeOwner = GameObject.Find(ResumeButtonObjectName);
                Check.That("The resume button object exists once the scene loads", resumeOwner != null);
                Button? quit = quitOwner != null ? quitOwner.GetComponent<Button>() : null;
                Button? resume = resumeOwner != null ? resumeOwner.GetComponent<Button>() : null;
                Check.That("The quit button object carries a managed uGUI button", quit != null);
                Check.That("The resume button object carries a managed uGUI button", resume != null);
                if (pausePanel == null || quit == null || resume == null)
                {
                    return;
                }

                quit.onClick.AddListener(() => quitClicks++);
                resume.onClick.AddListener(() => resumeClicks++);

                // The overlay starts closed so the title quit button owns the
                // shared screen point until the panel is opened.
                pausePanel.SetActive(false);
                host.Tick(FrameSeconds);
                Check.That("The pause panel starts closed before the overlay opens", !pausePanel.activeSelf);

                host.InjectPointerPosition(ResumePointX, ResumePointY);
                host.Tick(FrameSeconds);
                host.InjectMouseButton(0, true);
                host.Tick(FrameSeconds);
                host.InjectMouseButton(0, false);
                host.Tick(FrameSeconds);
                Check.Equal("With the pause overlay closed the quit button takes the click", 1, quitClicks);
                Check.Equal("With the pause overlay closed the resume button takes no click", 0, resumeClicks);

                pausePanel.SetActive(true);
                host.Tick(FrameSeconds);
                Check.That("Opening the pause panel reaches the native side", pausePanel.activeSelf);

                host.InjectPointerPosition(ResumePointX, ResumePointY);
                host.Tick(FrameSeconds);
                host.InjectMouseButton(0, true);
                host.Tick(FrameSeconds);
                host.InjectMouseButton(0, false);
                host.Tick(FrameSeconds);
                Check.Equal("With the pause overlay open the resume button takes the click", 1, resumeClicks);
                Check.Equal("With the pause overlay open the quit button takes no further click", 1, quitClicks);
            }
        }

        // A canvas of 800 by 600 reference pixels that holds a panel off the
        // middle of the canvas and a button off the middle of the panel: the
        // shape the title screen of the marble-rush sample states. Quit and
        // Resume share ResumePoint so only an open PausePanel steals that click.
        private const string TitleScreenSceneYaml = @"%YAML 1.1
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
  m_Name: TitlePanel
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
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: 100, y: -50}
  m_SizeDelta: {x: 360, y: 220}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!114 &23
MonoBehaviour:
  m_GameObject: {fileID: 20}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}
  m_Color: {r: 0.2, g: 0.2, b: 0.2, a: 1}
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
  m_Father: {fileID: 21}
--- !u!224 &32
RectTransform:
  m_GameObject: {fileID: 30}
  m_Father: {fileID: 22}
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: 0, y: 10}
  m_SizeDelta: {x: 200, y: 48}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!114 &33
MonoBehaviour:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}
  m_Color: {r: 0.2, g: 0.5, b: 0.9, a: 1}
--- !u!114 &34
MonoBehaviour:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 4e29b1a8efbd4b44bb3f3716e73f07ff, type: 3}
  m_TargetGraphic: {fileID: 33}
  m_Interactable: 1
--- !u!1 &40
GameObject:
  m_Name: QuitButton
  m_Layer: 5
--- !u!4 &41
Transform:
  m_GameObject: {fileID: 40}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 21}
--- !u!224 &42
RectTransform:
  m_GameObject: {fileID: 40}
  m_Father: {fileID: 22}
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: -100, y: -20}
  m_SizeDelta: {x: 200, y: 48}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!114 &43
MonoBehaviour:
  m_GameObject: {fileID: 40}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}
  m_Color: {r: 0.7, g: 0.2, b: 0.2, a: 1}
--- !u!114 &44
MonoBehaviour:
  m_GameObject: {fileID: 40}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 4e29b1a8efbd4b44bb3f3716e73f07ff, type: 3}
  m_TargetGraphic: {fileID: 43}
  m_Interactable: 1
--- !u!1 &50
GameObject:
  m_Name: PausePanel
  m_Layer: 5
--- !u!4 &51
Transform:
  m_GameObject: {fileID: 50}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 2}
--- !u!224 &52
RectTransform:
  m_GameObject: {fileID: 50}
  m_Father: {fileID: 3}
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: 0, y: 0}
  m_SizeDelta: {x: 360, y: 220}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!114 &53
MonoBehaviour:
  m_GameObject: {fileID: 50}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}
  m_Color: {r: 0, g: 0, b: 0, a: 0.8}
--- !u!1 &60
GameObject:
  m_Name: ResumeButton
  m_Layer: 5
--- !u!4 &61
Transform:
  m_GameObject: {fileID: 60}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 51}
--- !u!224 &62
RectTransform:
  m_GameObject: {fileID: 60}
  m_Father: {fileID: 52}
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: 0, y: -70}
  m_SizeDelta: {x: 160, y: 44}
  m_Pivot: {x: 0.5, y: 0.5}
--- !u!114 &63
MonoBehaviour:
  m_GameObject: {fileID: 60}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}
  m_Color: {r: 0.2, g: 0.5, b: 0.9, a: 1}
--- !u!114 &64
MonoBehaviour:
  m_GameObject: {fileID: 60}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 4e29b1a8efbd4b44bb3f3716e73f07ff, type: 3}
  m_TargetGraphic: {fileID: 63}
  m_Interactable: 1
";
    }
}
