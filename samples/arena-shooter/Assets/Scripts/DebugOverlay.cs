using System.Globalization;
using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The immediate-mode debug overlay: it shows the state of the run and it
    /// carries the debug controls. Every pointer event inside the window
    /// belongs to the overlay, so a click the overlay uses never fires the
    /// weapon.
    /// </summary>
    public class DebugOverlay : MonoBehaviour
    {
        /// <summary>The window number the overlay draws.</summary>
        public const int WindowId = 0x4152;

        /// <summary>The left edge of the window.</summary>
        public float windowX = 16f;

        /// <summary>The top edge of the window.</summary>
        public float windowY = 16f;

        /// <summary>The width of the window.</summary>
        public float windowWidth = 320f;

        /// <summary>The height of the window.</summary>
        public float windowHeight = 260f;

        /// <summary>The smallest time scale the slider reaches.</summary>
        public float minTimeScale = 0.1f;

        /// <summary>The largest time scale the slider reaches.</summary>
        public float maxTimeScale = 2f;

        /// <summary>True while the overlay draws the hitboxes.</summary>
        public bool showHitboxes;

        private bool _open;
        private Rect _windowRect = new Rect(16f, 16f, 320f, 260f);
        private float _reportedX = 16f;
        private float _reportedY = 16f;
        private float _reportedTimeScale = 1f;
        private ScoreState? _score;
        private PoolManager? _pools;
        private ArenaGenerator? _arena;
        private WaveDirector? _waves;
        private DebugCommands? _commands;

        /// <summary>True while the overlay is open.</summary>
        public bool IsOpen
        {
            get { return _open; }
        }

        /// <summary>
        /// Opens or closes the overlay.
        /// </summary>
        public void Toggle()
        {
            _open = !_open;
            if (!_open)
            {
                return;
            }

            _windowRect = new Rect(windowX, windowY, windowWidth, windowHeight);
            _reportedX = windowX;
            _reportedY = windowY;
            Debug.Log($"Debug overlay open at {Format(windowX)}, {Format(windowY)}");
        }

        /// <summary>
        /// True while the overlay holds the pointer, so the weapon never fires
        /// at a click the overlay used.
        /// </summary>
        public bool HoldsPointer(Vector3 screenPoint)
        {
            if (!_open)
            {
                return false;
            }

            return _windowRect.Contains(new Vector2(screenPoint.x, screenPoint.y));
        }

        private new void Update()
        {
            Resolve();

            float scale = Time.timeScale;
            if (Mathf.Abs(scale - _reportedTimeScale) < 0.0001f)
            {
                return;
            }

            _reportedTimeScale = scale;
            Debug.Log($"Time scale {Format(scale)}");
        }

        private void OnGUI()
        {
            if (!_open)
            {
                return;
            }

            Resolve();

            Rect rect = GUI.Window(
                WindowId,
                new Rect(windowX, windowY, windowWidth, windowHeight),
                DrawWindow,
                "Debug");

            _windowRect = rect;
            if (Mathf.Abs(rect.x - _reportedX) > 0.01f || Mathf.Abs(rect.y - _reportedY) > 0.01f)
            {
                _reportedX = rect.x;
                _reportedY = rect.y;
                Debug.Log($"Debug overlay moved to {Format(rect.x)}, {Format(rect.y)}");
            }
        }

        /// <summary>
        /// Draws the window: the state of the run and the debug controls.
        /// </summary>
        private void DrawWindow(int id)
        {
            GUI.DragWindow();

            Event? current = Event.current;
            if (current != null && current.type == EventType.MouseDown && !current.used)
            {
                current.Use();
                Debug.Log("Debug overlay click consumed: weapon did not fire");
            }

            GUI.BeginGroup(new Rect(8f, 22f, windowWidth - 16f, windowHeight - 30f));

            int liveProjectiles = _pools != null ? _pools.LiveProjectileCount : 0;
            int pooledProjectiles = _pools != null ? _pools.PooledProjectileCount : 0;
            int liveEnemies = _pools != null ? _pools.LiveEnemyCount : 0;
            int pooledEnemies = _pools != null ? _pools.PooledEnemyCount : 0;
            int dropped = _pools != null ? _pools.DroppedFireRequests : 0;
            int seed = _arena != null ? _arena.Seed : 0;
            string layout = _arena != null ? _arena.LayoutHash : string.Empty;
            int wave = _waves != null ? _waves.CurrentWave : 0;
            int multiplier = _score != null ? _score.Multiplier : 1;
            bool godMode = _score != null && _score.GodMode;

            GUILayout.Label($"Frame {Time.deltaTime * 1000f:F1} ms");
            GUILayout.Label($"Projectiles {liveProjectiles} live, {pooledProjectiles} pooled");
            GUILayout.Label($"Enemies {liveEnemies} live, {pooledEnemies} pooled");
            GUILayout.Label($"Dropped fire requests {dropped}");
            GUILayout.Label($"Seed {seed}, layout {layout}");
            GUILayout.Label($"Wave {wave}, multiplier x{multiplier}");

            bool godModeToggle = GUILayout.Toggle("God Mode", godMode);
            if (godModeToggle != godMode && _score != null)
            {
                _score.SetGodMode(godModeToggle);
            }

            showHitboxes = GUILayout.Toggle("Show Hitboxes", showHitboxes);

            float scale = GUILayout.HorizontalSlider(Time.timeScale, minTimeScale, maxTimeScale);
            if (Mathf.Abs(scale - Time.timeScale) > 0.0001f)
            {
                Time.timeScale = scale;
            }

            if (GUILayout.Button("Skip Wave"))
            {
                if (_commands == null)
                {
                    _commands = Object.FindObjectOfType<DebugCommands>();
                }

                if (_commands != null)
                {
                    _commands.SkipWave();
                }
            }

            if (GUILayout.Button("Spawn 50 Swarmers"))
            {
                if (_commands == null)
                {
                    _commands = Object.FindObjectOfType<DebugCommands>();
                }

                if (_commands != null)
                {
                    _commands.SpawnDebugEnemies();
                }
            }

            if (GUILayout.Button("Fill Overdrive"))
            {
                if (_commands == null)
                {
                    _commands = Object.FindObjectOfType<DebugCommands>();
                }

                if (_commands != null)
                {
                    _commands.FillOverdrive();
                }
            }

            GUI.EndGroup();
        }

        /// <summary>
        /// Reads the state the overlay shows. The lookups happen once, so the
        /// overlay does not search the scene every frame.
        /// </summary>
        private void Resolve()
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_arena == null)
            {
                _arena = Object.FindObjectOfType<ArenaGenerator>();
            }

            if (_waves == null)
            {
                _waves = Object.FindObjectOfType<WaveDirector>();
            }
        }

        /// <summary>Formats a number the way the log lines carry it.</summary>
        private string Format(float value)
        {
            return value.ToString("0.##", CultureInfo.InvariantCulture);
        }
    }
}
