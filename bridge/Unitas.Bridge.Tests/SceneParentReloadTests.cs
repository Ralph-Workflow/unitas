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

        private static string ResolveFixture(string relativePath)
        {
            return File.Exists(relativePath)
                ? Path.GetFullPath(relativePath)
                : Path.GetFullPath("../../../../../" + relativePath);
        }
    }
}
