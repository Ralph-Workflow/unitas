using System;
using System.Text.Json.Nodes;

namespace Unitas.PlayerHost.Web
{
    public static class SceneFacts
    {
        public static string Build(
            int sceneObjectCount,
            bool sceneReady,
            int keyState,
            int presentStatus,
            double nativeProfilerMs,
            int frameCount,
            bool managedBoot,
            int scriptInitializedCount,
            int scriptSceneBoundCount,
            int scriptLifecycleFaultCount,
            string scriptLoadFailureReason,
            string scriptLifecycleFailureReason)
        {
            JsonObject facts = new JsonObject
            {
                ["sceneObjectCount"] = sceneObjectCount,
                ["sceneReady"] = sceneReady ? 1 : 0,
                ["keyState"] = keyState,
                ["presentStatus"] = presentStatus,
                ["nativeProfilerMs"] = nativeProfilerMs,
                ["frameCount"] = frameCount,
                ["managedBoot"] = managedBoot ? 1 : 0,
                ["managedSceneObjectCount"] = sceneObjectCount,
                ["scriptInitializedCount"] = scriptInitializedCount,
                ["scriptSceneBoundCount"] = scriptSceneBoundCount,
                ["scriptLifecycleFaultCount"] = scriptLifecycleFaultCount,
                ["scriptLoadFailureReason"] = scriptLoadFailureReason ?? string.Empty,
                ["scriptLifecycleFailureReason"] = scriptLifecycleFailureReason ?? string.Empty,
            };
            return facts.ToJsonString();
        }
    }
}
