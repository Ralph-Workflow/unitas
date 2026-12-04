using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The heads-up display of the run: the score, the kills, the multiplier,
    /// the wave and the lives the drone holds. The text follows the score
    /// state, so it changes on the frame a kill lands.
    /// </summary>
    public class HudController : MonoBehaviour
    {
        /// <summary>The name of the label that shows the score.</summary>
        public string scoreLabelName = "ScoreLabel";

        /// <summary>The name of the label that shows the kills.</summary>
        public string killsLabelName = "KillsLabel";

        /// <summary>The name of the label that shows the multiplier.</summary>
        public string multiplierLabelName = "MultiplierLabel";

        /// <summary>The name of the label that shows the wave.</summary>
        public string waveLabelName = "WaveLabel";

        /// <summary>The name of the label that shows the lives.</summary>
        public string livesLabelName = "LivesLabel";

        /// <summary>The name of the label that shows the results.</summary>
        public string resultsLabelName = "ResultsLabel";

        private ScoreState? _score;
        private WaveDirector? _waves;
        private Text? _scoreLabel;
        private Text? _killsLabel;
        private Text? _multiplierLabel;
        private Text? _waveLabel;
        private Text? _livesLabel;
        private Text? _resultsLabel;

        private new void Awake()
        {
            _scoreLabel = FindLabel(scoreLabelName);
            _killsLabel = FindLabel(killsLabelName);
            _multiplierLabel = FindLabel(multiplierLabelName);
            _waveLabel = FindLabel(waveLabelName);
            _livesLabel = FindLabel(livesLabelName);
            _resultsLabel = FindLabel(resultsLabelName);
        }

        /// <summary>
        /// Opens the results screen and reports the run it shows.
        /// </summary>
        public void OpenResults(int wave, int kills, int score, string medal)
        {
            Debug.Log($"Results screen open: wave {wave}, kills {kills}, score {score}, medal {medal}");

            if (_resultsLabel == null)
            {
                _resultsLabel = FindLabel(resultsLabelName);
            }

            if (_resultsLabel != null)
            {
                _resultsLabel.text = $"Wave {wave}  Kills {kills}  Score {score}  Medal {medal}";
            }
        }

        private new void Update()
        {
            if (_score == null)
            {
                _score = Object.FindObjectOfType<ScoreState>();
            }

            if (_waves == null)
            {
                _waves = Object.FindObjectOfType<WaveDirector>();
            }

            if (_score == null)
            {
                return;
            }

            if (_scoreLabel != null)
            {
                _scoreLabel.text = $"Score {_score.Score}";
            }

            if (_killsLabel != null)
            {
                _killsLabel.text = $"Kills {_score.Kills}";
            }

            if (_multiplierLabel != null)
            {
                _multiplierLabel.text = $"Multiplier x{_score.Multiplier}";
            }

            if (_waveLabel != null)
            {
                _waveLabel.text = $"Wave {(_waves != null ? _waves.CurrentWave : _score.Wave)}";
            }

            if (_livesLabel != null)
            {
                _livesLabel.text = $"Lives {_score.Lives}";
            }
        }

        /// <summary>Finds a label of the heads-up display by its name.</summary>
        private static Text? FindLabel(string name)
        {
            GameObject? owner = GameObject.Find(name);
            return owner != null ? owner.GetComponent<Text>() : null;
        }
    }
}
