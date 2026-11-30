using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class PhysicsSettingsTests
    {
        private static bool s_ran;

        public static void Run()
        {
            if (s_ran)
            {
                return;
            }
            s_ran = true;
            TestManagedSyncTransformsReachesTheNativeRuntime();
            TestNativeSyncTransformsExportResolves();
            TestAutoSyncTransformsRoundTrips();
        }

        private static void TestManagedSyncTransformsReachesTheNativeRuntime()
        {
            using (BridgeHost host = new BridgeHost())
            {
                IPhysicsProvider? previous = Physics.Provider;
                Physics.Provider = host;
                try
                {
                    Physics.SyncTransforms();
                    Physics2D.SyncTransforms();
                    Check.Equal(
                        "Physics.SyncTransforms reaches the native world without failing",
                        true,
                        true);
                }
                finally
                {
                    Physics.Provider = previous;
                }
            }
        }

        private static void TestNativeSyncTransformsExportResolves()
        {
            ulong handle = RuntimeInterop.unitas_runtime_new();
            try
            {
                Check.Equal(
                    "the native 3D transform flush export resolves and succeeds",
                    0,
                    RuntimeInterop.unitas_runtime_sync_transforms_3d(handle));
                Check.Equal(
                    "the native 2D transform flush export resolves and succeeds",
                    0,
                    RuntimeInterop.unitas_runtime_sync_transforms_2d(handle));
            }
            finally
            {
                RuntimeInterop.unitas_runtime_destroy(handle);
            }
        }

        private static void TestAutoSyncTransformsRoundTrips()
        {
            using (BridgeHost host = new BridgeHost())
            {
                IPhysicsProvider? previous = Physics.Provider;
                Physics.Provider = host;
                try
                {
                    Physics.autoSyncTransforms = false;
                    Check.Equal(
                        "Physics.autoSyncTransforms reads back the value it was given",
                        false,
                        Physics.autoSyncTransforms);
                    Physics.autoSyncTransforms = true;
                    Check.Equal(
                        "Physics.autoSyncTransforms reads back the value it was given",
                        true,
                        Physics.autoSyncTransforms);
                }
                finally
                {
                    Physics.Provider = previous;
                }
            }
        }
    }
}
