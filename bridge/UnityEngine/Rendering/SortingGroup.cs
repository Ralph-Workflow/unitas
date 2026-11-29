using System;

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

        private string _sortingLayerName = "Default";
        private int _sortingLayerId;
        private int _sortingOrder;

        /// <summary>
        /// The name of the sorting layer the group draws in. The name is kept
        /// for script compatibility; the sort itself keys off sortingLayerID.
        /// </summary>
        public string sortingLayerName
        {
            get => _sortingLayerName;
            set => _sortingLayerName = value ?? string.Empty;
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
            // Destruction marks the owner destroyed before this runs, so the
            // entity is read through the component before any teardown, and
            // the native group is cleared before the script message dispatch.
            GameObject? owner = OwnerOrNull;
            System.Console.WriteLine("SGDIAG OnDestroy id=" + GetInstanceID().ToString(System.Globalization.CultureInfo.InvariantCulture) + " owner=" + (owner != null ? owner.GetInstanceID().ToString(System.Globalization.CultureInfo.InvariantCulture) : "null") + " destroyedFlag=" + IsDestroyed + " unassigned=" + IsUnassignedReference + " stack=" + new System.Diagnostics.StackTrace(1, true).ToString().Replace("\n", " | ", System.StringComparison.Ordinal));
            ulong entity = owner != null && Provider != null ? owner.NativeEntityId : 0;
            if (entity != 0)
            {
                Provider?.TryClearSortingGroup(entity);
            }
            base.OnDestroy();
        }

        private void Push()
        {
            if (TryNativeEntity(out ulong entity))
            {
                System.Console.WriteLine("SGDIAG Push id=" + GetInstanceID().ToString(System.Globalization.CultureInfo.InvariantCulture) + " owner=" + gameObject.GetInstanceID().ToString(System.Globalization.CultureInfo.InvariantCulture));
                Provider?.TrySetSortingGroup(entity, _sortingLayerId, _sortingOrder, enabled);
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
