using System.Collections.Generic;
using UnityEngine;

namespace Unitas.Samples.KartRacer
{
    /// <summary>
    /// Drives the kart: the injected axes set the motor torque, the brake torque
    /// and the steer angle of the wheel colliders, and the wheel visuals follow
    /// the poses the physics engine reports. A grid kart drives itself around
    /// the track once the race starts.
    /// </summary>
    public class KartDrive : MonoBehaviour
    {
        private const float DefaultMaxMotorTorque = 150f;
        private const float DefaultMaxBrakeTorque = 300f;
        private const float DefaultMaxSteerAngle = 28f;
        private const float DefaultTargetSpeed = 10f;
        private const float DefaultMaxBrakeDistance = 6f;
        private const float ReverseSpeedThreshold = 0.5f;
        private const float BrakeStopSpeed = 0.5f;
        private const float BrakeEntrySpeed = 5f;

        // The grid driver: the pace it keeps over the lap markers of the
        // straight test track.
        private const float AiTargetSpeed = 8f;
        private const int MaxLaps = 3;

        // The circuit: the waypoints the scene authors for the loop, the
        // distance at which a waypoint counts as reached and the speed the kart
        // keeps when it closes on a waypoint. The loop is narrow, so the kart
        // keeps a quarter of the steer angle and a slower pace than the
        // straight track: a hard turn slips the tires and throws the kart
        // into the wall.
        private const string WaypointNamePrefix = "CircuitWaypoint";
        private const int MaxWaypoints = 16;
        private const float WaypointReachDistance = 5f;
        private const float CornerSlowdownDistance = 14f;
        private const float CornerSteerAngle = 30f;
        private const float CornerSteerLimit = 0.6f;
        private const float CircuitPace = 4f;

        [SerializeField]
        private float maxMotorTorque = DefaultMaxMotorTorque;

        [SerializeField]
        private float maxBrakeTorque = DefaultMaxBrakeTorque;

        [SerializeField]
        private float maxSteerAngle = DefaultMaxSteerAngle;

        [SerializeField]
        private float targetSpeed = DefaultTargetSpeed;

        [SerializeField]
        private float maxBrakeDistance = DefaultMaxBrakeDistance;

        [SerializeField]
        private bool autopilot;

        [SerializeField]
        private float speedMultiplier = 1f;

        private WheelCollider[] _wheels = new WheelCollider[0];
        private Transform?[] _wheelVisuals = new Transform?[0];
        private Rigidbody? _body;
        private Vector3[] _waypoints = new Vector3[0];
        private int _waypointIndex;
        private bool _targetSpeedReported;
        private bool _steerReported;
        private bool _braking;
        private bool _brakeStarted;
        private bool _brakeReported;
        private Vector3 _brakeStart;
        private bool _isPlayerKart;
        private bool _autopilot;
        private bool _ownsReports;
        private bool _finished;
        private float _pace = 1f;
        private RaceManager? _raceManager;
        private RaceLogic? _raceLogic;

        /// <summary>True when the player drives this kart.</summary>
        public bool IsPlayerKart => !autopilot;

        private new void Awake()
        {
            _body = GetComponent<Rigidbody>();
            _wheels = GetComponentsInChildren<WheelCollider>(true);
            _wheelVisuals = new Transform?[_wheels.Length];
            for (int index = 0; index < _wheels.Length; index++)
            {
                Transform wheelTransform = _wheels[index].transform;
                _wheelVisuals[index] = wheelTransform.childCount > 0 ? wheelTransform.GetChild(0) : null;
            }

            _raceLogic = GetComponent<RaceLogic>();
            _isPlayerKart = !autopilot;
            _autopilot = autopilot;
            _ownsReports = _isPlayerKart;
            _pace = speedMultiplier;
            _waypoints = ResolveWaypoints();
        }

        /// <summary>
        /// The waypoints the scene authors for the circuit loop. The grid reads
        /// them from the scene, so the loop and its walls stay in one place.
        /// </summary>
        private static Vector3[] ResolveWaypoints()
        {
            List<Vector3> points = new List<Vector3>();
            for (int index = 1; index <= MaxWaypoints; index++)
            {
                GameObject? waypoint = GameObject.Find(WaypointNamePrefix + index.ToString());
                if (waypoint == null)
                {
                    break;
                }

                points.Add(waypoint.transform.position);
            }

            return points.ToArray();
        }

