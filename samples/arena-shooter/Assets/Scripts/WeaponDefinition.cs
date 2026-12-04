using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The content of one weapon: how fast it fires, how fast its shots fly,
    /// how much damage they carry and how long they live.
    /// </summary>
    public class WeaponDefinition : ScriptableObject
    {
        /// <summary>The name the HUD and the upgrade cards show.</summary>
        public string displayName = "Pulse";

        /// <summary>The shots the weapon fires every second.</summary>
        public float fireRate = 12f;

        /// <summary>The metres per second a shot travels.</summary>
        public float projectileSpeed = 40f;

        /// <summary>The damage one shot carries.</summary>
        public int damage = 1;

        /// <summary>The seconds a shot lives before it leaves the arena.</summary>
        public float projectileLifetime = 2f;

        /// <summary>The radius of the sphere cast that finds the hits.</summary>
        public float hitRadius = 0.35f;

        /// <summary>The pellets one burst holds.</summary>
        public int pellets = 1;

        /// <summary>The degrees the pellets of one burst spread over.</summary>
        public float spreadDegrees = 0f;

        /// <summary>
        /// Clamps the authored content: a weapon fires at least once a second
        /// and its shots carry at least one damage.
        /// </summary>
        public override void OnValidate()
        {
            if (fireRate < 0.1f)
            {
                fireRate = 0.1f;
            }

            if (projectileSpeed < 0.1f)
            {
                projectileSpeed = 0.1f;
            }

            if (damage < 1)
            {
                damage = 1;
            }

            if (projectileLifetime < 0.05f)
            {
                projectileLifetime = 0.05f;
            }

            if (hitRadius < 0.01f)
            {
                hitRadius = 0.01f;
            }

            if (pellets < 1)
            {
                pellets = 1;
            }

            if (spreadDegrees < 0f)
            {
                spreadDegrees = 0f;
            }
        }
    }
}
