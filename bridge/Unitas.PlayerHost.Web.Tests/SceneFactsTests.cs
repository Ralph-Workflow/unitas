using System;
using System.Text.Json.Nodes;

namespace Unitas.PlayerHost.Web.Tests
{
    public static class SceneFactsTests
    {
        public static void Run()
        {
            string facts = SceneFacts.Build(7, true, 3, 0, 12.5, 12, true, 2, 5, 0, string.Empty, string.Empty);
            JsonNode? payload = JsonNode.Parse(facts);
            Check.That("the scene facts parse as a JSON object", payload is JsonObject);
            if (payload is not JsonObject sceneFacts)
            {
                return;
            }

            // Host passes the native root-object count as the publisher's
            // input; SceneFacts must relay it without relabeling or rewriting.
            Check.Equal("the scene facts carry the scene object count", 7, ReadInt(sceneFacts, "sceneObjectCount"));
            Check.Equal("the scene facts carry the managed scene object count", 7, ReadInt(sceneFacts, "managedSceneObjectCount"));
            Check.That(
                "the scene facts relay the count Host passed without relabeling",
                ReadInt(sceneFacts, "sceneObjectCount") == ReadInt(sceneFacts, "managedSceneObjectCount"));
            Check.Equal("the scene facts carry the managed boot flag", 1, ReadInt(sceneFacts, "managedBoot"));
            Check.Equal("the scene facts carry the scene ready flag", 1, ReadInt(sceneFacts, "sceneReady"));
            Check.Equal("the scene facts carry the frame count", 12, ReadInt(sceneFacts, "frameCount"));
            Check.Equal("the scene facts carry the engine key state", 3, ReadInt(sceneFacts, "keyState"));
            Check.Equal("the scene facts carry the present status", 0, ReadInt(sceneFacts, "presentStatus"));
            Check.That(
                "the scene facts carry the native profiler total",
                ReadDouble(sceneFacts, "nativeProfilerMs") == 12.5);
            Check.Equal("the scene facts carry the initialized script count", 2, ReadInt(sceneFacts, "scriptInitializedCount"));
            Check.Equal("the scene facts carry the scene-bound script count", 5, ReadInt(sceneFacts, "scriptSceneBoundCount"));
            Check.Equal("the scene facts carry the lifecycle fault count", 0, ReadInt(sceneFacts, "scriptLifecycleFaultCount"));
            Check.That(
                "the scene facts carry an empty lifecycle failure reason",
                (sceneFacts["scriptLifecycleFailureReason"]?.GetValue<string>() ?? "x").Length == 0);
            Check.That(
                "the scene facts carry an empty script load failure reason",
                (sceneFacts["scriptLoadFailureReason"]?.GetValue<string>() ?? "x").Length == 0);
            Check.That(
                "the scene facts dropped the probe's input state",
                sceneFacts["inputStateBefore"] is null && sceneFacts["inputStateAfter"] is null);

            string failed = SceneFacts.Build(0, false, 0, -3, 0.0, 0, false, 0, 0, 0, "the browser could not load the packaged game assembly", string.Empty);
            JsonNode? failedPayload = JsonNode.Parse(failed);
            Check.That("the failed scene facts parse as a JSON object", failedPayload is JsonObject);
            if (failedPayload is JsonObject failedFacts)
            {
                Check.Equal("the failed scene facts clear the managed boot flag", 0, ReadInt(failedFacts, "managedBoot"));
                Check.Equal("the failed scene facts clear the scene ready flag", 0, ReadInt(failedFacts, "sceneReady"));
                Check.Equal("the failed scene facts report no scene objects", 0, ReadInt(failedFacts, "managedSceneObjectCount"));
                Check.Equal("the failed scene facts report the failed present", -3, ReadInt(failedFacts, "presentStatus"));
                Check.Equal("the failed scene facts report no initialized script", 0, ReadInt(failedFacts, "scriptInitializedCount"));
                Check.Equal("the failed scene facts report no scene-bound script", 0, ReadInt(failedFacts, "scriptSceneBoundCount"));
                Check.That(
                    "the failed scene facts carry the script load failure reason",
                    failedFacts["scriptLoadFailureReason"]?.GetValue<string>() == "the browser could not load the packaged game assembly");
            }
        }

        private static int ReadInt(JsonObject facts, string name)
        {
            JsonNode? value = facts[name];
            if (value is null)
            {
                return -1;
            }

            return value.GetValue<int>();
        }

        private static double ReadDouble(JsonObject facts, string name)
        {
            JsonNode? value = facts[name];
            if (value is null)
            {
                return -1.0;
            }

            return value.GetValue<double>();
        }
    }
}
