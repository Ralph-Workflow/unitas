using System;
using System.IO;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// Managed RectTransform follows native canvas rect authority through the
    /// get/set/corners ABI. Expected values come from Unity 2022.3 LTS
    /// RectTransform maths:
    ///
    /// - size = parentAnchorSpan + sizeDelta
    /// - pivot sits at lower-left anchor + span * pivot + anchoredPosition
    /// - offsetMin/offsetMax are relative to the anchors, not the parent edges
    /// - GetWorldCorners reports BL, TL, TR, BR
    ///
    /// The bridge host canvas uses the runtime default UI reference resolution
    /// of 800 by 600 when the scene carries no camera viewport or scaler.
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
                PointAnchorPivotAndSizeRoundTripThroughNative(scenePath);
                StretchAndNonzeroAnchorCases(scenePath);
                OffsetsAreAnchorRelative(scenePath);
                RejectedValuesDoNotStickInGetters(scenePath);
                RectTransformIsGameObjectTransformIdentity(scenePath);
                PropertyReadsDoNotMutateCorners(scenePath);
                PropertyReadsDoNotAllocate(scenePath);
            }
            finally
            {
                Directory.Delete(tempDir, true);
            }
        }

        private static void PointAnchorPivotAndSizeRoundTripThroughNative(string scenePath)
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

                    Check.Equal("Native readback keeps anchorMin.x", 0f, rect.anchorMin.x);
                    Check.Equal("Native readback keeps anchorMin.y", 0f, rect.anchorMin.y);
                    Check.Equal("Native readback keeps sizeDelta.x", 120f, rect.sizeDelta.x);
                    Check.Equal("Native readback keeps sizeDelta.y", 40f, rect.sizeDelta.y);
                    Check.Equal("Native readback keeps anchoredPosition.x", 30f, rect.anchoredPosition.x);
                    Check.Equal("Native readback keeps anchoredPosition.y", 20f, rect.anchoredPosition.y);
                    Check.Equal("Native readback keeps pivot.x", 0f, rect.pivot.x);
                    Check.Equal("Native readback keeps pivot.y", 0f, rect.pivot.y);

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
                    Check.Equal("Native readback keeps the updated pivot.x", 1f, rect.pivot.x);
                    Check.Equal("Native readback keeps the updated pivot.y", 1f, rect.pivot.y);
                    rect.GetWorldCorners(corners);
                    Check.Equal("The pivot moves the lower left corner to the pivot", -90f, corners[0].x);
                    Check.Equal("The pivot moves the lower left corner to the pivot", -20f, corners[0].y);
                    Check.Equal("The pivot keeps the top left corner on the left edge", -90f, corners[1].x);
                    Check.Equal("The pivot moves the top left corner by the pivot height", 20f, corners[1].y);
                    Check.Equal("The pivot keeps the top right corner at the anchored position", 30f, corners[2].x);
                    Check.Equal("The pivot keeps the bottom right corner at the anchored position", 30f, corners[3].x);
                    Check.Equal("The pivot moves the bottom right corner by the pivot height", -20f, corners[3].y);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }

        private static void StretchAndNonzeroAnchorCases(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject owner = new GameObject("RectStretch");
                try
                {
                    RectTransform? rect = owner.AddComponent<RectTransform>();
                    if (rect == null)
                    {
                        Check.That("The RectTransform attaches for stretch cases", false);
                        return;
                    }

                    rect.anchorMin = new Vector2(0f, 0f);
                    rect.anchorMax = new Vector2(1f, 1f);
                    rect.pivot = new Vector2(0.5f, 0.5f);
                    rect.sizeDelta = new Vector2(-20f, -20f);
                    rect.anchoredPosition = Vector2.zero;

                    Vector3[] corners = new Vector3[4];
                    rect.GetWorldCorners(corners);
                    Check.Equal("The stretched rect keeps the canvas inset on the left", 10f, corners[0].x);
                    Check.Equal("The stretched rect keeps the canvas inset at the bottom", 10f, corners[0].y);
                    Check.Equal("The stretched rect keeps the canvas inset on the right", CanvasWidth - 10f, corners[2].x);
                    Check.Equal("The stretched rect keeps the canvas inset at the top", CanvasHeight - 10f, corners[2].y);
                    Check.Equal("The stretched rect keeps the canvas inset on the right", CanvasWidth - 10f, corners[3].x);
                    Check.Equal("The stretched rect keeps the canvas inset at the top", CanvasHeight - 10f, corners[1].y);

                    rect.anchorMin = new Vector2(1f, 1f);
                    rect.anchorMax = new Vector2(1f, 1f);
                    rect.pivot = new Vector2(1f, 1f);
                    rect.sizeDelta = new Vector2(80f, 30f);
                    rect.anchoredPosition = new Vector2(-12f, -8f);
                    rect.GetWorldCorners(corners);
                    Check.Equal("Nonzero top-right anchor places the top right corner", CanvasWidth - 12f, corners[2].x);
                    Check.Equal("Nonzero top-right anchor places the top right corner", CanvasHeight - 8f, corners[2].y);
                    Check.Equal("Nonzero top-right anchor keeps width from sizeDelta", CanvasWidth - 12f - 80f, corners[0].x);
                    Check.Equal("Nonzero top-right anchor keeps height from sizeDelta", CanvasHeight - 8f - 30f, corners[0].y);

                    Check.Equal("Native readback keeps nonzero anchorMin.x", 1f, rect.anchorMin.x);
                    Check.Equal("Native readback keeps nonzero anchorMax.y", 1f, rect.anchorMax.y);
                    Check.Equal("Native readback keeps nonzero anchoredPosition.x", -12f, rect.anchoredPosition.x);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }

        private static void OffsetsAreAnchorRelative(string scenePath)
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
                        "The offset min is the lower left corner relative to the lower left anchor",
                        30f,
                        rect.offsetMin.x);
                    Check.Equal(
                        "The offset min is the lower left corner relative to the lower left anchor",
                        20f,
                        rect.offsetMin.y);
                    Check.Equal(
                        "The offset max is the upper right corner relative to the upper right anchor",
                        150f,
                        rect.offsetMax.x);
                    Check.Equal(
                        "The offset max is the upper right corner relative to the upper right anchor",
                        60f,
                        rect.offsetMax.y);

                    rect.offsetMin = new Vector2(10f, 10f);
                    Check.Equal(
                        "The offset min setter moves the lower left corner",
                        10f,
                        rect.offsetMin.x);
                    Check.Equal(
                        "The offset min setter keeps the upper right corner",
                        150f,
                        rect.offsetMax.x);
                    Check.Equal(
                        "The offset min setter keeps the upper right corner",
                        60f,
                        rect.offsetMax.y);
                    Check.Equal("The rect width follows the offset min setter", 140f, rect.rect.width);
                    Check.Equal("The rect height follows the offset min setter", 50f, rect.rect.height);

                    Vector3[] corners = new Vector3[4];
                    rect.GetWorldCorners(corners);
                    Check.Equal("The offset min setter moves the native lower left corner", 10f, corners[0].x);
                    Check.Equal("The offset min setter moves the native lower left corner", 10f, corners[0].y);
                    Check.Equal("The offset min setter keeps the native upper right corner", 150f, corners[2].x);
                    Check.Equal("The offset min setter keeps the native upper right corner", 60f, corners[2].y);

                    rect.anchorMin = new Vector2(0.25f, 0.25f);
                    rect.anchorMax = new Vector2(0.75f, 0.75f);
                    rect.pivot = new Vector2(0.5f, 0.5f);
                    rect.sizeDelta = new Vector2(-40f, -20f);
                    rect.anchoredPosition = new Vector2(5f, -3f);
                    Check.Equal(
                        "Stretch offsets stay anchor-relative on x min",
                        rect.anchoredPosition.x - (rect.sizeDelta.x * rect.pivot.x),
                        rect.offsetMin.x);
                    Check.Equal(
                        "Stretch offsets stay anchor-relative on y min",
                        rect.anchoredPosition.y - (rect.sizeDelta.y * rect.pivot.y),
                        rect.offsetMin.y);
                    Check.Equal(
                        "Stretch offsets stay anchor-relative on x max",
                        rect.anchoredPosition.x + (rect.sizeDelta.x * (1f - rect.pivot.x)),
                        rect.offsetMax.x);
                    Check.Equal(
                        "Stretch offsets stay anchor-relative on y max",
                        rect.anchoredPosition.y + (rect.sizeDelta.y * (1f - rect.pivot.y)),
                        rect.offsetMax.y);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }

        private static void RejectedValuesDoNotStickInGetters(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject owner = new GameObject("RectReject");
                try
                {
                    RectTransform? rect = owner.AddComponent<RectTransform>();
                    if (rect == null)
                    {
                        Check.That("The RectTransform attaches for rejection cases", false);
                        return;
                    }

                    rect.anchorMin = new Vector2(0.2f, 0.3f);
                    rect.anchorMax = new Vector2(0.4f, 0.5f);
                    rect.pivot = new Vector2(0.25f, 0.75f);
                    rect.sizeDelta = new Vector2(64f, 32f);
                    rect.anchoredPosition = new Vector2(11f, 17f);

                    Vector2 beforeMin = rect.anchorMin;
                    Vector2 beforeMax = rect.anchorMax;
                    Vector2 beforePivot = rect.pivot;
                    Vector2 beforeSize = rect.sizeDelta;
                    Vector2 beforePos = rect.anchoredPosition;

                    rect.anchorMin = new Vector2(float.NaN, 0.3f);
                    Check.Equal("Rejected nonfinite anchorMin.x does not stick", beforeMin.x, rect.anchorMin.x);
                    Check.Equal("Rejected nonfinite anchorMin.y does not stick", beforeMin.y, rect.anchorMin.y);
                    Check.Equal("Rejected nonfinite set leaves anchorMax.x", beforeMax.x, rect.anchorMax.x);
                    Check.Equal("Rejected nonfinite set leaves sizeDelta.x", beforeSize.x, rect.sizeDelta.x);
                    Check.Equal("Rejected nonfinite set leaves anchoredPosition.y", beforePos.y, rect.anchoredPosition.y);
                    Check.Equal("Rejected nonfinite set leaves pivot.x", beforePivot.x, rect.pivot.x);

                    rect.sizeDelta = new Vector2(float.PositiveInfinity, 32f);
                    Check.Equal("Rejected nonfinite sizeDelta.x does not stick", beforeSize.x, rect.sizeDelta.x);
                    Check.Equal("Rejected nonfinite sizeDelta.y does not stick", beforeSize.y, rect.sizeDelta.y);

                    rect.anchoredPosition = new Vector2(11f, float.NegativeInfinity);
                    Check.Equal(
                        "Rejected nonfinite anchoredPosition.y does not stick",
                        beforePos.y,
                        rect.anchoredPosition.y);
                    Check.Equal(
                        "Rejected nonfinite anchoredPosition.x does not stick",
                        beforePos.x,
                        rect.anchoredPosition.x);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }

        private static void RectTransformIsGameObjectTransformIdentity(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject owner = new GameObject("RectIdentity");
                try
                {
                    Check.That(
                        "A fresh game object starts with a plain Transform",
                        owner.transform != null && owner.transform is not RectTransform);

                    RectTransform? rect = owner.AddComponent<RectTransform>();
                    Check.That("AddComponent returns a RectTransform", rect != null);
                    if (rect == null)
                    {
                        return;
                    }

                    Check.That("go.transform is RectTransform after AddComponent", owner.transform is RectTransform);
                    RectTransform? asTransform = owner.transform as RectTransform;
                    Check.That(
                        "(RectTransform)go.transform is the attached component",
                        asTransform != null && ReferenceEquals(rect, asTransform));
                    Check.That(
                        "GetComponent Transform returns the RectTransform",
                        ReferenceEquals(rect, owner.GetComponent<Transform>()));
                    Check.That(
                        "Only one Transform remains on the game object",
                        CountTransforms(owner) == 1);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }

        private static void PropertyReadsDoNotMutateCorners(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject owner = new GameObject("RectStable");
                try
                {
                    RectTransform? rect = owner.AddComponent<RectTransform>();
                    if (rect == null)
                    {
                        Check.That("The RectTransform attaches for layout stability", false);
                        return;
                    }

                    rect.anchorMin = new Vector2(0.1f, 0.2f);
                    rect.anchorMax = new Vector2(0.7f, 0.9f);
                    rect.pivot = new Vector2(0.3f, 0.6f);
                    rect.sizeDelta = new Vector2(-16f, 24f);
                    rect.anchoredPosition = new Vector2(4f, -6f);

                    Vector3[] before = new Vector3[4];
                    Vector3[] after = new Vector3[4];
                    rect.GetWorldCorners(before);

                    _ = rect.anchorMin;
                    _ = rect.anchorMax;
                    _ = rect.anchoredPosition;
                    _ = rect.sizeDelta;
                    _ = rect.pivot;
                    _ = rect.offsetMin;
                    _ = rect.offsetMax;
                    _ = rect.rect;

                    rect.GetWorldCorners(after);
                    Check.Equal("Property reads leave corner 0.x unchanged", before[0].x, after[0].x);
                    Check.Equal("Property reads leave corner 0.y unchanged", before[0].y, after[0].y);
                    Check.Equal("Property reads leave corner 1.x unchanged", before[1].x, after[1].x);
                    Check.Equal("Property reads leave corner 1.y unchanged", before[1].y, after[1].y);
                    Check.Equal("Property reads leave corner 2.x unchanged", before[2].x, after[2].x);
                    Check.Equal("Property reads leave corner 2.y unchanged", before[2].y, after[2].y);
                    Check.Equal("Property reads leave corner 3.x unchanged", before[3].x, after[3].x);
                    Check.Equal("Property reads leave corner 3.y unchanged", before[3].y, after[3].y);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }

        private static void PropertyReadsDoNotAllocate(string scenePath)
        {
            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(scenePath);
                host.Tick(FrameSeconds);

                GameObject owner = new GameObject("RectAlloc");
                try
                {
                    RectTransform? rect = owner.AddComponent<RectTransform>();
                    if (rect == null)
                    {
                        Check.That("The RectTransform attaches for allocation stability", false);
                        return;
                    }

                    rect.anchorMin = new Vector2(0.1f, 0.2f);
                    rect.anchorMax = new Vector2(0.7f, 0.9f);
                    rect.pivot = new Vector2(0.3f, 0.6f);
                    rect.sizeDelta = new Vector2(-16f, 24f);
                    rect.anchoredPosition = new Vector2(4f, -6f);

                    Vector3[] corners = new Vector3[4];
                    WarmPropertyReads(rect, corners);
                    long before = GC.GetAllocatedBytesForCurrentThread();
                    WarmPropertyReads(rect, corners);
                    long after = GC.GetAllocatedBytesForCurrentThread();
                    Check.That(
                        "Steady-state RectTransform property reads allocate no managed bytes",
                        after == before);
                }
                finally
                {
                    UnityEngine.Object.DestroyImmediate(owner);
                }
            }
        }

        private static void WarmPropertyReads(RectTransform rect, Vector3[] corners)
        {
            _ = rect.anchorMin;
            _ = rect.anchorMax;
            _ = rect.anchoredPosition;
            _ = rect.sizeDelta;
            _ = rect.pivot;
            _ = rect.offsetMin;
            _ = rect.offsetMax;
            _ = rect.rect;
            rect.GetWorldCorners(corners);
        }

        private static int CountTransforms(GameObject owner)
        {
            int count = 0;
            Transform[] transforms = owner.GetComponents<Transform>();
            for (int i = 0; i < transforms.Length; i++)
            {
                if (transforms[i] != null && !transforms[i].IsDestroyed)
                {
                    count++;
                }
            }

            return count;
        }
    }
}
