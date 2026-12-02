using System.Globalization;
using System.IO;
using UnityEngine;
using UnityEngine.Video;
namespace Unitas.Samples.PresentationProbe
{
    public class ProbeVideo : MonoBehaviour
    {
        private const string ClipFile = "probe-clip.mp4";
        private const string CorruptClipFile = "probe-corrupt.mp4";
        private VideoPlayer? _player;
        private long _lastFrame = -1;
        private new void Start()
        {
            string clipPath = Path.Combine(Application.streamingAssetsPath, ClipFile);
            _player = CreatePlayer(clipPath);
            CreatePlayer(Path.Combine(Application.streamingAssetsPath, CorruptClipFile));
            Debug.Log("[probe] video clip " + Path.GetFileName(clipPath));
        }
        private VideoPlayer CreatePlayer(string path)
        {
            VideoPlayer player = gameObject.AddComponent<VideoPlayer>();
            player.playOnAwake = true;
            player.isLooping = true;
            player.renderMode = VideoRenderMode.CameraFarPlane;
            player.targetCamera = Camera.main;
            player.prepareCompleted += source => Debug.Log("[probe] video prepared " + Path.GetFileName(path));
            player.loopPointReached += source => Debug.Log("[probe] video loop point reached " + Path.GetFileName(path));
            player.errorReceived += (source, message) => Debug.Log("[probe] video error received " + Container(path) + " container " + Path.GetFileName(path) + ": " + message);
            player.clip = new VideoClip(path, 0, 0, 0, 0, 0);
            player.Prepare();
            player.Play();
            return player;
        }
        private static string Container(string path)
        {
            return Path.GetExtension(path).TrimStart('.').ToLowerInvariant();
        }
        private new void Update()
        {
            if (_player == null)
            {
                return;
            }
            long frame = _player.frame;
            if (frame == _lastFrame)
            {
                return;
            }
            _lastFrame = frame;
            Debug.Log("[probe] video frame advanced to " + frame.ToString(CultureInfo.InvariantCulture) + " time " + _player.time.ToString("F3", CultureInfo.InvariantCulture));
        }
    }
}
