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
        private const string QuadName = "VideoQuad";
        private const long MaterialFrame = 12;
        private readonly List<VideoPlayer> _players = new List<VideoPlayer>();
        private VideoPlayer? _player;
        private VideoPlayer? _corrupt;
        private VideoPlayer? _materialPlayer;
        private long _lastFrame = -1;
        private long _materialLastFrame = -1;
        private bool _frameBaseline;
        private bool _materialBaseline;
        private int _advances;
        private int _materialAdvances;
        private new void Start()
        {
            string clipPath = Path.Combine(Application.streamingAssetsPath, ClipFile);
            // The good clip is played by playOnAwake: the probe never calls
            // Prepare()/Play() for it.
            VideoPlayer good = CreatePlayer(clipPath, true, VideoRenderMode.CameraFarPlane);
            _player = good;
            // The corrupt fixture is loaded so the runtime reports its error.
            VideoPlayer corrupt = CreatePlayer(Path.Combine(Application.streamingAssetsPath, CorruptClipFile), false, VideoRenderMode.CameraFarPlane);
            _corrupt = corrupt;
            corrupt.Prepare();
            // The material override player writes the decoded frame into the
            // quad's material instead of drawing a sprite of its own.
            VideoPlayer material = CreatePlayer(clipPath, true, VideoRenderMode.MaterialOverride);
            GameObject? quad = GameObject.Find(QuadName);
            MeshRenderer? renderer = quad != null ? quad.GetComponent<MeshRenderer>() : null;
            if (quad != null && renderer == null)
            {
                renderer = quad.AddComponent<MeshRenderer>();
            }
            material.targetMaterialRenderer = renderer;
            _materialPlayer = material;
            Debug.Log("[probe] video clip " + Path.GetFileName(clipPath));
        }
        private VideoPlayer CreatePlayer(string path, bool playOnAwake, VideoRenderMode mode)
        {
            VideoPlayer player = gameObject.AddComponent<VideoPlayer>();
            player.playOnAwake = playOnAwake;
            player.isLooping = true;
            player.renderMode = mode;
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
                if (ReferenceEquals(player, _materialPlayer))
                {
                    if (!_materialBaseline)
                    {
                        _materialBaseline = true;
                        _materialLastFrame = frame;
                        continue;
                    }
                    if (frame <= _materialLastFrame)
                    {
                        continue;
                    }
                    _materialLastFrame = frame;
                    _materialAdvances++;
                    if (_materialAdvances == 2)
                    {
                        // The frame index is fixed, so the capture shows the
                        // same frame on every run.
                        player.frame = MaterialFrame;
                        player.Pause();
                        Debug.Log("[probe] video material override presented frame " + MaterialFrame.ToString(CultureInfo.InvariantCulture));
                    }
                    continue;
                }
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
