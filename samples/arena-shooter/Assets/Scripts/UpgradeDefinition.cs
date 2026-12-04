using UnityEngine;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The content of one upgrade card: the name the card shows, the text it
    /// carries and the group it belongs to, so two cards that name each other
    /// can be marked as a synergy.
    /// </summary>
    public class UpgradeDefinition : ScriptableObject
    {
        /// <summary>The name the card shows.</summary>
        public string displayName = "Overcharge";

        /// <summary>The text the card carries.</summary>
        public string description = string.Empty;

        /// <summary>The stable name the game reads the card by.</summary>
        public string upgradeId = string.Empty;

        /// <summary>
        /// The group the card belongs to. Two cards of the same group that
        /// name each other form a synergy.
        /// </summary>
        public int synergyGroup = 0;

        /// <summary>
        /// Clamps the authored content: a card has a name, and it belongs to
        /// one group.
        /// </summary>
        public override void OnValidate()
        {
            if (string.IsNullOrEmpty(displayName))
            {
                displayName = "Upgrade";
            }

            if (string.IsNullOrEmpty(upgradeId))
            {
                upgradeId = displayName;
            }

            if (synergyGroup < 0)
            {
                synergyGroup = 0;
            }
        }
    }
}
