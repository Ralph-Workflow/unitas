using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class PixelPerfectCameraTests
    {
        public static void Run()
        {
            PixelSnappingRoundsOwnerPositionToAssetsPpuGrid();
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
