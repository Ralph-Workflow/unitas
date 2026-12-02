using System.IO;
using Unitas.Bridge;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace Unitas.Bridge.Tests
{
    public static class SceneParentReloadTests
    {
        private const string PoisonFixture = "bridge/Unitas.Bridge.Tests/Fixtures/scene_parent_poison_scaled_floor.unity";
        private const string RootsFixture = "bridge/Unitas.Bridge.Tests/Fixtures/scene_parent_roots_scaled_floor.unity";

        public static void Run()
        {
            SingleLoadClearsStaleScaledParentLinks();
            UpdateInitiatedLoadSceneReplacesSceneAndInvalidatesOldObjects();
        }

        private static void SingleLoadClearsStaleScaledParentLinks()
        {
            string poisonPath = ResolveFixture(PoisonFixture);
            string rootsPath = ResolveFixture(RootsFixture);
            Check.That("poison parent fixture exists", File.Exists(poisonPath));
            Check.That("root sibling fixture exists", File.Exists(rootsPath));

            using (BridgeHost host = new BridgeHost())
            {
                host.LoadScene(poisonPath, LoadSceneMode.Single);
                host.Tick(0.016);
                host.Tick(0.016);

                GameObject? poisoned = GameObject.Find("RotatingPlatform");
                Check.That("poison load creates RotatingPlatform", poisoned != null);
                if (poisoned != null)
                {
                    Check.That(
                        "poison load parents RotatingPlatform under BumperFloor",
                        poisoned.transform.parent != null
                            && poisoned.transform.parent.gameObject.name == "BumperFloor");
                    Check.Equal("poison load world x", -70f, poisoned.transform.position.x);
                }

                host.LoadScene(rootsPath, LoadSceneMode.Single);
                host.Tick(0.016);
                host.Tick(0.016);

                GameObject? platform = GameObject.Find("RotatingPlatform");
                Check.That("reload creates RotatingPlatform", platform != null);
                if (platform == null)
                {
                    return;
                }

                Check.That(
                    "single reload leaves RotatingPlatform unparented",
                    platform.transform.parent == null);
                Check.Equal("single reload keeps authored world x", -10f, platform.transform.position.x);
                Check.Equal("single reload keeps authored world y", 0.25f, platform.transform.position.y);
                Check.That(
                    "single reload must not keep the scaled-floor world x",
                    System.Math.Abs(platform.transform.position.x - (-70f)) > 1f);
            }
        }

        private sealed class LoadSceneOnUpdateScript : MonoBehaviour
        {
            public string TargetSceneName = string.Empty;
            public int UpdateCount;

            public override void Update()
            {
                UpdateCount++;
                if (UpdateCount == 1 && !string.IsNullOrEmpty(TargetSceneName))
                {
                    SceneManager.LoadScene(TargetSceneName, LoadSceneMode.Single);
                }
            }
        }

        private static void UpdateInitiatedLoadSceneReplacesSceneAndInvalidatesOldObjects()
        {
            string poisonPath = ResolveFixture(PoisonFixture);
            string rootsPath = ResolveFixture(RootsFixture);
            string targetName = Path.GetFileNameWithoutExtension(rootsPath);

            using (BridgeHost host = new BridgeHost())
            {
                host.Provider = new FakeSceneProvider(poisonPath, rootsPath);
                host.LoadScene(poisonPath, LoadSceneMode.Single);

                GameObject? oldObj = GameObject.Find("RotatingPlatform");
                Check.That("initial scene has RotatingPlatform", oldObj != null);

                GameObject driver = new GameObject("SceneLoadDriver");
                LoadSceneOnUpdateScript script = driver.AddComponent<LoadSceneOnUpdateScript>();
                script.TargetSceneName = targetName;

                host.Tick(0.016);
                host.Tick(0.016);

                Check.Equal("Update ran once before scene replacement", 1, script.UpdateCount);
                Check.Equal(
                    "active scene is replaced after Update-initiated LoadScene",
                    targetName,
                    SceneManager.GetActiveScene().name);
                Check.That("old scene object is invalidated", oldObj == null);
                Check.That("driver object is invalidated", driver == null);

                GameObject? newObj = GameObject.Find("RotatingPlatform");
                Check.That("new scene has RotatingPlatform", newObj != null);
                if (newObj != null)
                {
                    Check.That("new RotatingPlatform is unparented", newObj.transform.parent == null);
                }
            }
        }

        private static string ResolveFixture(string relativePath)
        {
            return File.Exists(relativePath)
                ? Path.GetFullPath(relativePath)
                : Path.GetFullPath("../../../../../" + relativePath);
        }
    }
}
