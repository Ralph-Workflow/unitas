using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The debug commands of the game. Every command is bound to a key the
    /// scenario runner can press, and every command reports what it did.
    /// </summary>
    public class DebugCommands : MonoBehaviour
    {
        /// <summary>The number of enemies the spawn command spawns.</summary>
        public int debugSpawnCount = 50;

        /// <summary>The seed the second arena command builds.</summary>
        public int alternateSeed = 1235;

        private ScoreState? _score;
        private PoolManager? _pools;
        private ArenaGenerator? _arena;
        private WaveDirector? _waves;
        private DebugOverlay? _overlay;

        private new void Update()
        {
            if (Input.GetKeyDown(KeyCode.B))
            {
                ToggleOverlay();
            }

            if (Input.GetKeyDown(KeyCode.G))
            {
                ToggleGodMode();
            }

            if (Input.GetKeyDown(KeyCode.K))
            {
                SkipWave();
            }

            if (Input.GetKeyDown(KeyCode.N))
            {
                SpawnDebugEnemies();
            }

            if (Input.GetKeyDown(KeyCode.O))
            {
                FillOverdrive();
            }

            if (Input.GetKeyDown(KeyCode.R))
            {
                RegenerateArena();
            }

            if (Input.GetKeyDown(KeyCode.Y))
            {
                RegenerateAlternateArena();
            }

            if (Input.GetKeyDown(KeyCode.X))
            {
                DestroyDrone();
            }

            if (Input.GetKeyDown(KeyCode.Z))
            {
                EnterPeakState();
            }

            if (Input.GetKeyDown(KeyCode.Return))
            {
                RetrySameSeed();
            }
        }

        /// <summary>Opens or closes the debug overlay.</summary>
        public void ToggleOverlay()
        {
            if (_overlay == null)
            {
                _overlay = Object.FindObjectOfType<DebugOverlay>();
            }

            if (_overlay == null)
            {
                return;
            }

            _overlay.Toggle();
        }

        /// <summary>Turns god mode on or off.</summary>
        public void ToggleGodMode()
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_score == null)
            {
                return;
            }

            _score.SetGodMode(!_score.GodMode);
        }

        /// <summary>Ends the wave that runs and starts the next one.</summary>
        public void SkipWave()
        {
            if (_waves == null)
            {
                _waves = Object.FindObjectOfType<WaveDirector>();
            }

            if (_waves == null)
            {
                return;
            }

            _waves.SkipWave();
        }

        /// <summary>Spawns the enemies the debug command spawns.</summary>
        public void SpawnDebugEnemies()
        {
            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_pools == null)
            {
                return;
            }

            string type = _pools.EnemyTypes.Length > 0 ? _pools.EnemyTypes[0] : "Swarmer";
            int spawned = _pools.SpawnEnemies(type, debugSpawnCount);
            Debug.Log($"Debug spawn {debugSpawnCount}: enemies spawned {spawned}");
        }

        /// <summary>Fills the overdrive meter of the run.</summary>
        public void FillOverdrive()
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_score == null)
            {
                return;
            }

            _score.FillOverdrive();
        }

        /// <summary>Builds the arena again from the seed it was built from.</summary>
        public void RegenerateArena()
        {
            if (_arena == null)
            {
                _arena = Object.FindObjectOfType<ArenaGenerator>();
            }

            if (_arena == null)
            {
                return;
            }

            _arena.Regenerate(_arena.Seed);
        }

        /// <summary>Builds the arena again from the second seed.</summary>
        public void RegenerateAlternateArena()
        {
            if (_arena == null)
            {
                _arena = Object.FindObjectOfType<ArenaGenerator>();
            }

            if (_arena == null)
            {
                return;
            }

            _arena.Regenerate(alternateSeed);
        }

        /// <summary>Destroys the drone and ends the run.</summary>
        public void DestroyDrone()
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_score == null)
            {
                return;
            }

            _score.DestroyDrone();
        }

        /// <summary>
        /// Brings the run into the peak state: the storm, the pools at their
        /// caps and god mode on.
        /// </summary>
        public void EnterPeakState()
        {
            if (_arena == null)
            {
                _arena = Object.FindObjectOfType<ArenaGenerator>();
            }

            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_waves == null)
            {
                _waves = Object.FindObjectOfType<WaveDirector>();
            }

            int seed = _arena != null ? _arena.Seed : 1234;
            Debug.Log($"Debug command peak_load: seed {seed} wave {WaveDirector.StormWave} peak state ready, god mode on");

            if (_score != null)
            {
                _score.SetGodMode(true);
            }

            if (_waves != null)
            {
                _waves.StartWave(WaveDirector.StormWave);
            }

            if (_pools == null)
            {
                return;
            }

            _pools.FillToCaps();
            _pools.ReportPeak();

            Projectile? projectile = _pools.AcquireProjectile();
            if (projectile != null)
            {
                _pools.ReleaseProjectile(projectile);
            }
        }

        /// <summary>
        /// Starts the run over with the seed it ran with: the arena is built
        /// again and every pooled object goes back to its pool.
        /// </summary>
        public void RetrySameSeed()
        {
            if (_arena == null)
            {
                _arena = Object.FindObjectOfType<ArenaGenerator>();
            }

            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_waves == null)
            {
                _waves = Object.FindObjectOfType<WaveDirector>();
            }

            int seed = _arena != null ? _arena.Seed : 1234;
            Debug.Log($"Retry same seed: seed {seed}");

            if (_score != null)
            {
                _score.ResetRun();
            }

            if (_pools != null)
            {
                _pools.ResetPools();
            }

            if (_arena != null)
            {
                _arena.Regenerate(seed);
            }

            if (_waves != null)
            {
                _waves.Restart();
            }
        }
    }
}
