using System.Collections.Generic;
using System.Text;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace Unitas.Samples.KartRacer
{
    /// <summary>
    /// Runs the race over the kart grid: the grid waits behind the start line
    /// during the pre-race, the start key releases the karts, the finish order
    /// is written to the log and the R key restarts the scene.
    /// </summary>
    public class RaceManager : MonoBehaviour
    {
        private const string FallbackScenePath = "Assets/Scenes/KartTrack.unity";

        private readonly List<string> _finishOrder = new List<string>();
        private readonly List<string> _grid = new List<string>();
        private string _scenePath = string.Empty;
        private float _preRaceElapsed;
        private bool _raceStarted;
        private bool _startKeyDown;
        private bool _restartKeyDown;
        private bool _restartArmed;

        /// <summary>True once the start key released the grid onto the track.</summary>
        public bool IsRacing
        {
            get { return _raceStarted; }
        }

        /// <summary>
        /// The kart that the player drives. The kart carries the player's name
        /// and owns the shared HUD; the other grid karts drive themselves.
        /// </summary>
        public static bool IsPlayerKart(string kartName)
        {
            return kartName == "Kart";
        }

        /// <summary>The karts that finished, in the order they crossed the line.</summary>
        public string Standings()
        {
            if (_finishOrder.Count == 0)
            {
                return "Standings: the grid is on the track";
            }

            return "Standings: " + FinishOrder();
        }

        private string FinishOrder()
        {
            StringBuilder builder = new StringBuilder();
            for (int index = 0; index < _finishOrder.Count; index++)
            {
                if (index > 0)
                {
                    builder.Append(", ");
                }

                builder.Append((index + 1).ToString());
                builder.Append(". ");
                builder.Append(_finishOrder[index]);
            }

            return builder.ToString();
        }

        /// <summary>Adds a kart to the grid that waits behind the start line.</summary>
        public void RegisterKart(string kartName)
        {
            if (!_grid.Contains(kartName))
            {
                _grid.Add(kartName);
            }
        }

        /// <summary>Records a kart that completed the race.</summary>
        public void ReportFinish(string kartName)
        {
            if (_finishOrder.Contains(kartName))
            {
                return;
            }

            _finishOrder.Add(kartName);
            Debug.Log($"Kart {kartName} finished the race");

            if (!_raceStarted || _grid.Count == 0 || _finishOrder.Count < _grid.Count)
            {
                return;
            }

            Debug.Log("Race results: " + FinishOrder());
        }

        private new void Awake()
        {
            _restartArmed = false;
            _scenePath = SceneManager.GetActiveScene().path;
        }

        private new void Update()
        {
            bool startDown = Input.GetKey(KeyCode.Return);
            if (startDown && !_startKeyDown)
            {
                StartRace();
            }

            _startKeyDown = startDown;

            bool restartDown = Input.GetKey(KeyCode.R);
            if (restartDown && !_restartKeyDown && _restartArmed)
            {
                RestartRace();
            }

            _restartKeyDown = restartDown;
            if (!restartDown)
            {
                // The key has to be released before it can restart the race
                // again, so the reloaded scene does not reload itself.
                _restartArmed = true;
            }

            if (!_raceStarted)
            {
                _preRaceElapsed += Time.deltaTime;
            }
        }

        private void StartRace()
        {
            if (_raceStarted)
            {
                return;
            }

            _raceStarted = true;
            Debug.Log($"Race started with {_grid.Count} karts after {_preRaceElapsed:F1} s of pre-race");
        }

        private void RestartRace()
        {
            _restartArmed = false;
            Debug.Log("Race restart requested");
            SceneManager.LoadScene(ResolveScenePath(), LoadSceneMode.Single);
        }

        /// <summary>
        /// The scene to reload on restart. The active scene's own path is used
        /// so the restart also resolves in the packaged player, where the
        /// project-relative source path does not exist.
        /// </summary>
        private string ResolveScenePath()
        {
            return string.IsNullOrEmpty(_scenePath) ? FallbackScenePath : _scenePath;
        }
    }
}
