using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// One enemy of the arena. It holds hit points, it moves toward the drone
    /// and it scores when it dies. A dead enemy goes back to its pool, so the
    /// next wave reuses it.
    /// </summary>
    public class EnemyHealth : MonoBehaviour
    {
        /// <summary>The seconds between two hits the enemy deals.</summary>
        public const float ContactCooldown = 0.5f;

        /// <summary>The name of the enemy type, as the wave content names it.</summary>
        public string enemyType = "Swarmer";

        /// <summary>The hit points the enemy holds.</summary>
        public int hitPoints = 2;

        /// <summary>The metres per second the enemy moves.</summary>
        public float moveSpeed = 4f;

        /// <summary>The points the enemy scores when it dies.</summary>
        public int scoreValue = 10;

        /// <summary>The damage the enemy deals when it reaches the drone.</summary>
        public int contactDamage = 1;

        /// <summary>The metres the enemy keeps from the drone; zero closes in.</summary>
        public float keepDistance = 0f;

        /// <summary>The radius of the enemy.</summary>
        public float radius = 0.5f;

        private bool _dead;
        private float _contactCooldown;
        private PlayerTwinStick? _drone;
        private ScoreState? _score;
        private PoolManager? _pools;
        private ArenaGenerator? _arena;

        /// <summary>The name of the enemy type.</summary>
        public string EnemyType
        {
            get { return enemyType; }
            set { enemyType = value; }
        }

        /// <summary>True while the enemy is alive.</summary>
        public bool Alive
        {
            get { return !_dead; }
        }

        /// <summary>
        /// Takes the damage a shot carries. The enemy dies when its hit points
        /// run out, and it scores once.
        /// </summary>
        public void ApplyDamage(int amount)
        {
            if (_dead || amount <= 0)
            {
                return;
            }

            hitPoints -= amount;
            if (hitPoints > 0)
            {
                return;
            }

            hitPoints = 0;
            Die();
        }

        /// <summary>Returns the enemy to the state of a pooled one.</summary>
        public void ResetForPool()
        {
            _dead = false;
            _contactCooldown = 0f;
        }

        private new void Awake()
        {
            _dead = false;
        }

        private new void Update()
        {
            if (_dead)
            {
                return;
            }

            if (_drone == null)
            {
                _drone = Object.FindObjectOfType<PlayerTwinStick>();
                if (_drone == null)
                {
                    return;
                }
            }

            Move();
            DealContactDamage();
        }

        /// <summary>
        /// Moves the enemy toward the drone, or away from it when it keeps its
        /// distance.
        /// </summary>
        private void Move()
        {
            if (moveSpeed <= 0f || _drone == null)
            {
                return;
            }

            Vector3 position = transform.position;
            Vector3 toDrone = _drone.transform.position - position;
            toDrone.y = 0f;
            float distance = toDrone.magnitude;
            if (distance < 0.001f)
            {
                return;
            }

            Vector3 direction = toDrone / distance;
            if (keepDistance > 0f && distance < keepDistance)
            {
                direction = -direction;
            }

            Vector3 target = position + direction * (moveSpeed * Time.deltaTime);
            if (_arena == null)
            {
                _arena = Object.FindObjectOfType<ArenaGenerator>();
            }

            if (_arena != null && !_arena.Contains(target))
            {
                target = position;
            }

            transform.position = target;
        }

        /// <summary>
        /// Deals the contact damage when the enemy reaches the drone.
        /// </summary>
        private void DealContactDamage()
        {
            if (contactDamage <= 0 || _drone == null)
            {
                return;
            }

            if (_contactCooldown > 0f)
            {
                _contactCooldown -= Time.deltaTime;
                return;
            }

            float reach = radius + 1f;
            Vector3 toDrone = _drone.transform.position - transform.position;
            toDrone.y = 0f;
            if (toDrone.sqrMagnitude > reach * reach)
            {
                return;
            }

            _contactCooldown = ContactCooldown;
            _drone.gameObject.SendMessage("ApplyDamage", contactDamage, SendMessageOptions.DontRequireReceiver);
        }

        /// <summary>
        /// Scores the kill and hands the enemy back to its pool.
        /// </summary>
        private void Die()
        {
            _dead = true;

            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_score != null)
            {
                _score.RegisterKill(GetInstanceID(), scoreValue);
            }

            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_pools == null)
            {
                gameObject.SetActive(false);
                return;
            }

            _pools.ReleaseEnemy(this);
        }
    }
}
