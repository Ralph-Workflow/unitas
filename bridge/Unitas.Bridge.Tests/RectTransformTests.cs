using System;
using System.IO;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The managed RectTransform forwards the anchors, pivot, size delta, and
    /// anchored position onto the native canvas rect, and the native canvas
    /// resolves them with the Unity anchor, pivot, size, and position maths.
    ///
    /// The expected values come from the Unity 2022.3 LTS documented
    /// RectTransform behaviour, not from a run of the code under test and not
    /// from an observed Unity run, because no Unity is installed here:
    ///
    /// - The size of a rect is the anchor span of the parent plus the size
    ///   delta.
    /// - The pivot of a rect sits at the lower left anchor of the parent plus
    ///   the anchor span times the pivot plus the anchored position.
    /// - The rect starts at the pivot minus the pivot times the size.
    /// - GetWorldCorners reports the bottom left, top left, top right, and
    ///   bottom right corners of that rect.
    ///
    /// The canvas of the bridge host resolves against the runtime default UI
    /// reference resolution of 800 by 600 pixels, because the test scene
    /// carries no camera viewport and no canvas scaler.
    /// </summary>
    public static class RectTransformTests
    {
        private const double FrameSeconds = 0.016;
        private const float CanvasWidth = 800f;
        private const float CanvasHeight = 600f;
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
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_rect_transform_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "rect_transform.unity");
            File.WriteAllText(scenePath, EmptySceneYaml);
            try
            {
                AnchorsPivotAndSizeRoundTripThroughTheNativeRect(scenePath);
                OffsetsFollowTheParentRect(scenePath);
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void AnchorsPivotAndSizeRoundTripThroughTheNativeRect(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject owner = new GameObject("RectPanel");
                try
                {
                    RectTransform? rect = owner.AddComponent<RectTransform>();
                    Check.That("The RectTransform attaches to its game object", rect != null);
                    if (rect == null)
                    {
                        return;
                    }

                    Check.That("The RectTransform binds to the native object", rect.NativeObjectId != 0UL);

                    rect.anchorMin = new Vector2(0f, 0f);
                    rect.anchorMax = new Vector2(0f, 0f);
                    rect.pivot = new Vector2(0f, 0f);
                    rect.sizeDelta = new Vector2(120f, 40f);
                    rect.anchoredPosition = new Vector2(30f, 20f);

                    Vector3[] corners = new Vector3[4];
                    rect.GetWorldCorners(corners);
                    Check.Equal("The lower left corner follows the anchored position", 30f, corners[0].x);
                    Check.Equal("The lower left corner keeps the anchor height", 20f, corners[0].y);
                    Check.Equal("The top left corner keeps the rect height", 60f, corners[1].y);
                    Check.Equal("The top right corner follows the rect width", 150f, corners[2].x);
                    Check.Equal("The top right corner keeps the rect height", 60f, corners[2].y);
                    Check.Equal("The bottom right corner follows the rect width", 150f, corners[3].x);
                    Check.Equal("The bottom right corner keeps the anchor height", 20f, corners[3].y);

                    rect.pivot = new Vector2(1f, 1f);
                    rect.GetWorldCorners(corners);
                    Check.Equal("The pivot moves the lower left corner to the pivot", -90f, corners[0].x);
                    Check.Equal("The pivot moves the lower left corner to the pivot", -20f, corners[0].y);
                    Check.Equal("The pivot keeps the top left corner on the left edge", -90f, corners[1].x);
                    Check.Equal("The pivot moves the top left corner by the pivot height", 20f, corners[1].y);
                    Check.Equal("The pivot keeps the top right corner at the anchored position", 30f, corners[2].x);
                    Check.Equal("The pivot keeps the bottom right corner at the anchored position", 30f, corners[3].x);
                    Check.Equal("The pivot moves the bottom right corner by the pivot height", -20f, corners[3].y);

                    rect.anchorMin = new Vector2(0f, 0f);
                    rect.anchorMax = new Vector2(1f, 1f);
                    rect.pivot = new Vector2(0.5f, 0.5f);
                    rect.sizeDelta = new Vector2(-20f, -20f);
                    rect.anchoredPosition = Vector2.zero;
                    rect.GetWorldCorners(corners);
                    Check.Equal("The stretched rect keeps the canvas inset on the left", 10f, corners[0].x);
                    Check.Equal("The stretched rect keeps the canvas inset at the bottom", 10f, corners[0].y);
                    Check.Equal("The stretched rect keeps the canvas inset on the right", CanvasWidth - 10f, corners[2].x);
                    Check.Equal("The stretched rect keeps the canvas inset at the top", CanvasHeight - 10f, corners[2].y);
                    Check.Equal("The stretched rect keeps the canvas inset on the right", CanvasWidth - 10f, corners[3].x);
                    Check.Equal("The stretched rect keeps the canvas inset at the top", CanvasHeight - 10f, corners[1].y);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }

        private static void OffsetsFollowTheParentRect(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject owner = new GameObject("RectOffsets");
                try
                {
                    RectTransform? rect = owner.AddComponent<RectTransform>();
                    if (rect == null)
                    {
                        Check.That("The RectTransform attaches to its game object", false);
                        return;
                    }

                    rect.anchorMin = new Vector2(0f, 0f);
                    rect.anchorMax = new Vector2(0f, 0f);
                    rect.pivot = new Vector2(0f, 0f);
                    rect.sizeDelta = new Vector2(120f, 40f);
                    rect.anchoredPosition = new Vector2(30f, 20f);

                    Check.Equal(
                        "The offset min is the lower left corner relative to the parent",
                        30f,
                        rect.offsetMin.x);
                    Check.Equal(
                        "The offset min is the lower left corner relative to the parent",
                        20f,
                        rect.offsetMin.y);
                    Check.Equal(
                        "The offset max is the upper right corner relative to the parent",
                        150f - CanvasWidth,
                        rect.offsetMax.x);
                    Check.Equal(
                        "The offset max is the upper right corner relative to the parent",
                        60f - CanvasHeight,
                        rect.offsetMax.y);

                    rect.offsetMin = new Vector2(10f, 10f);
                    Check.Equal(
                        "The offset min setter moves the lower left corner",
                        10f,
                        rect.offsetMin.x);
                    Check.Equal(
                        "The offset min setter keeps the upper right corner",
                        150f - CanvasWidth,
                        rect.offsetMax.x);
                    Check.Equal(
                        "The offset min setter keeps the upper right corner",
                        60f - CanvasHeight,
                        rect.offsetMax.y);
                    Check.Equal("The rect width follows the offset min setter", 140f, rect.rect.width);
                    Check.Equal("The rect height follows the offset min setter", 50f, rect.rect.height);

                    Vector3[] corners = new Vector3[4];
                    rect.GetWorldCorners(corners);
                    Check.Equal("The offset min setter moves the native lower left corner", 10f, corners[0].x);
                    Check.Equal("The offset min setter moves the native lower left corner", 10f, corners[0].y);
                    Check.Equal("The offset min setter keeps the native upper right corner", 150f, corners[2].x);
                    Check.Equal("The offset min setter keeps the native upper right corner", 60f, corners[2].y);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }
    }
}
