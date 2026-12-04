using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Samples.KartRacer
{
    /// <summary>
    /// Counts the laps the kart completes over the lap trigger, reports the
    /// finish to the race manager and writes the player's speed, lap counter
    /// and the race standings into the HUD.
    /// </summary>
    public class RaceLogic : MonoBehaviour
    {
        private const string LapTriggerName = "LapTrigger";        private const string SpeedLabelName = "SpeedLabel";
        private const string LapLabelName = "LapLabel";
        private const string ResultsLabelName = "ResultsLabel";
        private const int MaxLaps = 3;

        private Rigidbody? _body;
        private Text? _speedLabel;
        private Text? _lapLabel;
        private Text? _resultsLabel;
        private RaceManager? _raceManager;
        private int _laps;
        private bool _lapArmed = true;
        private bool _ownsHud;

        /// <summary>The laps the kart completed over the lap trigger.</summary>
        public int LapCount
        {
            get { return _laps; }
        }

        private new void Awake()
        {
            _body = GetComponent<Rigidbody>();
            // Only the player's kart writes the shared HUD: the five grid karts
            // would fight over the same labels.
            KartDrive? kart = GetComponent<KartDrive>();
            _ownsHud = kart != null && kart.IsPlayerKart;
            if (_ownsHud)
            {
                _speedLabel = FindText(SpeedLabelName);
                _lapLabel = FindText(LapLabelName);
            }

            _resultsLabel = FindText(ResultsLabelName);
        }

        private new void Update()
        {
            if (_raceManager == null)
            {
                _raceManager = Object.FindObjectOfType<RaceManager>();
            }

            float speed = _body != null ? _body.velocity.magnitude : 0f;
            if (_speedLabel != null)
            {
                _speedLabel.text = $"Speed {speed:F1} m/s";
            }

            if (_lapLabel != null)
            {
                _lapLabel.text = $"Lap {_laps}";
            }

            if (_resultsLabel != null && _raceManager != null)
            {
                _resultsLabel.text = _raceManager.Standings();
            }
        }

        private new void OnTriggerEnter(Collider other)
        {
            if (other == null || other.gameObject == null)
            {
                return;
            }

            if (!other.gameObject.name.StartsWith(LapTriggerName, System.StringComparison.Ordinal)
                || !_lapArmed
                || _laps >= MaxLaps)
            {
                return;
            }

            _lapArmed = false;
            _laps++;
            Debug.Log($"Lap {_laps} completed");

            if (_laps < MaxLaps)
            {
                return;
            }

            if (_raceManager == null)
            {
                _raceManager = Object.FindObjectOfType<RaceManager>();
            }

            if (_raceManager != null)
            {
                _raceManager.ReportFinish(gameObject.name);
            }
        }

        private new void OnTriggerExit(Collider other)
        {
            if (other == null || other.gameObject == null)
            {
                return;
            }

            if (other.gameObject.name.StartsWith(LapTriggerName, System.StringComparison.Ordinal))
            {
                _lapArmed = true;
            }
        }

        private static Text? FindText(string name)
        {
            GameObject? owner = GameObject.Find(name);
            return owner != null ? owner.GetComponent<Text>() : null;
        }
    }
}
