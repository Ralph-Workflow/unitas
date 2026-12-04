using System.Collections.Generic;
using System.Globalization;
using System.IO;
using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The pools the run draws from: one pool of projectiles and one pool of
    /// enemies per type. Both are warmed up while the arena loads, so the
    /// game instantiates nothing after the warm-up.
    /// </summary>
    public class PoolManager : MonoBehaviour
    {
        /// <summary>The number of projectiles the pool holds.</summary>
        public const int DefaultProjectilePoolSize = 2000;

        /// <summary>The number of enemies the pools hold together.</summary>
        public const int DefaultEnemyPoolSize = 300;

        /// <summary>The seconds between two pool reports.</summary>
        private const float ReportInterval = 2f;

        /// <summary>The number of projectiles the pool holds.</summary>
        public int projectilePoolSize = DefaultProjectilePoolSize;

        /// <summary>The number of enemies the pools hold together.</summary>
        public int enemyPoolSize = DefaultEnemyPoolSize;

        /// <summary>The name of the projectile object the pool clones.</summary>
        public string projectileTemplateName = "Projectile";

        /// <summary>The name of the enemy object the pool clones when the scene holds none.</summary>
        public string enemyTemplateName = "Swarmer";

        private readonly Stack<Projectile> _projectilePool = new Stack<Projectile>();
        private readonly List<Projectile> _liveProjectiles = new List<Projectile>();
        private readonly Dictionary<string, Stack<EnemyHealth>> _enemyPools = new Dictionary<string, Stack<EnemyHealth>>(System.StringComparer.Ordinal);
        private readonly Dictionary<string, EnemyHealth> _enemyTemplates = new Dictionary<string, EnemyHealth>(System.StringComparer.Ordinal);
        private readonly List<string> _enemyTypes = new List<string>();
        private readonly List<EnemyHealth> _liveEnemies = new List<EnemyHealth>();
        private Projectile? _projectileTemplate;
        private int _droppedFireRequests;
        private int _instantiationsAfterWarmUp;
        private bool _warmedUp;
        private float _nextReport;

        /// <summary>The projectiles that are in flight.</summary>
        public int LiveProjectileCount
        {
            get { return _liveProjectiles.Count; }
        }

        /// <summary>The enemies that are alive.</summary>
        public int LiveEnemyCount
        {
            get { return _liveEnemies.Count; }
        }

        /// <summary>The projectiles the pool holds ready.</summary>
        public int PooledProjectileCount
        {
            get { return _projectilePool.Count; }
        }

        /// <summary>The enemies the pools hold ready.</summary>
        public int PooledEnemyCount
        {
            get
            {
                int total = 0;
                for (int index = 0; index < _enemyTypes.Count; index++)
                {
                    Stack<EnemyHealth>? pool = _enemyPools[_enemyTypes[index]];
                    total += pool.Count;
                }

                return total;
            }
        }

        /// <summary>The fire requests the pool turned away.</summary>
        public int DroppedFireRequests
        {
            get { return _droppedFireRequests; }
        }

        /// <summary>The objects the game instantiated after the warm-up.</summary>
        public int InstantiationsAfterWarmUp
        {
            get { return _instantiationsAfterWarmUp; }
        }

        /// <summary>The enemy types the pools hold.</summary>
        public string[] EnemyTypes
        {
            get { return _enemyTypes.ToArray(); }
        }

        private new void Awake()
        {
            WarmUp();
        }

        /// <summary>
        /// Builds the pools: the projectiles and the enemies the run may need
        /// are cloned once, here, and never again.
        /// </summary>
        public void WarmUp()
        {
            if (_warmedUp)
            {
                return;
            }

            _projectileTemplate = FindProjectileTemplate();

            for (int index = 0; index < projectilePoolSize; index++)
            {
                Projectile projectile = CloneProjectile();
                if (projectile == null)
                {
                    break;
                }

                _projectilePool.Push(projectile);
            }

            CollectEnemyTemplates();
            WarmUpEnemies();

            _warmedUp = true;
            _nextReport = Time.unscaledTime + ReportInterval;
        }

        /// <summary>
        /// Takes a projectile out of the pool. A fire request that finds the
        /// pool empty is dropped and counted.
        /// </summary>
        public Projectile? AcquireProjectile()
        {
            if (_projectilePool.Count == 0)
            {
                _droppedFireRequests++;
                Debug.Log("Fire request dropped: pool empty");
                return null;
            }

            Projectile projectile = _projectilePool.Pop();
            _liveProjectiles.Add(projectile);
            projectile.gameObject.SetActive(true);
            return projectile;
        }

        /// <summary>Puts a projectile back into the pool.</summary>
        public void ReleaseProjectile(global::Unitas.Samples.ArenaShooter.Projectile projectile)
        {
            if (projectile == null)
            {
                return;
            }

            _liveProjectiles.Remove(projectile);
            projectile.ResetForPool();
            projectile.gameObject.SetActive(false);
            _projectilePool.Push(projectile);
        }

        /// <summary>
        /// Takes an enemy of a type out of the pool. A type the pools do not
        /// hold falls back to an enemy of another type, so a wave still runs
        /// when the scene holds fewer prefabs than the content names.
        /// </summary>
        public EnemyHealth? AcquireEnemy(string typeName)
        {
            EnemyHealth? enemy = TakeEnemy(typeName);
            if (enemy == null)
            {
                return null;
            }

            _liveEnemies.Add(enemy);
            enemy.gameObject.SetActive(true);
            return enemy;
        }

        /// <summary>Puts an enemy back into the pool.</summary>
        public void ReleaseEnemy(global::Unitas.Samples.ArenaShooter.EnemyHealth enemy)
        {
            if (enemy == null)
            {
                return;
            }

            _liveEnemies.Remove(enemy);
            enemy.ResetForPool();
            enemy.gameObject.SetActive(false);
            Stack<EnemyHealth> pool = PoolFor(enemy.EnemyType);
            pool.Push(enemy);
        }

        /// <summary>
        /// Spawns a number of enemies of a type and reports how many the pool
        /// could give.
        /// </summary>
        public int SpawnEnemies(string typeName, int count)
        {
            int spawned = 0;
            for (int index = 0; index < count; index++)
            {
                EnemyHealth? enemy = AcquireEnemy(typeName);
                if (enemy == null)
                {
                    break;
                }

                spawned++;
            }

            return spawned;
        }

        /// <summary>
        /// Returns every live object to its pool and reports the pools as they
        /// stand after the reset.
        /// </summary>
        public void ResetPools()
        {
            for (int index = _liveProjectiles.Count - 1; index >= 0; index--)
            {
                ReleaseProjectile(_liveProjectiles[index]);
            }

            for (int index = _liveEnemies.Count - 1; index >= 0; index--)
            {
                ReleaseEnemy(_liveEnemies[index]);
            }

            Debug.Log($"Pool reset: projectiles {_projectilePool.Count}, enemies {PooledEnemyCount}");
            Debug.Log($"Live objects after retry: enemies {_liveEnemies.Count}, projectiles {_liveProjectiles.Count}");
        }

        /// <summary>
        /// Brings every pooled object into the world, so the pools stand at
        /// their caps.
        /// </summary>
        public void FillToCaps()
        {
            while (_projectilePool.Count > 0)
            {
                Projectile projectile = _projectilePool.Pop();
                _liveProjectiles.Add(projectile);
                projectile.gameObject.SetActive(true);
            }

            for (int typeIndex = 0; typeIndex < _enemyTypes.Count; typeIndex++)
            {
                Stack<EnemyHealth> pool = _enemyPools[_enemyTypes[typeIndex]];
                while (pool.Count > 0)
                {
                    EnemyHealth enemy = pool.Pop();
                    _liveEnemies.Add(enemy);
                    enemy.gameObject.SetActive(true);
                }
            }
        }

        /// <summary>Reports the live counts the pools stand at.</summary>
        public void ReportPeak()
        {
            Debug.Log($"Pool peak: projectiles {_liveProjectiles.Count}, enemies {_liveEnemies.Count}");
        }

        private new void Update()
        {
            if (Time.unscaledTime < _nextReport)
            {
                return;
            }

            _nextReport = Time.unscaledTime + ReportInterval;
            ReportContainment();
            Debug.Log($"Instantiations after warm-up {_instantiationsAfterWarmUp}");
        }

        /// <summary>
        /// Reports the projectiles that left the arena. A shot that leaves the
        /// arena is taken out of the world, so the count stays at zero.
        /// </summary>
        private void ReportContainment()
        {
            ArenaGenerator? arena = Object.FindObjectOfType<ArenaGenerator>();
            if (arena == null)
            {
                return;
            }

            int outside = 0;
            for (int index = 0; index < _liveProjectiles.Count; index++)
            {
                Projectile projectile = _liveProjectiles[index];
                if (projectile == null || projectile.gameObject == null)
                {
                    continue;
                }

                if (!arena.Contains(projectile.transform.position))
                {
                    outside++;
                }
            }

            Debug.Log($"Arena containment: {outside} projectiles outside the arena");
        }

        /// <summary>
        /// Finds the projectile object the pool clones. The scene holds it
        /// inactive; without one the pool clones a plain object, so the pool
        /// still reaches its cap.
        /// </summary>
        private Projectile? FindProjectileTemplate()
        {
            Projectile[] found = Object.FindObjectsOfType<Projectile>(true);
            if (found.Length > 0)
            {
                return found[0];
            }

            GameObject created = new GameObject(projectileTemplateName);
            return created.AddComponent<Projectile>();
        }

        /// <summary>
        /// Collects the enemy objects the scene holds, one per enemy type.
        /// </summary>
        private void CollectEnemyTemplates()
        {
            EnemyHealth[] found = Object.FindObjectsOfType<EnemyHealth>(true);
            for (int index = 0; index < found.Length; index++)
            {
                EnemyHealth enemy = found[index];
                if (enemy == null)
                {
                    continue;
                }

                string type = enemy.EnemyType;
                if (string.IsNullOrEmpty(type) || _enemyPools.ContainsKey(type))
                {
                    continue;
                }

                _enemyTypes.Add(type);
                _enemyPools[type] = new Stack<EnemyHealth>();
                _enemyTemplates[type] = enemy;
            }

            if (_enemyTypes.Count == 0)
            {
                GameObject created = new GameObject(enemyTemplateName);
                EnemyHealth enemy = created.AddComponent<EnemyHealth>();
                enemy.EnemyType = enemyTemplateName;
                _enemyTypes.Add(enemyTemplateName);
                _enemyPools[enemyTemplateName] = new Stack<EnemyHealth>();
                _enemyTemplates[enemyTemplateName] = enemy;
            }
        }

        /// <summary>Clones the enemies the pools hold.</summary>
        private void WarmUpEnemies()
        {
            if (_enemyTypes.Count == 0)
            {
                return;
            }

            int perType = enemyPoolSize / _enemyTypes.Count;
            int remainder = enemyPoolSize - perType * _enemyTypes.Count;
            for (int typeIndex = 0; typeIndex < _enemyTypes.Count; typeIndex++)
            {
                string type = _enemyTypes[typeIndex];
                Stack<EnemyHealth> pool = _enemyPools[type];
                int count = perType + (typeIndex < remainder ? 1 : 0);
                for (int index = 0; index < count; index++)
                {
                    EnemyHealth? enemy = CloneEnemy(type);
                    if (enemy == null)
                    {
                        break;
                    }

                    pool.Push(enemy);
                }
            }
        }

        /// <summary>Clones one projectile from the template.</summary>
        private Projectile? CloneProjectile()
        {
            if (_projectileTemplate == null)
            {
                return null;
            }

            GameObject clone = Object.Instantiate(_projectileTemplate.gameObject);
            if (_warmedUp)
            {
                _instantiationsAfterWarmUp++;
            }

            clone.SetActive(false);
            Projectile? projectile = clone.GetComponent<Projectile>();
            if (projectile != null)
            {
                projectile.ResetForPool();
            }

            return projectile;
        }

        /// <summary>Clones one enemy of a type from its template.</summary>
        private EnemyHealth? CloneEnemy(string type)
        {
            EnemyHealth? template = FindEnemyTemplate(type);
            if (template == null)
            {
                return null;
            }

            GameObject clone = Object.Instantiate(template.gameObject);
            if (_warmedUp)
            {
                _instantiationsAfterWarmUp++;
            }

            clone.SetActive(false);
            EnemyHealth? enemy = clone.GetComponent<EnemyHealth>();
            if (enemy != null)
            {
                enemy.EnemyType = type;
                enemy.ResetForPool();
            }

            return enemy;
        }

        /// <summary>Finds the object the enemies of a type are cloned from.</summary>
        private EnemyHealth? FindEnemyTemplate(string type)
        {
            EnemyHealth? template;
            if (_enemyTemplates.TryGetValue(type, out template))
            {
                return template;
            }

            for (int index = 0; index < _enemyTypes.Count; index++)
            {
                EnemyHealth candidate = _enemyTemplates[_enemyTypes[index]];
                if (candidate != null)
                {
                    return candidate;
                }
            }

            return null;
        }

        /// <summary>Takes one enemy out of the pool of its type.</summary>
        private EnemyHealth? TakeEnemy(string typeName)
        {
            Stack<EnemyHealth>? pool;
            if (!string.IsNullOrEmpty(typeName) && _enemyPools.TryGetValue(typeName, out pool) && pool.Count > 0)
            {
                return pool.Pop();
            }

            for (int index = 0; index < _enemyTypes.Count; index++)
            {
                Stack<EnemyHealth> candidate = _enemyPools[_enemyTypes[index]];
                if (candidate.Count > 0)
                {
                    return candidate.Pop();
                }
            }

            return null;
        }

        /// <summary>The pool the enemies of a type belong to.</summary>
        private Stack<EnemyHealth> PoolFor(string typeName)
        {
            Stack<EnemyHealth>? pool;
            if (!string.IsNullOrEmpty(typeName) && _enemyPools.TryGetValue(typeName, out pool))
            {
                return pool;
            }

            if (_enemyTypes.Count > 0)
            {
                return _enemyPools[_enemyTypes[0]];
            }

            Stack<EnemyHealth> created = new Stack<EnemyHealth>();
            _enemyTypes.Add(typeName);
            _enemyPools[typeName] = created;
            return created;
        }

        /// <summary>
        /// Reads the ScriptableObject assets a project folder holds. The
        /// loader only opens the files that carry the field the content type
        /// owns, so a folder that holds other assets costs nothing.
        /// </summary>
        public static class AssetContent
        {
            /// <summary>
            /// Loads every asset of a content type the folder holds.
            /// </summary>
            public static List<T> LoadAll<T>(string directory, string markerField)
                where T : ScriptableObject
            {
                List<T> loaded = new List<T>();
                string folder = ResolveDirectory(directory);
                if (folder.Length == 0 || !Directory.Exists(folder))
                {
                    return loaded;
                }

                string[] files;
                try
                {
                    files = Directory.GetFiles(folder, "*.asset");
                }
                catch (IOException)
                {
                    return loaded;
                }

                System.Array.Sort(files, System.StringComparer.Ordinal);
                for (int index = 0; index < files.Length; index++)
                {
                    if (!CarriesField(files[index], markerField))
                    {
                        continue;
                    }

                    ScriptableObject? asset = ScriptableObject.LoadAsset(files[index]);
                    if (asset is T typed)
                    {
                        loaded.Add(typed);
                    }
                }

                return loaded;
            }

            /// <summary>The folder the content of the project lives in.</summary>
            private static string ResolveDirectory(string directory)
            {
                if (string.IsNullOrEmpty(directory))
                {
                    return string.Empty;
                }

                if (Path.IsPathRooted(directory))
                {
                    return directory;
                }

                return Path.Combine(Application.dataPath, directory.Substring("Assets/".Length));
            }

            /// <summary>True while the asset file carries the named field.</summary>
            private static bool CarriesField(string path, string markerField)
            {
                if (string.IsNullOrEmpty(markerField))
                {
                    return false;
                }

                try
                {
                    return File.ReadAllText(path).Contains(markerField);
                }
                catch (IOException)
                {
                    return false;
                }
            }
        }
    }
}
