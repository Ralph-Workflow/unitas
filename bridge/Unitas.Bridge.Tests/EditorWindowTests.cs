using System;
using System.Collections.Generic;
using System.Linq;
using UnityEditor;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>A window the test opens and the editor draws.</summary>
    public sealed class EditorWindowProbe : EditorWindow
    {
        public int DrawCount { get; private set; }

        protected override void OnGUI()
        {
            DrawCount++;
            GUI.Label(new Rect(0f, 0f, 120f, 20f), "probe");
        }
    }

    /// <summary>The data the custom inspector draws and edits.</summary>
    public sealed class EditorWindowAssetProbe : ScriptableObject
    {
        public int count = 3;

        public override void OnValidate()
        {
            if (count < 0)
            {
                count = 0;
            }
        }
    }

    /// <summary>The custom inspector of the probe data.</summary>
    [CustomEditor(typeof(EditorWindowAssetProbe))]
    public sealed class EditorWindowAssetProbeEditor : Editor
    {
        public EditorWindowAssetProbeEditor(UnityEngine.Object target)
            : base(target)
        {
        }

        public static int DrawCount { get; set; }

        public static List<string> DrawnLabels { get; } = new List<string>();

        public override void OnInspectorGUI()
        {
            DrawCount++;
            string label = "count: " + ((EditorWindowAssetProbe)target).count;
            DrawnLabels.Add(label);
            GUI.Label(new Rect(0f, 0f, 120f, 20f), label);
        }

        /// <summary>
        /// Applies an edit the way an inspector does: the value is written, the
        /// object validates it, and the edit is recorded so it can be undone.
        /// </summary>
        public void ApplyCountEdit(int value)
        {
            EditorWindowAssetProbe asset = (EditorWindowAssetProbe)target;
            int previous = asset.count;
            asset.count = value;
            asset.OnValidate();
            MenuItem.RecordAttributedMutation(
                "Object:" + asset.name,
                "Inspector.Edit",
                () => { asset.count = previous; });
        }
    }

    public static class EditorWindowTests
    {
        public static void Run()
        {
            TestEditorWindowPositionSizeAndRegistration();
            TestWindowDrawsThroughTheImguiProvider();
            TestCustomEditorDrawsTheSelectedScriptableObject();
            TestWindowMenuItemAppearsInTheCommandPalette();
            TestInspectorEditValidatesAndUndoes();
        }

        private static void TestEditorWindowPositionSizeAndRegistration()
        {
            EditorWindowProbe window = new EditorWindowProbe();
            Check.Equal("A new window opens at the origin", 0f, window.position.x);
            Check.Equal("A new window opens with the default width", EditorWindow.DefaultWidth, window.position.width);
            Check.Equal("A new window opens with the default height", EditorWindow.DefaultHeight, window.position.height);
            Check.Equal("A new window takes the name of its type", "EditorWindowProbe", window.title);
            Check.Equal("A new window is closed", false, window.IsOpen);

            window.position = new Rect(40f, 60f, 320f, 240f);
            window.minSize = new Vector2(200f, 150f);
            Check.Equal("A window keeps the position it is given", 40f, window.position.x);
            Check.Equal("A window keeps the size it is given", 320f, window.position.width);
            Check.Equal("A window keeps the smallest size it is given", 200f, window.minSize.x);

            window.Show();
            Check.Equal("A shown window is open", true, window.IsOpen);
            Check.That("A shown window is registered with the editor", EditorWindow.OpenWindows.Contains(window));

            window.Close();
            Check.Equal("A closed window is not open", false, window.IsOpen);
            Check.That("A closed window is not registered with the editor", !EditorWindow.OpenWindows.Contains(window));
        }

        private static void TestWindowDrawsThroughTheImguiProvider()
        {
            FakeImguiProvider provider = new FakeImguiProvider();
            IImguiProvider? savedProvider = Imgui.Provider;
            Imgui.Provider = provider;
            try
            {
                EditorWindowProbe window = new EditorWindowProbe();
                window.title = "Wave Designer";
                window.position = new Rect(10f, 20f, 300f, 200f);
                window.Show();
                try
                {
                    EditorWindowHost.DrawFrame();

                    Check.That("The window drew through the IMGUI provider", window.DrawCount > 0);
                    Check.Equal("The host counted the window draw", true, EditorWindowHost.DrawCount > 0);
                    Check.Equal("The host names the window it drew", "Wave Designer", EditorWindowHost.LastDrawnWindow);
                    Check.That("The provider drew the title of the window", provider.DrawnTexts.Count > 0);
                    Check.That("The provider drew the title of the window", provider.DrawnTexts.Contains("Wave Designer"));
                    Check.That("The provider placed the window", provider.WindowRectCount > 0);
                    Check.Equal("The provider laid out a control", true, provider.ControlRectCount > 0);
                }
                finally
                {
                    window.Close();
                }
            }
            finally
            {
                Imgui.Provider = savedProvider;
            }
        }

        private static void TestCustomEditorDrawsTheSelectedScriptableObject()
        {
            FakeImguiProvider provider = new FakeImguiProvider();
            IImguiProvider? savedProvider = Imgui.Provider;
            Imgui.Provider = provider;
            EditorWindowAssetProbeEditor.DrawCount = 0;
            EditorWindowAssetProbeEditor.DrawnLabels.Clear();
            EditorWindowAssetProbe? asset = null;
            try
            {
                Editor.RegisterCustomEditor(
                    typeof(EditorWindowAssetProbe),
                    target => new EditorWindowAssetProbeEditor(target));

                asset = new EditorWindowAssetProbe();
                asset.count = 7;

                Editor? editor = Editor.CreateEditor(asset);
                Check.That("The custom editor is created for the selected ScriptableObject", editor is EditorWindowAssetProbeEditor);
                Check.That("The editor knows the type it inspects", Editor.InspectedTypes.Contains(typeof(EditorWindowAssetProbe)));

                EditorWindowProbe window = new EditorWindowProbe { target = asset };
                window.Show();
                try
                {
                    EditorWindowHost.DrawFrame();

                    Check.That("The custom inspector drew through the IMGUI provider", EditorWindowAssetProbeEditor.DrawCount > 0);
                    Check.Equal("The custom inspector drew the value of the object", "count: 7", EditorWindowAssetProbeEditor.DrawnLabels[0]);
                    Check.That("The provider drew the label of the inspector", provider.DrawnTexts.Contains("count: 7"));
                }
                finally
                {
                    window.Close();
                }

                Check.That("An object without a custom editor has no inspector", Editor.CreateEditor(new ScriptableObject()) == null);
            }
            finally
            {
                Imgui.Provider = savedProvider;
                if (asset != null)
                {
                    ScriptableObject.Destroy(asset);
                }
            }
        }

        private static void TestWindowMenuItemAppearsInTheCommandPalette()
        {
            MenuItem.ClearRegisteredCommands();
            try
            {
                EditorWindowProbe window = new EditorWindowProbe();
                MenuItem.RegisterCommand(
                    "Window/Wave Designer",
                    () => window.Show(),
                    priority: 100,
                    assemblyName: "Unitas.Bridge.Tests",
                    declaringTypeName: "Unitas.Bridge.Tests.EditorWindowTests",
                    methodName: "OpenWaveDesigner");

                IReadOnlyList<MenuCommandDescriptor> palette = MenuItem.GetCommandPaletteEntries();
                Check.Equal("The command palette lists the window item", 1, palette.Count);
                Check.Equal("The window item keeps its menu path", "Window/Wave Designer", palette[0].MenuPath);
                Check.Equal("The window item keeps its priority", 100, palette[0].Priority);

                MenuCommandInvocationResult invocation = MenuItem.Invoke("Window/Wave Designer", "session-u5");
                Check.Equal("The window item runs", true, invocation.Succeeded);
                Check.That("The window item opened the window", window.IsOpen);
                window.Close();
            }
            finally
            {
                MenuItem.ClearRegisteredCommands();
            }
        }

        private static void TestInspectorEditValidatesAndUndoes()
        {
            MenuItem.ClearRegisteredCommands();
            EditorUtility.ClearDialogState();
            EditorUtility.CurrentAgentSessionId = "session-u5";
            try
            {
                EditorWindowAssetProbe asset = new EditorWindowAssetProbe();
                asset.count = 3;
                EditorWindowAssetProbeEditor editor = new EditorWindowAssetProbeEditor(asset);

                editor.ApplyCountEdit(-5);
                Check.Equal("The edited value is clamped by OnValidate", 0, asset.count);

                bool undone = MenuItem.UndoLastMutationForSession("session-u5");
                Check.Equal("The edit is undone", true, undone);
                Check.Equal("The undo restores the value the object held", 3, asset.count);
            }
            finally
            {
                EditorUtility.CurrentAgentSessionId = null;
                MenuItem.ClearRegisteredCommands();
            }
        }

        /// <summary>The provider the test draws through.</summary>
        private sealed class FakeImguiProvider : IImguiProvider
        {
            private readonly Dictionary<int, Rect> controlRects = new Dictionary<int, Rect>();
            private readonly Dictionary<int, Rect> windowRects = new Dictionary<int, Rect>();

            public int BeginFrameCount { get; private set; }

            public int ControlRectCount => controlRects.Count;

            public int WindowRectCount => windowRects.Count;

            public List<string> DrawnTexts { get; } = new List<string>();

            public void BeginFrame()
            {
                BeginFrameCount++;
                controlRects.Clear();
            }

            public bool TryGetNextEvent(out Event guiEvent)
            {
                guiEvent = null!;
                return false;
            }

            public bool TryGetControlRect(int controlId, out Rect rect)
            {
                return controlRects.TryGetValue(controlId, out rect);
            }

            public void SetControlRect(int controlId, Rect rect)
            {
                controlRects[controlId] = rect;
            }

            public bool TryGetWindowRect(int windowId, out Rect rect)
            {
                return windowRects.TryGetValue(windowId, out rect);
            }

            public void SetWindowRect(int windowId, Rect rect)
            {
                windowRects[windowId] = rect;
            }

            public bool DragWindow(int windowId, Vector2 pointerPosition)
            {
                return false;
            }

            public void DrawRect(Rect rect, Color color)
            {
            }

            public void DrawText(Rect rect, string text, Color color, float fontSize)
            {
                DrawnTexts.Add(text);
            }

            public void ConsumeInput(int kind, int code)
            {
            }
        }
    }
}
