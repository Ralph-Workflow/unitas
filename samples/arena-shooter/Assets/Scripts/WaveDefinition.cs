using System.Collections.Generic;
using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The content of one wave: the enemy types it spawns, how many of each
    /// type it spawns and the delay that precedes every group.
    /// </summary>
    /// <remarks>
    /// The three lists run in step: the first entry of each list is the first
    /// spawn group. A wave asset holds plain values only, so the runtime
    /// loader can fill it without a scene reference.
    /// </remarks>
    public class WaveDefinition : ScriptableObject
    {
        /// <summary>The largest number of enemies one group may hold.</summary>
        public const int MaxGroupCount = 300;

        /// <summary>The name the HUD and the wave line show.</summary>
        public string displayName = "Wave";

        /// <summary>The number of the wave, counted from one.</summary>
        public int waveIndex = 1;

        /// <summary>The seconds the arena waits before the wave starts.</summary>
        public float startDelay = 3f;

        /// <summary>The enemy type of every spawn group.</summary>
        public List<string> enemyTypes = new List<string>();

        /// <summary>The number of enemies of every spawn group.</summary>
        public List<int> enemyCounts = new List<int>();

        /// <summary>The seconds that precede every spawn group.</summary>
        public List<float> enemyDelays = new List<float>();

        /// <summary>The number of spawn groups the wave holds.</summary>
        public int GroupCount
        {
            get { return enemyTypes.Count; }
        }

        /// <summary>The enemies the wave holds over all of its groups.</summary>
        public int TotalEnemyCount
        {
            get
            {
                int total = 0;
                for (int index = 0; index < enemyCounts.Count; index++)
                {
                    total += CountAt(index);
                }

                return total;
            }
        }

        /// <summary>The enemy type of one group.</summary>
        public string EnemyTypeAt(int index)
        {
            if (index < 0 || index >= enemyTypes.Count)
            {
                return string.Empty;
            }

            return enemyTypes[index];
        }

        /// <summary>The number of enemies of one group.</summary>
        public int CountAt(int index)
        {
            if (index < 0 || index >= enemyCounts.Count)
            {
                return 0;
            }

            return enemyCounts[index];
        }

        /// <summary>The delay that precedes one group.</summary>
        public float DelayAt(int index)
        {
            if (index < 0 || index >= enemyDelays.Count)
            {
                return 0f;
            }

            return enemyDelays[index];
        }

        /// <summary>
        /// Clamps the authored content: a group holds at least one and at most
        /// three hundred enemies, and no group starts before the wave does.
        /// </summary>
        public override void OnValidate()
        {
            if (startDelay < 0f)
            {
                startDelay = 0f;
            }

            if (waveIndex < 1)
            {
                waveIndex = 1;
            }

            for (int index = 0; index < enemyCounts.Count; index++)
            {
                int count = enemyCounts[index];
                if (count < 1)
                {
                    count = 1;
                }
                else if (count > MaxGroupCount)
                {
                    count = MaxGroupCount;
                }

                enemyCounts[index] = count;
            }

            for (int index = 0; index < enemyDelays.Count; index++)
            {
                if (enemyDelays[index] < 0f)
                {
                    enemyDelays[index] = 0f;
                }
            }
        }
    }
}