        private new void Update()
        {
            float throttle = ReadAxis(KeyCode.W, KeyCode.UpArrow, KeyCode.S, KeyCode.DownArrow);
            if (throttle == 0f)
            {
                throttle = Input.GetInjectedAxis("Vertical");
            }

            float steer = ReadAxis(KeyCode.D, KeyCode.RightArrow, KeyCode.A, KeyCode.LeftArrow);
            if (steer == 0f)
            {
                steer = Input.GetInjectedAxis("Horizontal");
            }

            bool handbrake = Input.GetKey(KeyCode.Space);

            if (_raceManager == null)
            {
                _raceManager = Object.FindObjectOfType<RaceManager>();
                if (_raceManager != null)
                {
                    _raceManager.RegisterKart(gameObject.name);
                }
            }

            bool racing = _raceManager != null && _raceManager.IsRacing;
            bool playerInput = throttle != 0f || steer != 0f || handbrake;

            if (racing && (_autopilot || (_isPlayerKart && !playerInput)))
            {
                DriveGridKart();
            }
            else if (!racing && !_isPlayerKart)
            {
                // The grid waits behind the start line until the race starts.
                ApplyDrive(0f, 0f, false);
            }
            else
            {
                ApplyDrive(throttle, steer, handbrake);
            }

            SyncWheelVisuals();
            if (_ownsReports)
            {
                ReportTargetSpeed();
                ReportBrakeStop();
                ReportSteer(steer);
            }
        }

        /// <summary>
        /// Drives the grid kart down the track: it holds its pace over the lap
        /// markers and brakes to a stop once it completed the last lap.
        /// </summary>
        private void DriveGridKart()
        {
            Rigidbody? body = _body;
            if (body == null)
            {
                return;
            }

            if (_raceManager != null && _raceManager.CircuitArmed)
            {
                DriveCircuit(body);
                return;
            }

            if (_raceLogic != null && _raceLogic.LapCount >= MaxLaps)
            {
                _finished = true;
            }

            if (_finished)
            {
                ApplyDrive(0f, 0f, true);
                return;
            }

            float speed = body.velocity.magnitude;
            float throttle = speed < AiTargetSpeed * _pace ? 1f : 0f;
            ApplyDrive(throttle, 0f, false);
        }

        /// <summary>
        /// Drives the circuit: the kart steers toward the active waypoint
        /// through the same steer angle surface the player input uses, slows
        /// into the corners and takes the next waypoint when it reaches one.
        /// </summary>
        private void DriveCircuit(Rigidbody body)
        {
            if (_raceManager != null
                && _raceManager.LapCount(gameObject.name) >= RaceManager.CircuitLaps)
            {
                _finished = true;
            }

            if (_finished)
            {
                ApplyDrive(0f, 0f, true);
                return;
            }

            if (_waypoints.Length == 0)
            {
                // The scene's waypoints may not exist yet when the kart awakes,
                // so the loop is looked up again until the scene has them.
                _waypoints = ResolveWaypoints();
            }

            if (_waypoints.Length == 0)
            {
                ApplyDrive(1f, 0f, false);
                return;
            }

            Vector3 toTarget = _waypoints[_waypointIndex] - body.position;
            toTarget.y = 0f;
            float distance = toTarget.magnitude;

            Vector3 forward = TravelDirection(body);
            float heading = Mathf.Atan2(
                forward.z * toTarget.x - forward.x * toTarget.z,
                Vector3.Dot(forward, toTarget)) * Mathf.Rad2Deg;
            float steer = Mathf.Clamp(heading / CornerSteerAngle, -1f, 1f) * CornerSteerLimit;

            if (distance < WaypointReachDistance)
            {
                _waypointIndex = (_waypointIndex + 1) % _waypoints.Length;
            }

            float speed = body.velocity.magnitude;
            float pace = CircuitPace * _pace;
            if (distance < CornerSlowdownDistance)
            {
                pace = Mathf.Min(pace, 1.5f + distance * 0.4f);
            }

            ApplyDrive(speed < pace ? 1f : 0f, steer, false);
        }

        /// <summary>
        /// The direction the kart travels. The managed transform keeps the
        /// rotation the scene authored, so the kart steers by the direction it
        /// drives and not by a heading that never turns.
        /// </summary>
        private static Vector3 TravelDirection(Rigidbody body)
        {
            Vector3 direction = body.velocity;
            direction.y = 0f;
            if (direction.sqrMagnitude < 0.04f)
            {
                return body.transform.forward;
            }

            return direction.normalized;
        }

