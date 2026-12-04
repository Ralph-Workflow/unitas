using System.Globalization;
using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The state of the run: the score, the kills, the kill multiplier, the
    /// lives the drone holds and the wave the run reached.
    /// </summary>
    /// <remarks>
    /// The score is whole points only. A kill scores ten points times the
    /// multiplier the chain holds, and the chain rises one step for every
    /// kill that lands within a second and a half of the previous one. The
    /// drone taking damage breaks the chain.
    /// </remarks>
    public class ScoreState : MonoBehaviour
    {
        /// <summary>The points one kill scores before the multiplier.</summary>
        public const int BaseKillScore = 10;

        /// <summary>The largest multiplier the chain reaches.</summary>
        public const int MaxMultiplier = 8;

        /// <summary>The seconds two kills may lie apart to keep the chain.</summary>
        public const float ComboWindowSeconds = 1.5f;

        /// <summary>The number of lives the drone starts with.</summary>
        public const int StartLives = 3;

        /// <summary>The hull points one life holds.</summary>
        public const int HullPerLife = 5;

        /// <summary>The points the overdrive meter holds when it is full.</summary>
        public const int OverdriveMax = 100;

        /// <summary>The wave that earns the bronze medal.</summary>
        public const int BronzeMedalWave = 5;

        /// <summary>The wave that earns the silver medal.</summary>
        public const int SilverMedalWave = 10;

        /// <summary>The seconds between two god mode reports.</summary>
        private const float GodModeReportInterval = 1f;

        private int _score;
        private int _kills;
        private int _multiplier = 1;
        private int _bestMultiplier = 1;
        private int _waveScore;
        private int _waveKills;
        private int _lives = StartLives;
        private int _hull = HullPerLife;
        private int _wave = 1;
        private bool _godMode;
        private int _damageTaken;
        private int _overdrive;
        private bool _hasKill;
        private float _lastKillTime = -100f;
        private int _lastKillEnemy = -1;
        private float _nextGodModeReport;
        private HudController? _hud;

        /// <summary>The points the run scored.</summary>
        public int Score
        {
            get { return _score; }
        }

        /// <summary>The enemies the run killed.</summary>
        public int Kills
        {
            get { return _kills; }
        }

        /// <summary>The multiplier the chain holds.</summary>
        public int Multiplier
        {
            get { return _multiplier; }
        }

        /// <summary>The largest multiplier the run held.</summary>
        public int BestMultiplier
        {
            get { return _bestMultiplier; }
        }

        /// <summary>The points the current wave scored.</summary>
        public int WaveScore
        {
            get { return _waveScore; }
        }

        /// <summary>The enemies the current wave killed.</summary>
        public int WaveKills
        {
            get { return _waveKills; }
        }

        /// <summary>The lives the drone holds.</summary>
        public int Lives
        {
            get { return _lives; }
        }

        /// <summary>The hull points the current life holds.</summary>
        public int Hull
        {
            get { return _hull; }
        }

        /// <summary>The wave the run reached.</summary>
        public int Wave
        {
            get { return _wave; }
        }

        /// <summary>True while the drone takes no damage.</summary>
        public bool GodMode
        {
            get { return _godMode; }
        }

        /// <summary>The damage the drone took since the run started.</summary>
        public int DamageTaken
        {
            get { return _damageTaken; }
        }

        /// <summary>The points the overdrive meter holds.</summary>
        public int Overdrive
        {
            get { return _overdrive; }
        }

        /// <summary>True once the run ended.</summary>
        public bool RunOver
        {
            get; private set;
        }

        /// <summary>
        /// Scores one kill. The enemy id keeps a second death of the same
        /// enemy from scoring twice.
        /// </summary>
        public void RegisterKill(int enemyId, int basePoints)
        {
            if (RunOver)
            {
                return;
            }

            if (_hasKill && _lastKillEnemy == enemyId)
            {
                Debug.Log("Enemy killed twice");
                return;
            }

            float now = Time.time;
            if (!_hasKill)
            {
                _multiplier = 1;
            }
            else if (now - _lastKillTime <= ComboWindowSeconds && _multiplier < MaxMultiplier)
            {
                _multiplier++;
            }

            _hasKill = true;
            _lastKillTime = now;
            _lastKillEnemy = enemyId;

            _kills++;
            _waveKills++;
            int points = basePoints > 0 ? basePoints : BaseKillScore;
            int gained = points * _multiplier;
            _score += gained;
            _waveScore += gained;
            if (_multiplier > _bestMultiplier)
            {
                _bestMultiplier = _multiplier;
            }

            Debug.Log($"Enemy killed: kills {_kills}, score {_score}, multiplier x{_multiplier}");
        }

        /// <summary>
        /// Books the damage the drone took. The damage breaks the kill chain,
        /// and the last hull point of the last life ends the run.
        /// </summary>
        public void RegisterDamage(int amount)
        {
            if (RunOver || amount <= 0)
            {
                return;
            }

            if (_godMode)
            {
                return;
            }

            _damageTaken += amount;
            _multiplier = 1;
            _hull -= amount;
            if (_hull > 0)
            {
                return;
            }

            _hull = 0;
            _lives--;
            if (_lives > 0)
            {
                _hull = HullPerLife;
                return;
            }

            _lives = 0;
            EndRun();
        }

        /// <summary>
        /// Ends the run with the drone destroyed: the last life is gone and
        /// the results screen opens.
        /// </summary>
        public void DestroyDrone()
        {
            if (RunOver)
            {
                return;
            }

            _lives = 0;
            _hull = 0;
            Debug.Log($"Drone destroyed: lives {_lives}");
            EndRun();
        }

        /// <summary>Turns god mode on or off.</summary>
        public void SetGodMode(bool enabled)
        {
            _godMode = enabled;
            _nextGodModeReport = Time.unscaledTime + GodModeReportInterval;
            Debug.Log(enabled ? "God mode on" : "God mode off");
        }

        /// <summary>
        /// Fills the overdrive meter of the run, so the player can use the
        /// overdrive without waiting for it.
        /// </summary>
        public void FillOverdrive()
        {
            _overdrive = OverdriveMax;
            Debug.Log($"Overdrive meter filled: {_overdrive}");
        }

        /// <summary>Sets the wave the run reached and starts its score over.</summary>
        public void BeginWave(int wave)
        {
            _wave = wave > 0 ? wave : 1;
            _waveScore = 0;
            _waveKills = 0;
        }

        /// <summary>
        /// Starts the run over: the score, the kills, the chain and the lives
        /// go back to their first values, and the seed stays.
        /// </summary>
        public void ResetRun()
        {
            _score = 0;
            _kills = 0;
            _multiplier = 1;
            _bestMultiplier = 1;
            _waveScore = 0;
            _waveKills = 0;
            _lives = StartLives;
            _hull = HullPerLife;
            _wave = 1;
            _damageTaken = 0;
            _hasKill = false;
            _lastKillEnemy = -1;
            _lastKillTime = -100f;
            RunOver = false;
        }

        /// <summary>Reports the run the way the results screen shows it.</summary>
        public void ReportSummary()
        {
            Debug.Log($"Run summary: score {_score}, kills {_kills}, best multiplier x{_bestMultiplier}");
        }

        private new void Update()
        {
            if (!_godMode || RunOver)
            {
                return;
            }

            if (Time.unscaledTime < _nextGodModeReport)
            {
                return;
            }

            _nextGodModeReport = Time.unscaledTime + GodModeReportInterval;
            Debug.Log($"God mode: damage taken {_damageTaken}");
        }

        private void EndRun()
        {
            RunOver = true;
            ReportSummary();

            if (_hud == null)
            {
                _hud = Object.FindObjectOfType<HudController>();
            }

            if (_hud == null)
            {
                return;
            }

            _hud.OpenResults(_wave, _kills, _score, Medal());
        }

        /// <summary>
        /// The medal the run earned: bronze for reaching the fifth wave,
        /// silver for clearing the tenth and gold for clearing it without
        /// losing a life.
        /// </summary>
        private string Medal()
        {
            if (_wave < BronzeMedalWave)
            {
                return "none";
            }

            if (_lives > 0)
            {
                return "gold";
            }

            return "silver";
        }
    }
}
