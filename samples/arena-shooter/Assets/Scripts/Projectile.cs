using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// One shot of the drone. It flies in a straight line, finds its hits with
    /// a sphere cast every fixed step and leaves the world when it leaves the
    /// arena or when its life runs out.
    /// </summary>
    public class Projectile : MonoBehaviour
    {
        /// <summary>The layer the enemies live on.</summary>
        public const int EnemyLayer = 6;

        /// <summary>The layer the walls live on.</summary>
        public const int WallLayer = 7;

        /// <summary>The layers a shot looks for.</summary>
        public const int HitLayers = (1 << EnemyLayer) | (1 << WallLayer);

        /// <summary>The seconds a shot lives before it leaves the world.</summary>
        public float lifetime = 2f;

        /// <summary>The radius of the sphere cast that finds the hits.</summary>
        public float radius = 0.35f;

        /// <summary>The damage the shot carries.</summary>
        public int damage = 1;

        /// <summary>The metres per second the shot travels.</summary>
        public float speed = 40f;

        private Vector3 _direction = Vector3.forward;
        private float _remaining;
        private bool _live;
        private Rigidbody? _body;
        private PoolManager? _pools;
        private ArenaGenerator? _arena;

        /// <summary>True while the shot is in flight.</summary>
        public bool Live
        {
            get { return _live; }
        }

        private new void Awake()
        {
            _body = GetComponent<Rigidbody>();
            if (_body != null)
            {
                _body.isKinematic = true;
                _body.useGravity = false;
            }
        }

        /// <summary>
        /// Sends the shot on its way.
        /// </summary>
        public void Fire(Vector3 origin, Vector3 direction, float shotSpeed, int shotDamage, float shotLifetime, float shotRadius)
        {
            transform.position = origin;
            _direction = direction.sqrMagnitude > 0.0001f ? direction.normalized : Vector3.forward;
            speed = shotSpeed;
            damage = shotDamage;
            lifetime = shotLifetime;
            radius = shotRadius;
            _remaining = shotLifetime;
            _live = true;
        }

        /// <summary>Stops the shot and returns it to the state of a pooled one.</summary>
        public void ResetForPool()
        {
            _live = false;
            _remaining = 0f;
            _direction = Vector3.forward;
        }

        private new void FixedUpdate()
        {
            if (!_live)
            {
                return;
            }

            float step = Time.fixedDeltaTime;
            float distance = speed * step;
            Vector3 origin = transform.position;
            Vector3 target = origin + _direction * distance;

            if (Physics.SphereCast(origin, _direction, radius, out RaycastHit hit, distance, HitLayers, QueryTriggerInteraction.Ignore))
            {
                transform.position = hit.point;
                ApplyDamage(hit.collider);
                Recycle();
                return;
            }

            MoveTo(target);

            _remaining -= step;
            if (_remaining <= 0f)
            {
                Recycle();
                return;
            }

            if (!InsideArena(target))
            {
                Recycle();
            }
        }

        /// <summary>
        /// Damages what the shot hit. The hit object answers the message
        /// itself, so a shot that hits the wall does nothing.
        /// </summary>
        private void ApplyDamage(Collider? collider)
        {
            if (collider == null || collider.gameObject == null)
            {
                return;
            }

            collider.gameObject.SendMessage("ApplyDamage", damage, SendMessageOptions.DontRequireReceiver);
        }

        /// <summary>Moves the shot, through its rigid body when it has one.</summary>
        private void MoveTo(Vector3 target)
        {
            if (_body != null)
            {
                _body.MovePosition(target);
                return;
            }

            transform.position = target;
        }

        /// <summary>True while the shot is inside the arena.</summary>
        private bool InsideArena(Vector3 point)
        {
            if (_arena == null)
            {
                _arena = Object.FindObjectOfType<ArenaGenerator>();
            }

            if (_arena == null)
            {
                return true;
            }

            return _arena.Contains(point);
        }

        /// <summary>Takes the shot out of the world and back into its pool.</summary>
        private void Recycle()
        {
            _live = false;
            if (_pools == null)
            {
                _pools = Object.FindObjectOfType<PoolManager>();
            }

            if (_pools == null)
            {
                gameObject.SetActive(false);
                return;
            }

            _pools.ReleaseProjectile(this);
        }
    }
}
