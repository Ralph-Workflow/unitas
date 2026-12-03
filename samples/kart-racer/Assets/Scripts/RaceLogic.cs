using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Samples.KartRacer
{
    /// <summary>
    /// Counts the laps the kart completes over the lap trigger and writes the
    /// speed and the lap counter into the HUD.
    /// </summary>
    public class RaceLogic : MonoBehaviour
    {
        private const string LapTriggerName = "LapTrigger";

        private Rigidbody? _body;
        private Text? _speedLabel;
        private Text? _lapLabel;
        private int _laps;
        private bool _lapArmed = true;

        private new void Awake()
        {
            _body = GetComponent<Rigidbody>();
            _speedLabel = FindText("SpeedLabel");
            _lapLabel = FindText("LapLabel");
        }

        private new void Update()
        {
            float speed = _body != null ? _body.velocity.magnitude : 0f;
            if (_speedLabel != null)
            {
                _speedLabel.text = $"Speed {speed:F1} m/s";
            }

            if (_lapLabel != null)
            {
                _lapLabel.text = $"Lap {_laps}";
            }
        }

        private new void OnTriggerEnter(Collider other)
        {
            if (other == null || other.gameObject == null)
            {
                return;
            }

            if (other.gameObject.name != LapTriggerName || !_lapArmed)
            {
                return;
            }

            _lapArmed = false;
            _laps++;
            Debug.Log($"Lap {_laps} completed");
        }

        private new void OnTriggerExit(Collider other)
        {
            if (other == null || other.gameObject == null)
            {
                return;
            }

            if (other.gameObject.name == LapTriggerName)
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
