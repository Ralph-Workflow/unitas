using System;
using UnityEngine;
using UnityEngine.Rendering;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// Managed-side SortingGroup behavior: factory-based provider resolution,
    /// field round trips with and without a provider, and lifecycle clearing.
    /// The native sort behavior itself is proven by the runtime's
    /// runtime_sorting_group_tests.
    /// </summary>
    public static class SortingGroupTests
    {
        public static void Run()
        {
            TestProviderResolutionOrder();
            TestFieldRoundTripWithoutProvider();
            TestLifecycleWithRecordingProvider();
        }

        private static void TestProviderResolutionOrder()
        {
            Func<ISortingGroupProvider?>? savedFactory = null;
            ISortingGroupProvider? savedProvider = null;
            try
            {
                RecordingProvider direct = new RecordingProvider();
                SortingGroup.Provider = direct;
                Check.That(
                    "SortingGroup prefers a direct provider assignment over the factory",
                    ReferenceEquals(SortingGroup.Provider, direct));

                RecordingProvider fallback = new RecordingProvider();
                SortingGroup.RegisterDefaultProviderFactory(() => fallback);
                Check.That(
                    "SortingGroup still prefers a direct provider assignment after a factory registers",
                    ReferenceEquals(SortingGroup.Provider, direct));

                SortingGroup.Provider = null;
                Check.That(
                    "SortingGroup falls back to the registered factory when no provider is assigned",
                    ReferenceEquals(SortingGroup.Provider, fallback));

                SortingGroup.RegisterDefaultProviderFactory(null);
                Check.That(
                    "SortingGroup provider is null with no assignment and no factory",
                    SortingGroup.Provider == null);
            }
            finally
            {
                SortingGroup.Provider = savedProvider;
                SortingGroup.RegisterDefaultProviderFactory(savedFactory);
            }
        }

        private static void TestFieldRoundTripWithoutProvider()
        {
            ISortingGroupProvider? savedProvider = SortingGroup.Provider;
            SortingGroup.Provider = null;
            try
            {
                GameObject owner = new GameObject("SortingGroupDefaults");
                SortingGroup group = owner.AddComponent<SortingGroup>();
                Check.Equal(
                    "SortingGroup defaults to the Default sorting layer name",
                    "Default",
                    group.sortingLayerName);
                Check.Equal("SortingGroup defaults to sorting layer id 0", 0, group.sortingLayerID);
                Check.Equal("SortingGroup defaults to sorting order 0", 0, group.sortingOrder);

                group.sortingLayerName = "Characters";
                group.sortingLayerID = 3;
                group.sortingOrder = -5;
                Check.Equal(
                    "SortingGroup caches a sorting layer id set without a provider",
                    3,
                    group.sortingLayerID);
                Check.Equal(
                    "SortingGroup caches a sorting order set without a provider",
                    -5,
                    group.sortingOrder);
                Check.Equal(
                    "SortingGroup keeps the sorting layer name it was given",
                    "Characters",
                    group.sortingLayerName);
            }
            finally
            {
                SortingGroup.Provider = savedProvider;
            }
        }

        private static void TestLifecycleWithRecordingProvider()
        {
            ISortingGroupProvider? savedProvider = SortingGroup.Provider;
            RecordingProvider provider = new RecordingProvider();
            SortingGroup.Provider = provider;
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    GameObject owner = new GameObject("SortingGroupLifecycle");
                    SortingGroup group = owner.AddComponent<SortingGroup>();
                    group.sortingLayerID = 2;
                    group.sortingOrder = 7;

                    owner.SetActive(false);
                    owner.SetActive(true);
                    ulong entity = owner.NativeEntityId;
                    UnityEngine.Object.Destroy(owner);
                    host.Tick(0.02);

                    Check.That(
                        "SortingGroup pushes its layer and order to the provider",
                        provider.LastSet != null
                            && provider.LastSet.Value.entity == entity
                            && provider.LastSet.Value.layer == 2
                            && provider.LastSet.Value.order == 7);
                    Check.That(
                        "SortingGroup clears its native state on destroy",
                        provider.LastClearedEntity == entity && entity != 0UL && provider.LastSet != null);
                }
            }
            finally
            {
                SortingGroup.Provider = savedProvider;
            }
        }

        private sealed class RecordingProvider : ISortingGroupProvider
        {
            public (ulong entity, int layer, int order)? LastSet { get; private set; }

            public ulong LastClearedEntity { get; private set; }

            public bool TrySetSortingGroup(ulong entity, int sortingLayerId, int sortingOrder, bool enabled)
            {
                LastSet = (entity, sortingLayerId, sortingOrder);
                return true;
            }

            public bool TryClearSortingGroup(ulong entity)
            {
                LastClearedEntity = entity;
                return true;
            }

            public bool TryGetSortingGroupState(ulong entity, out SortingGroupState state)
            {
                state = new SortingGroupState(0, 0, false);
                return false;
            }
        }
    }
}
