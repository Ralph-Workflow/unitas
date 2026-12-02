using System.Collections.Generic;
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
        private readonly List<VideoPlayer> _players = new List<VideoPlayer>();
        private VideoPlayer? _player;
        private VideoPlayer? _corrupt;
        private long _lastFrame = -1;
        private bool _frameBaseline;
        private int _advances;
        private new void Start()
        {
            string clipPath = Path.Combine(Application.streamingAssetsPath, ClipFile);
            // The good clip is played by playOnAwake: the probe never calls
            // Prepare()/Play() for it.
            VideoPlayer good = CreatePlayer(clipPath, true);
            _player = good;
            // The corrupt fixture is loaded so the runtime reports its error.
            VideoPlayer corrupt = CreatePlayer(Path.Combine(Application.streamingAssetsPath, CorruptClipFile), false);
            _corrupt = corrupt;
            corrupt.Prepare();
            Debug.Log("[probe] video clip " + Path.GetFileName(clipPath));
        }
        private VideoPlayer CreatePlayer(string path, bool playOnAwake)
        {
            VideoPlayer player = gameObject.AddComponent<VideoPlayer>();
            player.playOnAwake = playOnAwake;
            player.isLooping = true;
            player.renderMode = VideoRenderMode.CameraFarPlane;
            player.targetCamera = Camera.main;
            player.prepareCompleted += source => Debug.Log("[probe] video prepared " + Path.GetFileName(path));
            player.loopPointReached += source => Debug.Log("[probe] video loop point reached " + Path.GetFileName(path));
            // The runtime's own error message, verbatim: the probe names no
            // container the runtime did not name.
            player.errorReceived += (source, message) => Debug.Log("[probe] video error received " + message);
            player.clip = new VideoClip(path, 0, 0, 0, 0, 0);
            _players.Add(player);
            return player;
        }
        private new void Update()
        {
            for (int index = 0; index < _players.Count; index++)
            {
                VideoPlayer player = _players[index];
                // Reading the state polls the player, so its events fire.
                long frame = player.frame;
                if (!ReferenceEquals(player, _player))
                {
                    continue;
                }
                if (!_frameBaseline)
                {
                    _frameBaseline = true;
                    _lastFrame = frame;
                    continue;
                }
                if (frame <= _lastFrame)
                {
                    continue;
                }
                if (_lastFrame < 0)
                {
                    // The player only started: no advancement is claimed yet.
                    _lastFrame = frame;
                    continue;
                }
                _lastFrame = frame;
                _advances++;
                Debug.Log("[probe] video frame advanced to " + frame.ToString(CultureInfo.InvariantCulture) + " time " + player.time.ToString("F3", CultureInfo.InvariantCulture));
                if (_advances == 2)
                {
                    Debug.Log("[probe] video frame advanced twice");
                }
            }
        }
    }
}
