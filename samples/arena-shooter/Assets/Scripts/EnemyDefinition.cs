using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The content of one enemy type: how many hit points it holds, how fast
    /// it moves, what it does when it reaches the drone and whether it keeps
    /// its distance and shoots.
    /// </summary>
    public class EnemyDefinition : ScriptableObject
    {
        /// <summary>The name the pool and the wave content use.</summary>
        public string displayName = "Swarmer";

        /// <summary>The hit points the enemy holds.</summary>
        public int hitPoints = 2;

        /// <summary>The metres per second the enemy moves.</summary>
        public float moveSpeed = 4f;

        /// <summary>The points the enemy scores when it dies.</summary>
        public int scoreValue = 10;

        /// <summary>The damage the enemy deals when it reaches the drone.</summary>
        public int contactDamage = 1;

        /// <summary>The metres the enemy keeps from the drone; zero closes in.</summary>
        public float keepDistance = 0f;

        /// <summary>The seconds between two shots; zero means the enemy never shoots.</summary>
        public float fireInterval = 0f;

        /// <summary>The shots one burst holds.</summary>
        public int projectileCount = 0;

        /// <summary>The metres per second an enemy shot travels.</summary>
        public float projectileSpeed = 12f;

        /// <summary>The radius of the enemy.</summary>
        public float radius = 0.5f;

        /// <summary>
        /// Clamps the authored content: an enemy holds at least one hit point
        /// and never shoots more than three hundred shots at once.
        /// </summary>
        public override void OnValidate()
        {
            if (hitPoints < 1)
            {
                hitPoints = 1;
            }

            if (moveSpeed < 0f)
            {
                moveSpeed = 0f;
            }

            if (scoreValue < 0)
            {
                scoreValue = 0;
            }

            if (contactDamage < 0)
            {
                contactDamage = 0;
            }

            if (keepDistance < 0f)
            {
                keepDistance = 0f;
            }

            if (fireInterval < 0f)
            {
                fireInterval = 0f;
            }

            if (projectileCount < 0)
            {
                projectileCount = 0;
            }

            if (projectileCount > 300)
            {
                projectileCount = 300;
            }

            if (projectileSpeed < 0f)
            {
                projectileSpeed = 0f;
            }

            if (radius < 0.05f)
            {
                radius = 0.05f;
            }
        }
    }
}
