using System;
using System.Collections.Generic;
using System.IO;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The managed dropdown pushes its options, its selection and its open
    /// state to the native canvas, and the selection the native canvas made
    /// reaches the managed dropdown.
    /// </summary>
    public static class DropdownPushTests
    {
        private const double FrameSeconds = 0.016;
        private const string FieldObjectName = "ChoiceField";

        public static void Run()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_dropdown_push_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "dropdown.unity");
            File.WriteAllText(scenePath, DropdownSceneYaml);
            try
            {
                TheDropdownPushesItsOptionsValueAndOpenState(scenePath);
                TheNativeSelectionReachesTheManagedDropdown(scenePath);
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void TheDropdownPushesItsOptionsValueAndOpenState(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                RecordingProvider provider = new RecordingProvider();
                IUiProvider? previous = Ui.Provider;
                Ui.Provider = provider;
                try
                {
                    Dropdown? dropdown = FindDropdown();
                    if (dropdown == null)
                    {
                        return;
                    }

                    dropdown.options = new List<Dropdown.OptionData>
                    {
                        new Dropdown.OptionData("Alpha"),
                        new Dropdown.OptionData("Beta"),
                    };
                    Check.That(
                        "The dropdown pushes its options to the provider",
                        provider.OptionPushes.Count == 1);
                    Check.Equal(
                        "The pushed options carry the managed texts",
                        "Alpha|Beta",
                        provider.OptionPushes.Count > 0 ? provider.OptionPushes[0] : string.Empty);

                    dropdown.value = 1;
                    Check.Equal("The dropdown pushes the selected index", 1, provider.LastValue);
                    Check.That("The dropdown does not notify the native side of its own change", !provider.LastNotify);
                    Check.Equal("The dropdown keeps the selected index", 1, dropdown.value);

                    provider.QueuePointerClick(dropdown.NativeObjectId);
                    Ui.PumpPointerEvents();

                    Check.That("The native click opens the option list", provider.LastOpen);
                    Check.That("The managed dropdown reports the open list", dropdown.IsOpen());
                }
                finally
                {
                    Ui.Provider = previous;
                }
            }
        }

        private static void TheNativeSelectionReachesTheManagedDropdown(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                RecordingProvider provider = new RecordingProvider();
                IUiProvider? previous = Ui.Provider;
                Ui.Provider = provider;
                try
                {
                    Dropdown? dropdown = FindDropdown();
                    if (dropdown == null)
                    {
                        return;
                    }

                    int changes = 0;
                    int reported = -1;
                    dropdown.onValueChanged.AddListener(value =>
                    {
                        changes++;
                        reported = value;
                    });

                    provider.QueuePointerClick(dropdown.NativeObjectId);
                    Ui.PumpPointerEvents();
                    Check.That("The option list is open before the native selection", dropdown.IsOpen());

                    provider.Pending.Add(
                        new UiDropdownValueChangedEvent(dropdown.NativeObjectId, 1));
                    Ui.PumpPointerEvents();

                    Check.Equal("The native selection reaches the managed dropdown", 1, changes);
                    Check.Equal("The managed dropdown reports the native selection", 1, reported);
                    Check.Equal("The managed dropdown keeps the native selection", 1, dropdown.value);
                    Check.That("The native selection closes the option list", !dropdown.IsOpen());
                }
                finally
                {
                    Ui.Provider = previous;
                }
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

        /// <summary>
        /// Records what the managed dropdown pushes and hands the managed
        /// layer the pointer events and the value changes the native side
        /// would report.
        /// </summary>
        private sealed class RecordingProvider : IUiProvider
        {
            internal readonly List<string> OptionPushes = new List<string>();
            internal readonly List<UiDropdownValueChangedEvent> Pending =
                new List<UiDropdownValueChangedEvent>();
            internal int LastValue = -1;
            internal bool LastNotify;
            internal bool LastOpen;

            private readonly List<ulong[]> _pointerEvents = new List<ulong[]>();

            internal void QueuePointerClick(ulong objectId)
            {
                _pointerEvents.Add(new ulong[]
                {
                    (ulong)(int)UnityEngine.EventSystems.PointerEventKind.Click,
                    objectId,
                    0UL,
                });
            }

            public int SetText(ulong objectId, string text) => 0;

            public int SetTextStyle(ulong objectId, float fontSize, Color color) => 0;

            public int SetTextLayout(
                ulong objectId,
                TextAnchor alignment,
                HorizontalWrapMode horizontalOverflow,
                VerticalWrapMode verticalOverflow,
                float lineSpacing) => 0;

            public bool IsPointerOver() => false;

            public int PollPointerEvents(ulong[] events)
            {
                int count = 0;
                for (int index = 0; index < _pointerEvents.Count; index++)
                {
                    ulong[] pointerEvent = _pointerEvents[index];
                    for (int word = 0; word < pointerEvent.Length; word++)
                    {
                        events[(count * 3) + word] = pointerEvent[word];
                    }
                    count++;
                }
                _pointerEvents.Clear();
                return count;
            }

            public int SetDropdownOptions(ulong objectId, string[] options)
            {
                OptionPushes.Add(string.Join("|", options));
                return 0;
            }

            public int SetDropdownValue(ulong objectId, int value, bool notify)
            {
                LastValue = value;
                LastNotify = notify;
                return 0;
            }

            public int SetDropdownOpen(ulong objectId, bool open)
            {
                LastOpen = open;
                return 0;
            }

            public int PollDropdownValueChanged(List<UiDropdownValueChangedEvent> events)
            {
                events.AddRange(Pending);
                Pending.Clear();
                return events.Count;
            }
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
--- !u!223 &4
Canvas:
  m_GameObject: {fileID: 1}
  m_Enabled: 1
  m_RenderMode: 0
  m_SortingOrder: 0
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
