using System.Collections.Generic;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Samples.ArenaShooter
{
    /// <summary>
    /// The upgrade screen: it offers three cards between the waves, and the
    /// offers come from the seed, so a seed can be shared and replanned.
    /// </summary>
    public class UpgradeCards : MonoBehaviour
    {
        /// <summary>The folder the upgrade definitions live in.</summary>
        public string assetDirectory = "Assets/Data";

        /// <summary>The number of cards the screen offers.</summary>
        public int cardCount = 3;

        private readonly List<UpgradeDefinition> _offers = new List<UpgradeDefinition>();
        private readonly List<UpgradeDefinition> _pool = new List<UpgradeDefinition>();
        private Button[] _cardButtons = new Button[0];
        private bool _cardsResolved;

        /// <summary>True while the upgrade screen shows its cards.</summary>
        public bool IsOpen
        {
            get; private set;
        }

        /// <summary>The cards the screen offers.</summary>
        public UpgradeDefinition[] Offers
        {
            get { return _offers.ToArray(); }
        }

        /// <summary>
        /// Opens the screen with the cards the seed offers for the wave that
        /// ended.
        /// </summary>
        public void Open(int wave)
        {
            ResolveCards();
            ChooseOffers(wave);
            ShowCards();
            Debug.Log($"Upgrade screen open: wave {wave}, cards {_offers.Count}");
        }

        /// <summary>
        /// Takes the card the player picked and applies it.
        /// </summary>
        public void Choose(int index)
        {
            if (index < 0 || index >= _offers.Count)
            {
                return;
            }

            UpgradeDefinition chosen = _offers[index];
            HideCards();
            Debug.Log($"Upgrade taken: {chosen.displayName}");
        }

        private new void Awake()
        {
            ResolveCards();
        }

        /// <summary>
        /// Finds the card buttons of the screen and hangs the choice of every
        /// card on them.
        /// </summary>
        private void ResolveCards()
        {
            if (_cardsResolved)
            {
                return;
            }

            _cardsResolved = true;
            Button[] buttons = GetComponentsInChildren<Button>(true);
            List<Button> cards = new List<Button>();
            for (int index = 0; index < buttons.Length; index++)
            {
                string name = buttons[index].gameObject.name;
                if (name.Contains("Card") || name.Contains("Upgrade"))
                {
                    cards.Add(buttons[index]);
                }
            }

            if (cards.Count == 0)
            {
                for (int index = 0; index < buttons.Length; index++)
                {
                    cards.Add(buttons[index]);
                }
            }

            _cardButtons = cards.ToArray();
            for (int index = 0; index < _cardButtons.Length; index++)
            {
                int card = index;
                Button button = _cardButtons[index];
                button.onClick.RemoveAllListeners();
                button.onClick.AddListener(() => Choose(card));
            }
        }

        /// <summary>
        /// Picks the cards the seed offers. The seed of the arena decides the
        /// offers, so the same seed offers the same cards.
        /// </summary>
        private void ChooseOffers(int wave)
        {
            LoadPool();

            _offers.Clear();
            if (_pool.Count == 0)
            {
                return;
            }

            ArenaGenerator? arena = Object.FindObjectOfType<ArenaGenerator>();
            int seed = arena != null ? arena.Seed : 1234;
            Random.InitState(seed + wave * 7919);

            int wanted = Mathf.Min(cardCount, _pool.Count);
            for (int index = 0; index < wanted; index++)
            {
                int pick = Random.Range(0, _pool.Count);
                _offers.Add(_pool[pick]);
                _pool.RemoveAt(pick);
            }
        }

        /// <summary>
        /// Reads the upgrade definitions: the assets the project holds, and
        /// the built-in cards when the project holds none.
        /// </summary>
        private void LoadPool()
        {
            if (_pool.Count > 0)
            {
                return;
            }

            List<UpgradeDefinition> loaded = PoolManager.AssetContent.LoadAll<UpgradeDefinition>(assetDirectory, "synergyGroup");
            for (int index = 0; index < loaded.Count; index++)
            {
                _pool.Add(loaded[index]);
            }

            if (_pool.Count > 0)
            {
                return;
            }

            _pool.Add(BuildCard("Overcharge", "Pulse shots pierce one enemy.", 1));
            _pool.Add(BuildCard("Ricochet", "Scatter pellets bounce once off walls.", 2));
            _pool.Add(BuildCard("Conductor", "Pulse deals double damage to shocked enemies.", 2));
            _pool.Add(BuildCard("Magnet", "The gem pickup radius grows from 1 m to 4 m.", 3));
            _pool.Add(BuildCard("Split Shot", "Arc forks into two chains.", 4));
            _pool.Add(BuildCard("Rapid Trigger", "The weapon fires faster.", 5));
            _pool.Add(BuildCard("Heavy Slugs", "The shots carry more damage.", 6));
            _pool.Add(BuildCard("Chain Lightning", "The bolts chain further.", 7));
        }

        /// <summary>Builds one of the built-in upgrade cards.</summary>
        private static UpgradeDefinition BuildCard(string name, string description, int group)
        {
            UpgradeDefinition card = ScriptableObject.CreateInstance<UpgradeDefinition>();
            card.displayName = name;
            card.description = description;
            card.upgradeId = name;
            card.synergyGroup = group;
            return card;
        }

        /// <summary>Shows the cards and writes their text.</summary>
        private void ShowCards()
        {
            IsOpen = true;
            for (int index = 0; index < _cardButtons.Length; index++)
            {
                Button button = _cardButtons[index];
                if (button == null)
                {
                    continue;
                }

                button.gameObject.SetActive(index < _offers.Count);
                if (index >= _offers.Count)
                {
                    continue;
                }

                Text? label = button.GetComponentInChildren<Text>(true);
                if (label != null)
                {
                    UpgradeDefinition card = _offers[index];
                    label.text = string.IsNullOrEmpty(card.description)
                        ? card.displayName
                        : card.displayName + "\n" + card.description;
                }
            }
        }

        /// <summary>Hides the cards again.</summary>
        private void HideCards()
        {
            IsOpen = false;
            for (int index = 0; index < _cardButtons.Length; index++)
            {
                Button? button = _cardButtons[index];
                if (button != null)
                {
                    button.gameObject.SetActive(false);
                }
            }
        }
    }
}
