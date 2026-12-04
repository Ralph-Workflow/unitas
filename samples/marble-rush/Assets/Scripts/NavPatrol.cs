using UnityEngine;
using UnityEngine.AI;

namespace Unitas.Samples.MarbleRush
{
    public class NavPatrol : MonoBehaviour
    {
        private const int DwellFrames = 60;
        private const float PatrolSpeed = 4f;

        private static readonly Vector3[] Waypoints =
        {
            new Vector3(3.1f, 0f, 0.1f),
            new Vector3(3.1f, 0f, 3.6f),
            new Vector3(-3.1f, 0f, 3.6f),
            new Vector3(-3.1f, 0f, 0.1f),
        };

        private NavMeshAgent? _agent;
        private int _waypointIndex;
        private int _dwellFrames;
        private bool _destinationAccepted;

        private new void Start()
        {
            _agent = GetComponent<NavMeshAgent>() ?? AddComponent<NavMeshAgent>();
            _agent.speed = PatrolSpeed;
            SendToWaypoint();
        }

        private new void Update()
        {
            if (_agent == null)
            {
                return;
            }

            if (_dwellFrames > 0)
            {
                _dwellFrames--;
                if (_dwellFrames == 0)
                {
                    _agent.isStopped = false;
                }

                return;
            }

            if (!_destinationAccepted || _agent.hasPath)
            {
                return;
            }

            Debug.Log($"NavPatrol reached waypoint {_waypointIndex} at {transform.position}");
            _waypointIndex = (_waypointIndex + 1) % Waypoints.Length;
            _dwellFrames = DwellFrames;
            _agent.isStopped = true;
            SendToWaypoint();
        }

        private void SendToWaypoint()
        {
            if (_agent == null)
            {
                return;
            }

            _destinationAccepted = _agent.SetDestination(Waypoints[_waypointIndex]);
            if (_destinationAccepted)
            {
                Debug.Log($"NavPatrol destination waypoint {_waypointIndex} accepted");
                return;
            }

            Debug.Log($"NavPatrol could not reach waypoint {_waypointIndex} status {_agent.pathStatus}");
        }
    }
}
