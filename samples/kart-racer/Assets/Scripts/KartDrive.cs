using UnityEngine;

namespace Unitas.Samples.KartRacer
{
    /// <summary>
    /// Drives the kart: the injected axes set the motor torque, the brake torque
    /// and the steer angle of the wheel colliders, and the wheel visuals follow
    /// the poses the physics engine reports.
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

        private WheelCollider[] _wheels = new WheelCollider[0];
        private Transform?[] _wheelVisuals = new Transform?[0];
        private Rigidbody? _body;
        private bool _targetSpeedReported;
        private bool _steerReported;
        private bool _braking;
        private bool _brakeStarted;
        private bool _brakeReported;
        private Vector3 _brakeStart;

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
            ApplyDrive(throttle, steer, handbrake);
            SyncWheelVisuals();
            ReportTargetSpeed();
            ReportBrakeStop();
            ReportSteer(steer);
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
