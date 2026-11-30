using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class PixelPerfectCameraTests
    {
        private const int AssetsPpu = 16;

        public static void Run()
        {
            PixelSnappingRoundsOwnerPositionToAssetsPpuGrid();
            PixelSnappingSurvivesParentTransform();
            PixelSnappingOffLeavesOwnerPositionUnchanged();
            PixelSnappingOffLeavesParentedOwnerPositionUnchanged();
            PixelSnappingSnapsNegativeWorldPositionToAssetsPpuGrid();
            PixelSnappingSnapsWorldPositionUnderTranslatedParent();
            PixelSnappingSnapsWorldPositionUnderRotatedParent();
            PixelSnappingSnapsWorldPositionUnderScaledParent();
        }

        private static void PixelSnappingRoundsOwnerPositionToAssetsPpuGrid()
        {
            GameObject owner = new GameObject("PixelPerfectSnapOn");
            Camera camera = owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = AssetsPpu;
            pixelPerfect.pixelSnapping = true;
            pixelPerfect.referenceResolution = new Vector2(320f, 180f);
            owner.transform.position = new Vector3(1.03f, -2.07f, 10f);

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera snaps owner x to assetsPPU grid", 1f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps owner y to assetsPPU grid", -2.0625f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves owner z unchanged when snapping", 10f, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera still applies orthographic size when snapping", 5.625f, camera.orthographicSize);
            Check.Equal("PixelPerfectCamera forces orthographic when snapping", true, camera.orthographic);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped owner", owner.transform.position, AssetsPpu);

            owner.transform.position = new Vector3(1.03f, -2.07f, 10f);

            pixelPerfect.OnEnable();

            Check.Equal("PixelPerfectCamera snaps owner x to assetsPPU grid on enable", 1f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps owner y to assetsPPU grid on enable", -2.0625f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves owner z unchanged when snapping on enable", 10f, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera still applies orthographic size when snapping on enable", 5.625f, camera.orthographicSize);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped owner on enable", owner.transform.position, AssetsPpu);
        }

        private static void PixelSnappingSurvivesParentTransform()
        {
            GameObject parent = new GameObject("PixelPerfectParent");
            parent.transform.position = new Vector3(10f, -4f, 2f);
            parent.transform.localScale = new Vector3(2f, 3f, 4f);

            GameObject owner = new GameObject("PixelPerfectSnapParented");
            owner.transform.SetParent(parent.transform, false);
            owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = AssetsPpu;
            owner.transform.localPosition = new Vector3(1.03f, -2.07f, 10f);

            Check.That("PixelPerfectCamera parented owner keeps its parent", owner.transform.parent == parent.transform);

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera snaps parented owner world x to the assetsPPU grid", 12.0625f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps parented owner world y to the assetsPPU grid", -10.1875f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves parented owner world z unchanged", 42f, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera derives parented owner local x from the snapped world x", 1.03125f, owner.transform.localPosition.x);
            Check.Equal("PixelPerfectCamera derives parented owner local y from the snapped world y", -2.0625f, owner.transform.localPosition.y);
            Check.Equal("PixelPerfectCamera leaves parented owner local z unchanged", 10f, owner.transform.localPosition.z);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped parented owner", owner.transform.position, AssetsPpu);
        }

        private static void PixelSnappingOffLeavesOwnerPositionUnchanged()
        {
            GameObject owner = new GameObject("PixelPerfectSnapOff");
            Camera camera = owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = AssetsPpu;
            pixelPerfect.pixelSnapping = false;
            pixelPerfect.referenceResolution = new Vector2(320f, 180f);
            owner.transform.position = new Vector3(1.03f, -2.07f, 10f);

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera leaves owner x unsnapped when pixelSnapping is false", 1.03f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera leaves owner y unsnapped when pixelSnapping is false", -2.07f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves owner z unchanged when pixelSnapping is false", 10f, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera leaves owner local x unsnapped when pixelSnapping is false", 1.03f, owner.transform.localPosition.x);
            Check.Equal("PixelPerfectCamera leaves owner local y unsnapped when pixelSnapping is false", -2.07f, owner.transform.localPosition.y);
            Check.Equal("PixelPerfectCamera still applies orthographic size when pixelSnapping is false", 5.625f, camera.orthographicSize);
        }

        private static void PixelSnappingOffLeavesParentedOwnerPositionUnchanged()
        {
            GameObject parent = new GameObject("PixelPerfectSnapOffParent");
            parent.transform.position = new Vector3(10.3f, -4.2f, 0f);
            parent.transform.localEulerAngles = new Vector3(0f, 0f, 30f);

            GameObject owner = new GameObject("PixelPerfectSnapOffParented");
            owner.transform.SetParent(parent.transform, false);
            owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = AssetsPpu;
            pixelPerfect.pixelSnapping = false;
            owner.transform.localPosition = new Vector3(1.03f, -2.07f, 10f);

            Check.That("PixelPerfectCamera parented owner keeps its parent when snapping is off", owner.transform.parent == parent.transform);

            Vector3 worldBefore = owner.transform.position;
            Vector3 localBefore = owner.transform.localPosition;

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera leaves parented owner world x unsnapped when pixelSnapping is false", worldBefore.x, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera leaves parented owner world y unsnapped when pixelSnapping is false", worldBefore.y, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves parented owner world z unchanged when pixelSnapping is false", worldBefore.z, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera leaves parented owner local x unsnapped when pixelSnapping is false", localBefore.x, owner.transform.localPosition.x);
            Check.Equal("PixelPerfectCamera leaves parented owner local y unsnapped when pixelSnapping is false", localBefore.y, owner.transform.localPosition.y);
            Check.Equal("PixelPerfectCamera leaves parented owner local z unchanged when pixelSnapping is false", localBefore.z, owner.transform.localPosition.z);
        }

        private static void PixelSnappingSnapsNegativeWorldPositionToAssetsPpuGrid()
        {
            GameObject owner = new GameObject("PixelPerfectSnapNegative");
            Camera camera = owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = AssetsPpu;
            pixelPerfect.pixelSnapping = true;
            pixelPerfect.referenceResolution = new Vector2(320f, 180f);
            owner.transform.position = new Vector3(-1.03f, -2.07f, 10f);

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera snaps negative owner x to assetsPPU grid", -1f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps negative owner y to assetsPPU grid", -2.0625f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves negative owner z unchanged when snapping", 10f, owner.transform.position.z);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped negative owner", owner.transform.position, AssetsPpu);

            owner.transform.position = new Vector3(-1.03f, -2.07f, 10f);

            pixelPerfect.OnEnable();

            Check.Equal("PixelPerfectCamera snaps negative owner x to assetsPPU grid on enable", -1f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps negative owner y to assetsPPU grid on enable", -2.0625f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves negative owner z unchanged when snapping on enable", 10f, owner.transform.position.z);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped negative owner on enable", owner.transform.position, AssetsPpu);
        }

        private static void PixelSnappingSnapsWorldPositionUnderTranslatedParent()
        {
            GameObject parent = new GameObject("PixelPerfectTranslatedParent");
            parent.transform.position = new Vector3(10.3f, -4.2f, 0f);

            GameObject owner = new GameObject("PixelPerfectSnapTranslated");
            owner.transform.SetParent(parent.transform, false);
            owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = AssetsPpu;
            owner.transform.localPosition = new Vector3(1.03f, -2.07f, 10f);

            Check.That("PixelPerfectCamera translated parent keeps its parent", owner.transform.parent == parent.transform);

            Vector3 worldBefore = owner.transform.position;

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera snaps world x under a translated parent", 11.3125f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps world y under a translated parent", -6.25f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves world z under a translated parent unchanged", 10f, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera derives local x under a translated parent from the snapped world x", 1.0125f, owner.transform.localPosition.x);
            Check.Equal("PixelPerfectCamera derives local y under a translated parent from the snapped world y", -2.05f, owner.transform.localPosition.y);
            Check.Equal("PixelPerfectCamera leaves local z under a translated parent unchanged", 10f, owner.transform.localPosition.z);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped owner under a translated parent", owner.transform.position, AssetsPpu);

            owner.transform.position = worldBefore;

            pixelPerfect.OnEnable();

            Check.Equal("PixelPerfectCamera snaps world x under a translated parent on enable", 11.3125f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps world y under a translated parent on enable", -6.25f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves world z under a translated parent unchanged on enable", 10f, owner.transform.position.z);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped owner under a translated parent on enable", owner.transform.position, AssetsPpu);
        }

        private static void PixelSnappingSnapsWorldPositionUnderRotatedParent()
        {
            GameObject parent = new GameObject("PixelPerfectRotatedParent");
            parent.transform.position = new Vector3(2f, 1f, 0f);
            parent.transform.localEulerAngles = new Vector3(0f, 0f, 30f);

            GameObject owner = new GameObject("PixelPerfectSnapRotated");
            owner.transform.SetParent(parent.transform, false);
            owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = AssetsPpu;
            owner.transform.localPosition = new Vector3(1.03f, -2.07f, 10f);

            Check.That("PixelPerfectCamera rotated parent keeps its parent", owner.transform.parent == parent.transform);

            Vector3 worldBefore = owner.transform.position;

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera snaps world x under a rotated parent", 3.9375f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps world y under a rotated parent", -0.25f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves world z under a rotated parent unchanged", worldBefore.z, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera snaps world x under a rotated parent to the nearest grid point", Mathf.Round(worldBefore.x * AssetsPpu) / AssetsPpu, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps world y under a rotated parent to the nearest grid point", Mathf.Round(worldBefore.y * AssetsPpu) / AssetsPpu, owner.transform.position.y);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped owner under a rotated parent", owner.transform.position, AssetsPpu);

            owner.transform.position = worldBefore;

            pixelPerfect.OnEnable();

            Check.Equal("PixelPerfectCamera snaps world x under a rotated parent on enable", 3.9375f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps world y under a rotated parent on enable", -0.25f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves world z under a rotated parent unchanged on enable", worldBefore.z, owner.transform.position.z);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped owner under a rotated parent on enable", owner.transform.position, AssetsPpu);
        }

        private static void PixelSnappingSnapsWorldPositionUnderScaledParent()
        {
            GameObject parent = new GameObject("PixelPerfectScaledParent");
            parent.transform.position = new Vector3(0.03f, -0.07f, 0f);
            parent.transform.localScale = new Vector3(2f, 3f, 1f);

            GameObject owner = new GameObject("PixelPerfectSnapScaled");
            owner.transform.SetParent(parent.transform, false);
            owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = AssetsPpu;
            owner.transform.localPosition = new Vector3(1.03f, -2.07f, 5f);

            Check.That("PixelPerfectCamera scaled parent keeps its parent", owner.transform.parent == parent.transform);

            Vector3 worldBefore = owner.transform.position;

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera snaps world x under a scaled parent", 2.0625f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps world y under a scaled parent", -6.25f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves world z under a scaled parent unchanged", 5f, owner.transform.position.z);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped owner under a scaled parent", owner.transform.position, AssetsPpu);

            owner.transform.position = worldBefore;

            pixelPerfect.OnEnable();

            Check.Equal("PixelPerfectCamera snaps world x under a scaled parent on enable", 2.0625f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps world y under a scaled parent on enable", -6.25f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves world z under a scaled parent unchanged on enable", 5f, owner.transform.position.z);
            CheckOnAssetsPpuGrid("PixelPerfectCamera snapped owner under a scaled parent on enable", owner.transform.position, AssetsPpu);
        }

        private static void CheckOnAssetsPpuGrid(string label, Vector3 world, int ppu)
        {
            float ppuF = ppu;
            Check.That(label + " x sits on the assetsPPU grid", Mathf.Abs(world.x - Mathf.Round(world.x * ppuF) / ppuF) < 0.001f);
            Check.That(label + " y sits on the assetsPPU grid", Mathf.Abs(world.y - Mathf.Round(world.y * ppuF) / ppuF) < 0.001f);
        }
    }
}
