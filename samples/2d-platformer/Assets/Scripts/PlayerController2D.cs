using System;
using System.Collections.Generic;
using System.IO;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace Unitas.Samples.Platformer2D
{
    public class PlayerController2D : MonoBehaviour
    {
        private const float RunSpeed = 6f;
        private const float RunAcceleration = 60f;
        private const float JumpVelocity = 14.353f;
        private const float MaxFallSpeed = 18f;
        private const float EarlyReleaseCutFactor = 0.4f;
        private const float CoyoteWindowSeconds = 0.1f;
        private const float JumpBufferWindowSeconds = 0.1f;
        private const float ChainWindowSeconds = 3f;
        private const float RespawnFadeSeconds = 0.5f;
        private const int BaseEmberPoints = 100;
        private const int MaxChainMultiplier = 4;
        private const int StartingHearts = 3;
        private const int GroundLayerMask = (1 << 0) | (1 << 6) | (1 << 8);
        private const string FallbackScenePath = "samples/2d-platformer/Assets/Scenes/Rootway.unity";
        private const float RespawnDropHeight = 0.5f;

        [SerializeField]
        private float moveSpeed = RunSpeed;

        [SerializeField]
        private float jumpVelocity = JumpVelocity;

        private const string FootstepObjectName = "Footstep";
        private const string EmberChimeObjectName = "EmberChime";

        private static readonly KeyCode RetryKey = KeyCode.R;
        private static readonly KeyCode SaveKey = KeyCode.S;
        private static readonly KeyCode ContinueKey = KeyCode.C;
        private static readonly KeyCode CorruptKey = KeyCode.X;

        private static string _scenePath = string.Empty;
        private static bool _retryReloadPending;

        private Rigidbody2D? _body;
        private Animator? _animator;
        private AudioSource? _footstepSource;
        private AudioSource? _emberChimeSource;
        private readonly List<GameObject> _collectedEmbers = new List<GameObject>();
        private readonly List<GameObject> _litCheckpoints = new List<GameObject>();
        private Vector2 _respawnPosition;
        private Vector2 _startPosition;
        private float _coyoteTimer;
        private float _jumpBufferTimer;
        private float _chainTimer;
        private float _levelTime;
        private int _embersCollected;
        private int _chainMultiplier;
        private int _glowScore;
        private int _heartsRemaining = StartingHearts;
        private int _respawnStepsRemaining;
        private int _respawnStepsElapsed;
        private int _checkpointEmberBaseline;
        private bool _jumpHeldLastStep;
        private bool _jumpCutApplied;
        private bool _goalReached;
        private string _litCheckpointName = string.Empty;
        private bool _saveLatched;
        private bool _continueLatched;
        private bool _corruptLatched;
        private readonly List<int> _checkpointSegments = new List<int>();
        private readonly List<float> _checkpointDistances = new List<float>();
        private bool _failed;

        private new void Awake()
        {
            _body = GetComponent<Rigidbody2D>();
            _animator = GetComponent<Animator>();
            _footstepSource = GameObject.Find(FootstepObjectName)?.GetComponent<AudioSource>();
            _emberChimeSource = GameObject.Find(EmberChimeObjectName)?.GetComponent<AudioSource>();
            Vector3 initial = transform.position;
            _startPosition = new Vector2(initial.x, initial.y);
            _respawnPosition = _startPosition;
            _scenePath = SceneManager.GetActiveScene().path;
            Debug.Log("Wick lantern ready");
            if (_retryReloadPending)
            {
                Debug.Log($"Level reloaded: {Path.GetFileNameWithoutExtension(ResolveScenePath())}");
                Debug.Log($"Retry hearts: {_heartsRemaining}");
                Debug.Log($"Retry embers: {_embersCollected}");
                Debug.Log($"Retry timer: {_levelTime:F1}");
                Debug.Log($"Retry checkpoints lit: {_litCheckpoints.Count}");
                _retryReloadPending = false;
            }

            LogLevelState("Level start");
        }

        private new void Update()
        {
            HandleLevelTwoInput();
            if (Time.timeScale <= 0f || _goalReached)
            {
                return;
            }

            if (_failed)
            {
                if (Input.GetKeyDown(RetryKey))
                {
                    RetryLevel();
                }

                return;
            }

            float dt = Time.deltaTime;
            if (_chainTimer > 0f)
            {
                _chainTimer = Mathf.Max(0f, _chainTimer - dt);
                if (_chainTimer <= 0f)
                {
                    _chainMultiplier = 0;
                }
            }

            if (IsJumpPressed())
            {
                if (!_jumpHeldLastStep)
                {
                    _jumpBufferTimer = JumpBufferWindowSeconds;
                }
                _jumpHeldLastStep = true;
            }
            else
            {
                _jumpHeldLastStep = false;
            }
        }

        private new void FixedUpdate()
        {
            HandleLevelTwoInput();
            Rigidbody2D? body = _body;
            if (body == null || _goalReached)
            {
                return;
            }

            float dt = Time.fixedDeltaTime;
            if (_failed)
            {
                body.velocity = Vector2.zero;
                return;
            }

            if (_respawnStepsRemaining > 0)
            {
                UpdateRespawnPause(body, dt);
                return;
            }

            _levelTime += dt;
            bool grounded = UpdateTimersAndGround(dt);
            Vector2 velocity = body.velocity;
            float moveX = ReadHorizontalInput();
            float targetVx = moveX * moveSpeed;
            float nextVx = MoveTowards(velocity.x, targetVx, RunAcceleration * dt);
            float nextVy = ComputeVerticalVelocity(velocity.y);
            body.velocity = new Vector2(nextVx, nextVy);
            UpdateAnimator(nextVx, grounded);
        }

        private void UpdateRespawnPause(Rigidbody2D body, float dt)
        {
            _respawnStepsRemaining--;
            _respawnStepsElapsed++;
            if (_respawnStepsRemaining > 0)
            {
                return;
            }

            body.MovePosition(_respawnPosition);
            body.velocity = Vector2.zero;
            body.simulated = true;
            RestoreEmbers();
            RestorePlatformPhases(_checkpointSegments, _checkpointDistances);
            Debug.Log(
                $"Wick respawned at ({_respawnPosition.x:F2}, {_respawnPosition.y:F2}) " +
                $"velocity {body.velocity.magnitude:F1} delay {_respawnStepsElapsed * dt:F2}s hearts {_heartsRemaining}");
        }

        private bool UpdateTimersAndGround(float dt)
        {
            bool grounded = CheckGrounded();
            if (grounded)
            {
                _coyoteTimer = CoyoteWindowSeconds;
                _jumpCutApplied = false;
            }
            else
            {
                _coyoteTimer = Mathf.Max(0f, _coyoteTimer - dt);
            }

            if (_jumpBufferTimer > 0f)
            {
                _jumpBufferTimer = Mathf.Max(0f, _jumpBufferTimer - dt);
            }

            return grounded;
        }

        private void UpdateAnimator(float velocityX, bool grounded)
        {
            float speed = Mathf.Clamp01(Mathf.Abs(velocityX) / moveSpeed);
            Animator? animator = _animator;
            if (animator != null)
            {
                animator.SetFloat("Speed", speed);
                animator.SetBool("Grounded", grounded);
            }
        }

        private void OnFootstep()
        {
            Debug.Log("Wick footstep");
            PlayOneShot(_footstepSource);
        }

        private static void PlayOneShot(AudioSource? source)
        {
            AudioClip? clip = source?.clip;
            if (source == null || clip == null)
            {
                return;
            }
            source.PlayOneShot(clip);
        }

        private float ComputeVerticalVelocity(float currentVy)
        {
            float nextVy = currentVy;
            if (_jumpBufferTimer > 0f && _coyoteTimer > 0f)
            {
                nextVy = jumpVelocity;
                _jumpBufferTimer = 0f;
                _coyoteTimer = 0f;
                _jumpCutApplied = false;
                Debug.Log("Wick jumped");
            }
            else if (!IsJumpPressed() && nextVy > 0f && !_jumpCutApplied)
            {
                nextVy *= EarlyReleaseCutFactor;
                _jumpCutApplied = true;
            }

            if (nextVy < -MaxFallSpeed)
            {
                nextVy = -MaxFallSpeed;
            }

            return nextVy;
        }

        private bool CheckGrounded()
        {
            ContactFilter2D filter = new ContactFilter2D
            {
                useTriggers = false,
                useOutsideNormalAngle = true,
                minNormalAngle = 45f,
                maxNormalAngle = 135f,
            };
            Vector3 pos = transform.position;
            RaycastHit2D[] hits = Physics2D.BoxCast(
                new Vector2(pos.x, pos.y + 0.25f),
                new Vector2(0.5f, 0.2f),
                0f,
                new Vector2(0f, -1f),
                1.1f,
                filter,
                GroundLayerMask);
            return hits.Length > 0;
        }

        private new void OnTriggerEnter2D(Collider2D other)
        {
            if (other == null || other.gameObject == null || _goalReached)
            {
                return;
            }

            string otherName = other.gameObject.name;
            if (otherName.StartsWith("Ember", StringComparison.Ordinal))
            {
                CollectEmber(other.gameObject);
            }
            else if (otherName.StartsWith("Checkpoint", StringComparison.Ordinal))
            {
                LightCheckpoint(other.gameObject);
            }
            else if (otherName.StartsWith("Thorn", StringComparison.Ordinal)
                || otherName.StartsWith("Hazard", StringComparison.Ordinal))
            {
                LoseHeart(otherName);
            }
            else if (otherName.StartsWith("GoalBell", StringComparison.Ordinal))
            {
                RingGoalBell();
            }
        }

        private new void OnCollisionEnter2D(Collision2D collision)
        {
            if (collision == null || collision.gameObject == null || _goalReached)
            {
                return;
            }

            string otherName = collision.gameObject.name;
            if (otherName.StartsWith("Thorn", StringComparison.Ordinal)
                || otherName.StartsWith("Hazard", StringComparison.Ordinal))
            {
                LoseHeart(otherName);
            }
        }

        private void CollectEmber(GameObject ember)
        {
            if (!ember.activeSelf)
            {
                return;
            }

            ember.SetActive(false);
            _collectedEmbers.Add(ember);
            _embersCollected++;
            _chainMultiplier = _chainTimer > 0f
                ? Math.Min(MaxChainMultiplier, _chainMultiplier + 1)
                : 1;
            _chainTimer = ChainWindowSeconds;
            _glowScore += BaseEmberPoints * _chainMultiplier;
            PlayOneShot(_emberChimeSource);
            Debug.Log($"Ember collected: {_embersCollected} glow {_glowScore} chain x{_chainMultiplier}");
        }

        private void LightCheckpoint(GameObject checkpoint)
        {
            _litCheckpoints.Add(checkpoint);
            Vector3 pos = checkpoint.transform.position;
            // Drop Wick clear of any platform the lantern stands over: spawning his
            // body inside a platform collider leaves the body wedged and the run dead.
            _respawnPosition = new Vector2(pos.x, pos.y + RespawnDropHeight);
            _checkpointEmberBaseline = _embersCollected;
            _litCheckpointName = checkpoint.name;
            _checkpointSegments.Clear();
            _checkpointDistances.Clear();
            CollectPlatformPhases(_checkpointSegments, _checkpointDistances);
            Debug.Log($"Checkpoint lit: {checkpoint.name}");
        }

        private void LoseHeart(string hazardName)
        {
            Rigidbody2D? body = _body;
            if (body == null || _respawnStepsRemaining > 0 || _failed)
            {
                return;
            }

            _heartsRemaining = Math.Max(0, _heartsRemaining - 1);
            _chainMultiplier = 0;
            _chainTimer = 0f;
            body.velocity = Vector2.zero;
            body.simulated = false;
            _animator?.SetTrigger("Hurt");
            Debug.Log($"Heart lost to {hazardName}: {_heartsRemaining} remaining");
            if (_heartsRemaining == 0)
            {
                _failed = true;
                Debug.Log("Out of light");
                return;
            }

            _respawnStepsRemaining = RespawnFadeSteps();
            _respawnStepsElapsed = 0;
        }

        private void RestoreEmbers()
        {
            int restored = 0;
            while (_checkpointEmberBaseline < _collectedEmbers.Count)
            {
                GameObject ember = _collectedEmbers[_checkpointEmberBaseline];
                _collectedEmbers.RemoveAt(_checkpointEmberBaseline);
                ember.SetActive(true);
                Debug.Log($"Ember restored: {ember.name}");
                restored++;
            }

            Debug.Log($"Embers restored: {restored}");
            _embersCollected = _collectedEmbers.Count;
            _glowScore = 0;
        }

        private void HandleLevelTwoInput()
        {
            if (ConsumeKeyPress(SaveKey, ref _saveLatched))
            {
                SaveRun();
            }

            if (ConsumeKeyPress(ContinueKey, ref _continueLatched))
            {
                ContinueRun();
            }

            if (ConsumeKeyPress(CorruptKey, ref _corruptLatched))
            {
                SaveStore.Corrupt();
            }
        }

        private static bool ConsumeKeyPress(KeyCode key, ref bool latched)
        {
            bool down = Input.GetKey(key) || Input.GetKeyDown(key);
            if (!down)
            {
                latched = false;
                return false;
            }

            if (latched)
            {
                return false;
            }

            latched = true;
            return true;
        }

        private void SaveRun()
        {
            List<int> segments = new List<int>();
            List<float> distances = new List<float>();
            CollectPlatformPhases(segments, distances);
            SaveStore.Save(_litCheckpointName, _embersCollected, segments, distances);
        }

        private void ContinueRun()
        {
            SaveData data;
            if (!SaveStore.TryLoad(out data))
            {
                return;
            }

            _embersCollected = data.embers;
            _litCheckpointName = data.checkpoint ?? string.Empty;
            RestorePlatformPhases(data.phaseSegments, data.phaseDistances);
            GameObject? checkpoint = string.IsNullOrEmpty(_litCheckpointName)
                ? null
                : GameObject.Find(_litCheckpointName);
            if (checkpoint != null)
            {
                Vector3 pos = checkpoint.transform.position;
                Vector2 target = new Vector2(pos.x, pos.y + RespawnDropHeight);
                _respawnPosition = target;
                _body?.MovePosition(target);
            }

            Debug.Log($"continue:checkpoint={_litCheckpointName}");
        }

        private static void CollectPlatformPhases(List<int> segments, List<float> distances)
        {
            MovingPlatform2D[] platforms = UnityEngine.Object.FindObjectsOfType<MovingPlatform2D>();
            for (int i = 0; i < platforms.Length; i++)
            {
                int segment;
                float distance;
                platforms[i].GetPhase(out segment, out distance);
                segments.Add(segment);
                distances.Add(distance);
            }
        }

        private static void RestorePlatformPhases(List<int> segments, List<float> distances)
        {
            MovingPlatform2D[] platforms = UnityEngine.Object.FindObjectsOfType<MovingPlatform2D>();
            int restored = 0;
            for (int i = 0; i < platforms.Length; i++)
            {
                if (segments == null || distances == null || i >= segments.Count || i >= distances.Count)
                {
                    break;
                }

                platforms[i].SetPhase(segments[i], distances[i]);
                restored++;
            }

            Debug.Log($"restore:phases={restored}");
        }

        private void RetryLevel()
        {
            Debug.Log("Retry level");
            _retryReloadPending = true;
            SceneManager.LoadScene(ResolveScenePath(), LoadSceneMode.Single);
        }

        private static string ResolveScenePath()
        {
            return string.IsNullOrEmpty(_scenePath) ? FallbackScenePath : _scenePath;
        }

        private void LogLevelState(string label)
        {
            Debug.Log(
                $"{label}: hearts {_heartsRemaining} embers {_embersCollected} " +
                $"timer {_levelTime:F1} checkpoints lit {_litCheckpoints.Count}");
        }

        private static int RespawnFadeSteps()
        {
            return Math.Max(1, (int)Math.Round(RespawnFadeSeconds / Time.fixedDeltaTime));
        }

        private void RingGoalBell()
        {
            _goalReached = true;
            Rigidbody2D? body = _body;
            if (body != null)
            {
                body.velocity = Vector2.zero;
            }

            Debug.Log($"Goal bell rung: embers {_embersCollected} glow {_glowScore}");
            _animator?.SetTrigger("Cheer");
        }

        private static float ReadHorizontalInput()
        {
            if (Input.GetKey(KeyCode.D) || Input.GetKey(KeyCode.RightArrow))
            {
                return 1f;
            }

            if (Input.GetKey(KeyCode.A) || Input.GetKey(KeyCode.LeftArrow))
            {
                return -1f;
            }

            return Input.GetInjectedAxis("Horizontal");
        }

        private static bool IsJumpPressed()
        {
            return Input.GetKey(KeyCode.Space)
                || Input.GetKey(KeyCode.W)
                || Input.GetKey(KeyCode.UpArrow);
        }

        private static float MoveTowards(float current, float target, float maxDelta)
        {
            if (Mathf.Abs(target - current) <= maxDelta)
            {
                return target;
            }

            return current + (Mathf.Sign(target - current) * maxDelta);
        }
    }
}
