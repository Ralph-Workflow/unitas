using System.Collections.Generic;
using System.Globalization;
using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// Runs the waves: it reads the wave content, it spawns the enemies of
    /// every wave and it reports the wave that ended.
    /// </summary>
    /// <remarks>
    /// A wave starts with a broadcast on the arena root, so every spawner in
    /// the arena hears which wave began. A wave ends when every enemy it
    /// spawned is dead.
    /// </remarks>
    public class WaveDirector : MonoBehaviour
    {
        /// <summary>The folder the wave definitions live in.</summary>
        public string assetDirectory = "Assets/Data";

        /// <summary>The number of waves a run plays.</summary>
        public int runWaveCount = 3;

        /// <summary>The wave the storm, the peak of the run, holds.</summary>
        public const int StormWave = 10;

        /// <summary>The number of enemies the storm holds.</summary>
        public const int StormEnemyCount = 300;

        /// <summary>The seconds the arena waits before the first wave.</summary>
        public float firstWaveDelay = 3f;

        /// <summary>The seconds the arena waits between two waves.</summary>
        public float waveBreakSeconds = 0f;

        private readonly List<WaveDefinition> _waves = new List<WaveDefinition>();
        private readonly List<PendingSpawn> _pending = new List<PendingSpawn>();
        private readonly List<EnemyHealth> _spawned = new List<EnemyHealth>();
        private ScoreState? _score;
        private PoolManager? _pools;
        private ArenaGenerator? _arena;
        private UpgradeCards? _cards;
        private int _currentWave;
        private int _spawnedCount;
        private float _timer;

        /// <summary>The wave the run plays.</summary>
        public int CurrentWave
        {
            get { return _currentWave; }
        }

        /// <summary>True while a wave is running.</summary>
        public bool WaveActive
        {
            get; private set;
        }

        /// <summary>The wave content the director plays.</summary>
        public WaveDefinition[] Waves
        {
            get { return _waves.ToArray(); }
        }

        /// <summary>The number of waves a run plays.</summary>
        public int RunWaveCount
        {
            get { return runWaveCount; }
        }

        private new void Start()
        {
            LoadWaves();
            _timer = firstWaveDelay;
        }

        /// <summary>
        /// Starts a wave on its own, without waiting for the wave before it.
        /// The debug commands use it to enter the peak state.
        /// </summary>
        public void StartWave(int wave)
        {
            LoadWaves();
            _currentWave = wave;
            _pending.Clear();
            ReleaseSpawned();
            BeginWave();
        }

        /// <summary>
        /// Starts the run over: the wave that runs goes back to the first one
        /// and the arena waits its delay again.
        /// </summary>
        public void Restart()
        {
            _currentWave = 0;
            _pending.Clear();
            ReleaseSpawned();
            WaveActive = false;
            _timer = firstWaveDelay;
        }

        /// <summary>
        /// Ends the wave that runs and starts the next one without scoring
        /// the wave that ended.
        /// </summary>
        public void SkipWave()
        {
            if (!WaveActive)
            {
                return;
            }

            _pending.Clear();
            ReleaseSpawned();
            WaveActive = false;
            _timer = waveBreakSeconds;
        }

        private new void Update()
        {
            if (!WaveActive)
            {
                _timer -= Time.deltaTime;
                if (_timer <= 0f)
                {
                    StartNextWave();
                }

                return;
            }

            SpawnPending();
            CheckWaveEnded();
        }

        /// <summary>
        /// Reads the wave content: the assets the project holds, and the
        /// built-in waves when the project holds none.
        /// </summary>
        private void LoadWaves()
        {
            if (_waves.Count > 0)
            {
                return;
            }

            List<WaveDefinition> loaded = PoolManager.AssetContent.LoadAll<WaveDefinition>(assetDirectory, "enemyTypes");
            if (loaded.Count > 0)
            {
                loaded.Sort((left, right) => left.waveIndex.CompareTo(right.waveIndex));
                for (int index = 0; index < loaded.Count; index++)
                {
                    _waves.Add(loaded[index]);
                }

                return;
            }

            _waves.Add(BuildWave(1, "Swarmer", 24));
            _waves.Add(BuildWave(2, "Spitter", 12));
            _waves.Add(BuildWave(3, "Brute", 8));
        }

        /// <summary>Builds one wave of the built-in wave table.</summary>
        private static WaveDefinition BuildWave(int index, string enemyType, int count)
        {
            WaveDefinition wave = ScriptableObject.CreateInstance<WaveDefinition>();
            wave.waveIndex = index;
            wave.displayName = "Wave " + index.ToString(CultureInfo.InvariantCulture);
            wave.startDelay = 0f;
            wave.enemyTypes.Add(enemyType);
            wave.enemyCounts.Add(count);
            wave.enemyDelays.Add(0f);
            return wave;
        }

        /// <summary>Starts the wave that follows the one that ran.</summary>
        private void StartNextWave()
        {
            if (_currentWave >= Mathf.Min(runWaveCount, _waves.Count))
            {
                EndRun();
                return;
            }

            _currentWave++;
            _pending.Clear();
            ReleaseSpawned();
            BeginWave();
        }

        /// <summary>
        /// Announces the wave and schedules the spawn groups it holds.
        /// </summary>
        private void BeginWave()
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_score != null)
            {
                _score.BeginWave(_currentWave);
            }

            _spawnedCount = 0;
            WaveActive = true;

            gameObject.BroadcastMessage("OnWaveStarted", _currentWave, SendMessageOptions.DontRequireReceiver);

            WaveDefinition wave = WaveAt(_currentWave) ?? BuildDefaultWave(_currentWave);
            if (wave == null)
            {
                return;
            }

            for (int group = 0; group < wave.GroupCount; group++)
            {
                _pending.Add(new PendingSpawn(group, wave.DelayAt(group)));
            }
        }

        /// <summary>The wave content of a wave number.</summary>
        private WaveDefinition? WaveAt(int wave)
        {
            for (int index = 0; index < _waves.Count; index++)
            {
                if (_waves[index].waveIndex == wave)
                {
                    return _waves[index];
                }
            }

            return null;
        }

        /// <summary>
        /// The wave the project holds no content for. The storm, the tenth
        /// wave, holds three hundred enemies.
        /// </summary>
        private WaveDefinition? BuildDefaultWave(int wave)
        {
            if (wave < 1)
            {
                return null;
            }

            int count = wave >= StormWave ? StormEnemyCount : 24;
            return BuildWave(wave, "Swarmer", count);
        }

        /// <summary>Spawns the groups whose delay ran out.</summary>
        private void SpawnPending()
        {
            for (int index = _pending.Count - 1; index >= 0; index--)
            {
                PendingSpawn spawn = _pending[index];
                spawn.Delay -= Time.deltaTime;
                if (spawn.Delay > 0f)
                {
                    _pending[index] = spawn;
                    continue;
                }

                _pending.RemoveAt(index);
                SpawnGroup(spawn.Group);
            }
        }

        /// <summary>Spawns the enemies of one group.</summary>
        private void SpawnGroup(int group)
        {
            WaveDefinition wave = WaveAt(_currentWave);
            if (wave == null)
            {
                return;
            }

            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_pools == null)
            {
                return;
            }

            if (_arena == null)
            {
                _arena = Object.FindObjectOfType<ArenaGenerator>();
            }

            string type = wave.EnemyTypeAt(group);
            int count = wave.CountAt(group);
            Vector3[] spawnPoints = _arena != null ? _arena.SpawnPoints : new Vector3[0];

            for (int index = 0; index < count; index++)
            {
                EnemyHealth? enemy = _pools.AcquireEnemy(type);
                if (enemy == null)
                {
                    return;
                }

                int point = Mathf.Abs((_currentWave * 31 + group * 17 + _spawnedCount * 7)) % Mathf.Max(1, spawnPoints.Length);
                Vector3 position = spawnPoints.Length > 0 ? spawnPoints[point] : Vector3.zero;
                position.y = 1f;
                enemy.transform.position = position;
                _spawned.Add(enemy);
                _spawnedCount++;
            }
        }

        /// <summary>
        /// Ends the wave when every enemy it spawned is dead, and reports the
        /// wave that ended.
        /// </summary>
        private void CheckWaveEnded()
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_score == null || _pending.Count > 0)
            {
                return;
            }

            if (_score.WaveKills < _spawnedCount)
            {
                return;
            }

            WaveActive = false;
            Debug.Log($"Wave {_currentWave} cleared: {_score.WaveKills} kills, score {_score.WaveScore}");

            if (_currentWave % 2 == 0)
            {
                OpenUpgradeScreen();
            }

            _timer = waveBreakSeconds;
        }

        /// <summary>
        /// Opens the upgrade screen with the cards the seed offers for the
        /// wave that follows.
        /// </summary>
        private void OpenUpgradeScreen()
        {
            if (_cards == null)
            {
                _cards = Object.FindObjectOfType<UpgradeCards>();
            }

            if (_cards == null)
            {
                return;
            }

            _cards.Open(_currentWave);
        }

        /// <summary>Ends the run and reports it.</summary>
        private void EndRun()
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_score == null)
            {
                return;
            }

            _score.ReportSummary();
        }

        /// <summary>Returns the enemies of the wave that ran to their pool.</summary>
        private void ReleaseSpawned()
        {
            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_pools == null)
            {
                return;
            }

            for (int index = _spawned.Count - 1; index >= 0; index--)
            {
                EnemyHealth enemy = _spawned[index];
                if (enemy != null && enemy.gameObject != null && enemy.gameObject.activeInHierarchy)
                {
                    _pools.ReleaseEnemy(enemy);
                }
            }

            _spawned.Clear();
        }

        /// <summary>One spawn group that waits for its delay.</summary>
        private struct PendingSpawn
        {
            public PendingSpawn(int group, float delay)
            {
                Group = group;
                Delay = delay;
            }

            /// <summary>The group of the wave.</summary>
            public int Group;

            /// <summary>The seconds the group still waits.</summary>
            public float Delay;
        }
    }
}
