using System;
using System.Collections.Generic;

namespace UnityEngine.Rendering
{
    /// <summary>The state of the sorting group a SortingGroup declares.</summary>
    public sealed class SortingGroupState
    {
        public SortingGroupState(int sortingLayerId, int sortingOrder, bool enabled)
        {
            SortingLayerId = sortingLayerId;
            SortingOrder = sortingOrder;
            Enabled = enabled;
        }

        public int SortingLayerId { get; }

        public int SortingOrder { get; }

        public bool Enabled { get; }
    }

    /// <summary>The native sorting group a managed SortingGroup reads and writes.</summary>
    public interface ISortingGroupProvider
    {
        bool TrySetSortingGroup(ulong entity, int sortingLayerId, int sortingOrder, bool enabled);

        bool TryClearSortingGroup(ulong entity);

        bool TryGetSortingGroupState(ulong entity, out SortingGroupState state);
    }

    /// <summary>
    /// Sorts the renderers on its own GameObject and its descendants as one
    /// unit: they draw at the group's sorting layer and order instead of their
    /// own, and nested groups resolve to the nearest ancestor group.
    /// </summary>
    public sealed class SortingGroup : MonoBehaviour
    {
        private static ISortingGroupProvider? s_provider;
        private static Func<ISortingGroupProvider?>? s_defaultProviderFactory;

        // The project's sorting layer table, name to unique id. The runtime
        // exposes no project-settings table, so the bridge publishes it here;
        // the built-in table holds the default layer only.
        private static readonly Dictionary<string, int> s_sortingLayerIds =
            new Dictionary<string, int>(StringComparer.Ordinal);

        private string _sortingLayerName = "Default";
        private int _sortingLayerId;
        private int _sortingOrder;

        static SortingGroup()
        {
            s_sortingLayerIds["Default"] = 0;
        }

        /// <summary>The native sorting group the managed component reads and writes. Assigning takes precedence over the registered factory.</summary>
        public static ISortingGroupProvider? Provider
        {
            get => s_provider ?? s_defaultProviderFactory?.Invoke();
            set => s_provider = value;
        }

        /// <summary>
        /// Registers the provider factory the bridge installs at startup. A
        /// direct <c>Provider</c> assignment still takes precedence.
        /// </summary>
        public static void RegisterDefaultProviderFactory(Func<ISortingGroupProvider?>? factory)
        {
            s_defaultProviderFactory = factory;
        }

        /// <summary>
        /// Publishes a sorting layer name and its id into the bridge's layer
        /// table. The table starts with the default layer, "Default" -> 0.
        /// </summary>
        public static void RegisterSortingLayer(string name, int id)
        {
            if (string.IsNullOrEmpty(name))
            {
                return;
            }

            lock (s_sortingLayerIds)
            {
                s_sortingLayerIds[name] = id;
            }
        }

        /// <summary>Resolves a sorting layer name to its id. False when the name is not in the table.</summary>
        public static bool TryResolveSortingLayerId(string name, out int id)
        {
            lock (s_sortingLayerIds)
            {
                return s_sortingLayerIds.TryGetValue(name, out id);
            }
        }

        /// <summary>
        /// The name of the sorting layer the group draws in. Setting the name
        /// resolves it through the bridge's layer table and pushes the
        /// resolved id; a name the table does not hold keeps the current id.
        /// </summary>
        public string sortingLayerName
        {
            get => _sortingLayerName;
            set
            {
                string name = value ?? string.Empty;
                _sortingLayerName = name;
                if (!TryResolveSortingLayerId(name, out int id))
                {
                    return;
                }

                _sortingLayerId = id;
                Push();
            }
        }

        /// <summary>The sorting layer the group draws the renderers under it in.</summary>
        public int sortingLayerID
        {
            get => ReadState()?.SortingLayerId ?? _sortingLayerId;
            set
            {
                _sortingLayerId = value;
                Push();
            }
        }

        /// <summary>The order the group draws the renderers under it in its sorting layer.</summary>
        public int sortingOrder
        {
            get => ReadState()?.SortingOrder ?? _sortingOrder;
            set
            {
                _sortingOrder = value;
                Push();
            }
        }

        internal override void OnEnabledChanged(bool isEnabled)
        {
            Push();
        }

        public override void OnEnable()
        {
            base.OnEnable();

            Push();
        }

        public override void OnDisable()
        {
            System.Console.WriteLine("SGDIAG OnDisable id=" + GetInstanceID().ToString(System.Globalization.CultureInfo.InvariantCulture) + " owner=" + (OwnerOrNull != null ? OwnerOrNull!.GetInstanceID().ToString(System.Globalization.CultureInfo.InvariantCulture) : "null"));
            base.OnDisable();
            Push();
        }

        public override void OnDestroy()
        {
            // Destruction marks the owner destroyed before this runs, and Unity's
            // null comparison reports a destroyed object as null, so the owner is
            // tested by reference to keep its entity id reachable for the clear.
            GameObject? owner = OwnerOrNull;
            ISortingGroupProvider? provider = Provider;
            ulong entity = 0UL;
            if (!ReferenceEquals(owner, null) && provider != null)
            {
                entity = owner!.NativeEntityId;
            }

            if (entity != 0UL)
            {
                provider?.TryClearSortingGroup(entity);
            }

            base.OnDestroy();
        }

        private void Push()
        {
            if (TryNativeEntity(out ulong entity))
            {
                // The native group follows the effective active state, so a
                // disabled component or an inactive GameObject clears it.
                Provider?.TrySetSortingGroup(entity, _sortingLayerId, _sortingOrder, isActiveAndEnabled);
            }
        }

        private SortingGroupState? ReadState()
        {
            ISortingGroupProvider? provider = Provider;
            if (provider == null || !TryNativeEntity(out ulong entity))
            {
                return null;
            }

            return provider.TryGetSortingGroupState(entity, out SortingGroupState state)
                ? state
                : null;
        }

        private bool TryNativeEntity(out ulong entity)
        {
            entity = 0;
            if (Provider == null)
            {
                return false;
            }

            GameObject? owner = gameObject;
            if (owner == null || owner.IsDestroyed)
            {
                return false;
            }

            entity = owner.NativeEntityId;
            return entity != 0;
        }
    }
}
