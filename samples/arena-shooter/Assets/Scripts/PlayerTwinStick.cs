using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The drone the player flies: one stick moves it, the other aims, and it
    /// fires while it aims.
    /// </summary>
    /// <remarks>
    /// The drone hovers over the arena floor and never falls, so it waits at
    /// the centre of the arena until the player moves it.
    /// </remarks>
    public class PlayerTwinStick : MonoBehaviour
    {
        /// <summary>The metres per second the drone flies.</summary>
        public float moveSpeed = 8f;

        /// <summary>The height the drone hovers over the arena floor.</summary>
        public float hoverHeight = 1f;

        /// <summary>The shots the weapon fires every second.</summary>
        public float fireRate = 12f;

        /// <summary>The metres per second a shot travels.</summary>
        public float projectileSpeed = 40f;

        /// <summary>The damage one shot carries.</summary>
        public int damage = 1;

        /// <summary>The seconds a shot lives.</summary>
        public float projectileLifetime = 2f;

        /// <summary>The radius of the sphere cast that finds the hits.</summary>
        public float hitRadius = 0.35f;

        /// <summary>The pellets one burst holds.</summary>
        public int pellets = 1;

        /// <summary>The degrees the pellets of one burst spread over.</summary>
        public float spreadDegrees = 0f;

        /// <summary>True while the drone fires as soon as it aims.</summary>
        public bool autoFire = true;

        /// <summary>The folder the weapon definitions live in.</summary>
        public string assetDirectory = "Assets/Data";

        private Rigidbody? _body;
        private ScoreState? _score;
        private PoolManager? _pools;
        private DebugOverlay? _overlay;
        private Camera? _camera;
        private float _fireCooldown;
        private Vector3 _aim;

        /// <summary>The direction the drone aims.</summary>
        public Vector3 AimDirection
        {
            get { return _aim; }
        }

        /// <summary>True while the drone holds a fire request.</summary>
        public bool Firing
        {
            get { return _aim.sqrMagnitude > 0.01f || PointerAiming(); }
        }

        private new void Awake()
        {
            _body = GetComponent<Rigidbody>();
            if (_body == null)
            {
                _body = gameObject.AddComponent<Rigidbody>();
            }

            _body.useGravity = false;
            _body.isKinematic = false;
            _body.mass = 1f;

            if (GetComponent<CapsuleCollider>() == null)
            {
                CapsuleCollider capsule = gameObject.AddComponent<CapsuleCollider>();
                capsule.radius = 0.5f;
                capsule.height = 1f;
                capsule.center = Vector3.zero;
            }

            transform.position = new Vector3(0f, hoverHeight, 0f);
            ApplyWeaponDefinition();
        }

        /// <summary>
        /// Takes the damage the drone suffers. The score state owns the lives
        /// and the kill chain.
        /// </summary>
        public void ApplyDamage(int amount)
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_score == null)
            {
                return;
            }

            _score.RegisterDamage(amount);
        }

        private new void Update()
        {
            ReadAim();
            Move();
            Fire();
        }

        /// <summary>
        /// Reads the aim: the arrow keys aim, and the mouse aims while it
        /// fires. The aim never reaches the weapon while the debug overlay
        /// holds the pointer.
        /// </summary>
        private void ReadAim()
        {
            Vector3 aim = Vector3.zero;
            if (Input.GetKey(KeyCode.UpArrow))
            {
                aim.z += 1f;
            }

            if (Input.GetKey(KeyCode.DownArrow))
            {
                aim.z -= 1f;
            }

            if (Input.GetKey(KeyCode.RightArrow))
            {
                aim.x += 1f;
            }

            if (Input.GetKey(KeyCode.LeftArrow))
            {
                aim.x -= 1f;
            }

            _aim = aim.sqrMagnitude > 0.01f ? aim.normalized : Vector3.zero;
        }

        /// <summary>
        /// Moves the drone over the arena floor. The drone hovers, so it keeps
        /// its height whatever the physics does.
        /// </summary>
        private void Move()
        {
            Vector3 input = Vector3.zero;
            if (Input.GetKey(KeyCode.W))
            {
                input.z += 1f;
            }

            if (Input.GetKey(KeyCode.S))
            {
                input.z -= 1f;
            }

            if (Input.GetKey(KeyCode.D))
            {
                input.x += 1f;
            }

            if (Input.GetKey(KeyCode.A))
            {
                input.x -= 1f;
            }

            if (input.sqrMagnitude > 0.01f)
            {
                input = input.normalized;
            }

            Vector3 velocity = _body != null ? _body.velocity : Vector3.zero;
            velocity.x = input.x * moveSpeed;
            velocity.z = input.z * moveSpeed;
            velocity.y = 0f;

            Vector3 position = transform.position;
            if (_body != null)
            {
                _body.velocity = velocity;
            }
            else
            {
                position += velocity * Time.deltaTime;
            }

            position.y = hoverHeight;
            transform.position = position;
        }

        /// <summary>
        /// Fires a burst while the drone aims. A click the debug overlay used
        /// never reaches the weapon.
        /// </summary>
        private void Fire()
        {
            _fireCooldown -= Time.deltaTime;
            if (_fireCooldown > 0f)
            {
                return;
            }

            if (!Firing)
            {
                return;
            }

            _fireCooldown = 1f / Mathf.Max(0.1f, fireRate);
            Debug.Log("Weapon fired");

            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_pools == null)
            {
                return;
            }

            Vector3 direction = ResolveFireDirection();
            int shotCount = Mathf.Max(1, pellets);
            for (int index = 0; index < shotCount; index++)
            {
                Projectile? projectile = _pools.AcquireProjectile();
                if (projectile == null)
                {
                    return;
                }

                projectile.Fire(
                    transform.position,
                    SpreadDirection(direction, index, shotCount),
                    projectileSpeed,
                    damage,
                    projectileLifetime,
                    hitRadius);
            }
        }

        /// <summary>
        /// The direction a burst flies in: the mouse when the mouse aims, and
        /// the nearest enemy when the keyboard aims.
        /// </summary>
        private Vector3 ResolveFireDirection()
        {
            if (PointerAiming())
            {
                Vector3 point = PointerPointOnPlane();
                Vector3 direction = point - transform.position;
                if (direction.sqrMagnitude > 0.0001f)
                {
                    return direction.normalized;
                }
            }

            EnemyHealth? target = NearestEnemy();
            if (target != null)
            {
                Vector3 direction = target.transform.position - transform.position;
                if (direction.sqrMagnitude > 0.0001f)
                {
                    return direction.normalized;
                }
            }

            return _aim.sqrMagnitude > 0.01f ? _aim : transform.forward;
        }

        /// <summary>
        /// Spreads the pellets of one burst over the spread of the weapon.
        /// </summary>
        private Vector3 SpreadDirection(Vector3 direction, int index, int count)
        {
            if (count <= 1 || spreadDegrees <= 0f)
            {
                return direction;
            }

            float step = spreadDegrees / (count - 1);
            float angle = (index - (count - 1) * 0.5f) * step * Mathf.Deg2Rad;
            float cos = Mathf.Cos(angle);
            float sin = Mathf.Sin(angle);
            return new Vector3(direction.x * cos - direction.z * sin, direction.y, direction.x * sin + direction.z * cos);
        }

        /// <summary>The enemy the drone shoots at.</summary>
        private EnemyHealth? NearestEnemy()
        {
            EnemyHealth[] enemies = Object.FindObjectsOfType<EnemyHealth>();
            EnemyHealth? nearest = null;
            float nearestDistance = 0f;
            for (int index = 0; index < enemies.Length; index++)
            {
                EnemyHealth enemy = enemies[index];
                if (enemy == null || !enemy.Alive || !enemy.gameObject.activeInHierarchy)
                {
                    continue;
                }

                float distance = (enemy.transform.position - transform.position).sqrMagnitude;
                if (nearest == null || distance < nearestDistance)
                {
                    nearest = enemy;
                    nearestDistance = distance;
                }
            }

            return nearest;
        }

        /// <summary>
        /// True while the mouse aims the drone and the debug overlay does not
        /// hold the pointer.
        /// </summary>
        private bool PointerAiming()
        {
            if (!Input.GetMouseButton(0))
            {
                return false;
            }

            if (_overlay == null)
            {
                _overlay = Object.FindObjectOfType<DebugOverlay>();
            }

            if (_overlay == null)
            {
                return true;
            }

            return !_overlay.HoldsPointer(Input.mousePosition);
        }

        /// <summary>
        /// The point of the arena floor the pointer stands on.
        /// </summary>
        private Vector3 PointerPointOnPlane()
        {
            if (_camera == null)
            {
                _camera = Object.FindObjectOfType<Camera>();
            }

            if (_camera == null)
            {
                return transform.position + _aim;
            }

            Ray ray = _camera.ScreenPointToRay(Input.mousePosition);
            if (Mathf.Abs(ray.direction.y) < 0.0001f)
            {
                return transform.position + _aim;
            }

            float distance = (hoverHeight - ray.origin.y) / ray.direction.y;
            return ray.origin + ray.direction * distance;
        }

        /// <summary>
        /// Takes the weapon definition the project holds, so the content
        /// drives the weapon the drone fires.
        /// </summary>
        private void ApplyWeaponDefinition()
        {
            System.Collections.Generic.List<WeaponDefinition> definitions =
                PoolManager.AssetContent.LoadAll<WeaponDefinition>(assetDirectory, "hitRadius");
            if (definitions.Count == 0)
            {
                return;
            }

            WeaponDefinition definition = definitions[0];
            fireRate = definition.fireRate;
            projectileSpeed = definition.projectileSpeed;
            damage = definition.damage;
            projectileLifetime = definition.projectileLifetime;
            hitRadius = definition.hitRadius;
            pellets = definition.pellets;
            spreadDegrees = definition.spreadDegrees;
        }
    }
}
