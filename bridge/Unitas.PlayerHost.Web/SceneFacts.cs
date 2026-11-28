using System;
using System.Text.Json.Nodes;

namespace Unitas.PlayerHost.Web
{
    public static class SceneFacts
    {
        public static string Build(
            int sceneObjectCount,
            bool sceneReady,
            double inputStateBefore,
            double inputStateAfter,
            int frameCount,
            bool managedBoot)
        {
            JsonObject facts = new JsonObject
            {
                ["sceneObjectCount"] = sceneObjectCount,
                ["sceneReady"] = sceneReady ? 1 : 0,
                ["inputStateBefore"] = inputStateBefore,
                ["inputStateAfter"] = inputStateAfter,
                ["frameCount"] = frameCount,
                ["managedBoot"] = managedBoot ? 1 : 0,
                ["managedSceneObjectCount"] = sceneObjectCount,
            };
            return facts.ToJsonString();
        }
    }
}
