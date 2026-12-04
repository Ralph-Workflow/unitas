using UnityEngine;

namespace Unitas.Samples.Platformer2D
{
    /// <summary>
    /// Kinematic waypoint follower whose phase is a pair (segment, distance): the phase
    /// advances only by the distance the platform travelled, so restoring a phase puts the
    /// platform back in exactly the same world state.
    /// </summary>
    public class MovingPlatform2D : MonoBehaviour
    {
        public const float Speed = 2f;

        private const string WaypointSuffixFirst = "_Waypoint_1";
        private const string WaypointSuffixSecond = "_Waypoint_2";

        private Rigidbody2D? _body;
        private Transform? _first;
        private Transform? _second;
        private float _segmentLength;
        private int _segment;
        private float _distance;
        private bool _resolved;

        public int PhaseSegment => _segment;

        public float PhaseDistance => _distance;

        private new void Awake()
        {
            _body = GetComponent<Rigidbody2D>();
            ResolveWaypoints();
        }

        private new void FixedUpdate()
        {
            if (!ResolveWaypoints())
            {
                return;
            }

            float step = Speed * Time.fixedDeltaTime;
            Advance(step);
            ApplyPhase();
        }

        /// <summary>Restores a recorded phase; the platform resumes from that exact state.</summary>
        public void SetPhase(int segment, float distance)
        {
            _segment = segment == 1 ? 1 : 0;
            _distance = _segmentLength > 0f ? Mathf.Clamp(distance, 0f, _segmentLength) : 0f;
            ApplyPhase();
        }

        public void GetPhase(out int segment, out float distance)
        {
            segment = _segment;
            distance = _distance;
        }

        private bool ResolveWaypoints()
        {
            if (_resolved)
            {
                return true;
            }

            string baseName = gameObject.name;
            GameObject? first = GameObject.Find(baseName + WaypointSuffixFirst);
            GameObject? second = GameObject.Find(baseName + WaypointSuffixSecond);
            if (first == null || second == null)
            {
                return false;
            }

            _first = first.transform;
            _second = second.transform;
            Vector2 a = new Vector2(_first.position.x, _first.position.y);
            Vector2 b = new Vector2(_second.position.x, _second.position.y);
            _segmentLength = Vector2.Distance(a, b);
            _resolved = _segmentLength > 0f;
            return _resolved;
        }

        private void Advance(float step)
        {
            if (_segmentLength <= 0f)
            {
                return;
            }

            _distance += step;
            while (_distance >= _segmentLength)
            {
                _distance -= _segmentLength;
                _segment = _segment == 0 ? 1 : 0;
            }
        }

        private void ApplyPhase()
        {
            if (_first == null || _second == null || _segmentLength <= 0f)
            {
                return;
            }

            Vector2 a = new Vector2(_first.position.x, _first.position.y);
            Vector2 b = new Vector2(_second.position.x, _second.position.y);
            float ratio = _distance / _segmentLength;
            Vector2 target = _segment == 0
                ? a + ((b - a) * ratio)
                : b + ((a - b) * ratio);
            _body?.MovePosition(target);
        }
    }
}
