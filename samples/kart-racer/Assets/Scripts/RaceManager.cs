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

        /// <summary>The laps a circuit race runs before the karts brake to a stop.</summary>
        public const int CircuitLaps = 1;

        // The lap marker of the circuit: it stands on the west straight, so a
        // kart crosses it once per lap. Two crossings close the lap, the
        // straight track's markers do not count on the circuit.
        private static readonly string[] CircuitGateSequence =
        {
            "CircuitLapTrigger",
            "CircuitLapTrigger",
        };

        private readonly List<string> _finishOrder = new List<string>();
        private readonly List<string> _grid = new List<string>();
        private readonly Dictionary<string, int> _gateProgress = new Dictionary<string, int>();
        private readonly Dictionary<string, int> _circuitLaps = new Dictionary<string, int>();
        private readonly Dictionary<string, float> _lapClock = new Dictionary<string, float>();
        private string _scenePath = string.Empty;
        private float _preRaceElapsed;
        private bool _raceStarted;
        private bool _startKeyDown;
        private bool _restartKeyDown;
        private bool _restartArmed;
        private bool _circuitArmed;
        private bool _circuitKeyDown;
        private bool _circuitResultLogged;

        /// <summary>True once the start key released the grid onto the track.</summary>
        public bool IsRacing
        {
            get { return _raceStarted; }
        }

        /// <summary>True when the grid drives the waypoint circuit.</summary>
        public bool CircuitArmed
        {
            get { return _circuitArmed; }
        }

        /// <summary>The circuit laps the kart completed.</summary>
        public int LapCount(string kartName)
        {
            return _circuitLaps.TryGetValue(kartName, out int laps) ? laps : 0;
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
            if (_circuitArmed)
            {
                // The circuit counts its own laps, the marker counter of the
                // straight track does not finish a circuit race.
                return;
            }

            FinishKart(kartName);
        }

        /// <summary>
        /// Counts the lap markers a kart crossed. A lap needs the start line,
        /// the two lap markers in order and the start line again, so a kart
        /// that runs the straight track never completes a circuit lap.
        /// </summary>
        public void ReportGate(string kartName, string gateName)
        {
            if (!_circuitArmed)
            {
                return;
            }

            if (!string.Equals(gateName, CircuitGateSequence[0], System.StringComparison.Ordinal))
            {
                // The straight track's markers do not count on the circuit.
                return;
            }

            int progress = _gateProgress.TryGetValue(kartName, out int reached) ? reached : 0;
            bool expected = progress < CircuitGateSequence.Length
                && string.Equals(gateName, CircuitGateSequence[progress], System.StringComparison.Ordinal);
            if (!expected)
            {
                // A marker out of order restarts the lap at the start line.
                progress = 0;
                if (!string.Equals(gateName, CircuitGateSequence[0], System.StringComparison.Ordinal))
                {
                    _gateProgress[kartName] = progress;
                    return;
                }
            }

            progress++;
            _gateProgress[kartName] = progress;
            if (progress < CircuitGateSequence.Length)
            {
                return;
            }

            _gateProgress[kartName] = 0;
            int laps = LapCount(kartName) + 1;
            _circuitLaps[kartName] = laps;
            float lapTime = _lapClock.TryGetValue(kartName, out float clock) ? clock : 0f;
            _lapClock[kartName] = 0f;
            Debug.Log($"Circuit lap {laps} completed in {lapTime:F1} s");

            if (laps >= CircuitLaps)
            {
                FinishKart(kartName);
            }
        }

        private void FinishKart(string kartName)
        {
            if (_finishOrder.Contains(kartName))
            {
                return;
            }

            _finishOrder.Add(kartName);
            Debug.Log($"Kart {kartName} finished the race");

            if (!_raceStarted || _grid.Count == 0)
            {
                return;
            }

            if (_circuitArmed)
            {
                // The circuit race ends with the kart that completed the lap:
                // the result reports the order the karts finished in.
                if (!_circuitResultLogged)
                {
                    _circuitResultLogged = true;
                    Debug.Log("Race results: " + FinishOrder());
                }

                return;
            }

            if (_finishOrder.Count < _grid.Count)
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

            bool circuitDown = Input.GetKey(KeyCode.C);
            if (circuitDown && !_circuitKeyDown)
            {
                ArmCircuit();
            }

            _circuitKeyDown = circuitDown;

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

            if (_circuitArmed)
            {
                for (int index = 0; index < _grid.Count; index++)
                {
                    string kartName = _grid[index];
                    _lapClock[kartName] = (_lapClock.TryGetValue(kartName, out float clock) ? clock : 0f) + Time.deltaTime;
                }
            }
        }

        /// <summary>Puts the grid on the waypoint circuit.</summary>
        private void ArmCircuit()
        {
            if (_circuitArmed)
            {
                return;
            }

            _circuitArmed = true;
            Debug.Log("Circuit armed: the grid drives the waypoint loop");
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
