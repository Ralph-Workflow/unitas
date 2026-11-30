using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class PixelPerfectCameraTests
    {
        public static void Run()
        {
            PixelSnappingRoundsOwnerPositionToAssetsPpuGrid();
            PixelSnappingSurvivesParentTransform();
            PixelSnappingOffLeavesOwnerPositionUnchanged();
        }

        private static void PixelSnappingRoundsOwnerPositionToAssetsPpuGrid()
        {
            GameObject owner = new GameObject("PixelPerfectSnapOn");
            Camera camera = owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = 16;
            pixelPerfect.pixelSnapping = true;
            pixelPerfect.referenceResolution = new Vector2(320f, 180f);
            owner.transform.position = new Vector3(1.03f, -2.07f, 10f);

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera snaps owner x to assetsPPU grid", 1f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera snaps owner y to assetsPPU grid", -2.0625f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves owner z unchanged when snapping", 10f, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera still applies orthographic size when snapping", 5.625f, camera.orthographicSize);
            Check.Equal("PixelPerfectCamera forces orthographic when snapping", true, camera.orthographic);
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
            pixelPerfect.assetsPPU = 16;
            owner.transform.localPosition = new Vector3(1.03f, -2.07f, 10f);

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera keeps parented owner x on its local assetsPPU grid", 1f, owner.transform.localPosition.x);
            Check.Equal("PixelPerfectCamera keeps parented owner y on its local assetsPPU grid", -2.0625f, owner.transform.localPosition.y);
            Check.Equal("PixelPerfectCamera leaves parented owner local z unchanged", 10f, owner.transform.localPosition.z);
        }

        private static void PixelSnappingOffLeavesOwnerPositionUnchanged()
        {
            GameObject owner = new GameObject("PixelPerfectSnapOff");
            Camera camera = owner.AddComponent<Camera>();
            PixelPerfectCamera pixelPerfect = owner.AddComponent<PixelPerfectCamera>();
            pixelPerfect.assetsPPU = 16;
            pixelPerfect.pixelSnapping = false;
            pixelPerfect.referenceResolution = new Vector2(320f, 180f);
            owner.transform.position = new Vector3(1.03f, -2.07f, 10f);

            pixelPerfect.LateUpdate();

            Check.Equal("PixelPerfectCamera leaves owner x unsnapped when pixelSnapping is false", 1.03f, owner.transform.position.x);
            Check.Equal("PixelPerfectCamera leaves owner y unsnapped when pixelSnapping is false", -2.07f, owner.transform.position.y);
            Check.Equal("PixelPerfectCamera leaves owner z unchanged when pixelSnapping is false", 10f, owner.transform.position.z);
            Check.Equal("PixelPerfectCamera still applies orthographic size when pixelSnapping is false", 5.625f, camera.orthographicSize);
        }
    }
}