        /// <summary>
        /// Reports the lap markers the kart crossed. The race manager counts
        /// the lap from the markers in order, so a kart that only runs the
        /// straight track never completes a circuit lap.
        /// </summary>
        private new void OnTriggerEnter(Collider other)
        {
            if (other == null || other.gameObject == null || _raceManager == null)
            {
                return;
            }

            _raceManager.ReportGate(gameObject.name, other.gameObject.name);
        }

        private void ApplyDrive(float throttle, float steer, bool handbrake)
        {
            Rigidbody? body = _body;
            float speed = body != null ? body.velocity.magnitude : 0f;
            float motor = 0f;
            float brake = 0f;

            if (handbrake || throttle < 0f)
            {
                brake = maxBrakeTorque;
            }

            if (throttle > 0f)
            {
                motor = throttle * maxMotorTorque;
            }
            else if (throttle < 0f && speed < ReverseSpeedThreshold)
            {
                motor = throttle * maxMotorTorque * 0.5f;
            }

            for (int index = 0; index < _wheels.Length; index++)
            {
                WheelCollider wheel = _wheels[index];
                wheel.motorTorque = motor;
                wheel.brakeTorque = brake;
                wheel.steerAngle = IsFrontWheel(wheel) ? steer * maxSteerAngle : 0f;
            }

            _braking = brake > 0f;
        }

        private void SyncWheelVisuals()
        {
            for (int index = 0; index < _wheels.Length; index++)
            {
                Transform? visual = _wheelVisuals[index];
                if (visual == null)
                {
                    continue;
                }

                _wheels[index].GetWorldPose(out Vector3 position, out Quaternion rotation);
                visual.position = position;
                visual.rotation = rotation;
            }
        }

        private void ReportTargetSpeed()
        {
            Rigidbody? body = _body;
            if (_targetSpeedReported || body == null || body.velocity.magnitude < targetSpeed)
            {
                return;
            }

            _targetSpeedReported = true;
            Debug.Log($"Kart target speed {targetSpeed:F1} m/s reached");
        }

        private void ReportBrakeStop()
        {
            Rigidbody? body = _body;
            if (body == null)
            {
                return;
            }

            if (!_braking)
            {
                _brakeStarted = false;
                _brakeReported = false;
                return;
            }

            if (!_brakeStarted)
            {
                _brakeStarted = true;
                _brakeStart = body.position;
                // The brake distance only means something if the kart was moving when the brake went on.
                float entrySpeed = body.velocity.magnitude;
                string entryVerdict = entrySpeed >= BrakeEntrySpeed ? "sufficient" : "insufficient";
                Debug.Log($"Kart brake entry speed {entrySpeed:F1} m/s {entryVerdict}");
            }

            if (_brakeReported)
            {
                return;
            }

            if (body.velocity.magnitude > BrakeStopSpeed)
            {
                return;
            }

            _brakeReported = true;
            float distance = Vector3.Distance(_brakeStart, body.position);
            string verdict = distance <= maxBrakeDistance
                ? $"within {maxBrakeDistance:F1} m bound"
                : $"over {maxBrakeDistance:F1} m bound";
            Debug.Log($"Kart brake stop distance {distance:F1} m {verdict}");
        }

        private void ReportSteer(float steer)
        {
            if (_steerReported || steer == 0f)
            {
                return;
            }

            _steerReported = true;
            Debug.Log($"Kart steer angle {steer * maxSteerAngle:F1} deg applied");
        }

        // The front wheels are the ones the kart drives with: they sit ahead of
        // the body origin, the rear wheels only follow.
        private static bool IsFrontWheel(WheelCollider wheel)
        {
            return wheel.transform.localPosition.z > 0f;
        }

        private static float ReadAxis(
            KeyCode positiveKey,
            KeyCode positiveAlternate,
            KeyCode negativeKey,
            KeyCode negativeAlternate)
        {
            if (Input.GetKey(positiveKey) || Input.GetKey(positiveAlternate))
            {
                return 1f;
            }

            if (Input.GetKey(negativeKey) || Input.GetKey(negativeAlternate))
            {
                return -1f;
            }

            return 0f;
        }
    }
}
