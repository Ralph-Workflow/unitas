using System;
using System.Collections.Generic;
using System.IO;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The real bridge provider pushes the dropdown options, the selection
    /// and the open state to the native canvas, and the selection the native
    /// canvas made reaches the managed layer.
    /// </summary>
    public static class DropdownNativePushTests
    {
        private const double FrameSeconds = 0.016;
        private const string FieldObjectName = "ChoiceField";

        public static void Run()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_dropdown_native_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "dropdown.unity");
            File.WriteAllText(scenePath, DropdownSceneYaml);
            try
            {
                TheNativeCanvasTakesTheOptionsValueAndOpenState(scenePath);
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void TheNativeCanvasTakesTheOptionsValueAndOpenState(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                IUiProvider? provider = Ui.Provider;
                Check.That("The bridge installs the real UI provider", provider is RuntimeUiProvider);
                if (provider == null)
                {
                    return;
                }

                Dropdown? dropdown = FindDropdown();
                if (dropdown == null)
                {
                    return;
                }

                ulong objectId = dropdown.NativeObjectId;
                dropdown.options = new List<Dropdown.OptionData>
                {
                    new Dropdown.OptionData("Alpha"),
                    new Dropdown.OptionData("Beta"),
                };

                // The native canvas reports a selection change only when it
                // knows the option list, so the reported change proves that
                // the managed options reached the native canvas.
                Check.Equal(
                    "The native canvas accepts the selection",
                    0,
                    provider.SetDropdownValue(objectId, 1, notify: true));

                List<UiDropdownValueChangedEvent> events =
                    new List<UiDropdownValueChangedEvent>();
                Check.Equal(
                    "The native canvas reports the selection",
                    1,
                    provider.PollDropdownValueChanged(events));
                Check.That(
                    "The reported selection carries the dropdown",
                    events.Count > 0 && events[0].ObjectId == objectId);
                Check.Equal(
                    "The reported selection carries the index",
                    1,
                    events.Count > 0 ? events[0].Value : -1);

                Check.Equal(
                    "The native canvas accepts the open state",
                    0,
                    provider.SetDropdownOpen(objectId, true));
            }
        }

        private static Dropdown? FindDropdown()
        {
            GameObject? owner = GameObject.Find(FieldObjectName);
            Check.That("The scene field object exists once the scene loads", owner != null);
            if (owner == null)
            {
                return null;
            }

            Dropdown? dropdown = owner.GetComponent<Dropdown>();
            if (dropdown == null)
            {
                dropdown = owner.AddComponent<Dropdown>();
            }

            Check.That("The dropdown binds to the native scene object", dropdown.NativeObjectId != 0UL);
            return dropdown;
        }

        private const string DropdownSceneYaml = @"%YAML 1.1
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
--- !u!1 &20
GameObject:
  m_Name: ChoiceField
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
  m_Father: {fileID: 2}
  m_AnchorMin: {x: 0.5, y: 0.5}
  m_AnchorMax: {x: 0.5, y: 0.5}
  m_AnchoredPosition: {x: 0, y: 0}
  m_SizeDelta: {x: 200, y: 40}
  m_Pivot: {x: 0.5, y: 0.5}
";
    }
}
