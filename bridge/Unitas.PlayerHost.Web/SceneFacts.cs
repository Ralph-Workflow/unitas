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
            string scriptLifecycleFailureReason,
            bool gamepadConnected = false,
            int[]? gamepadButtons = null,
            (int Axis, double Value)[]? gamepadAxes = null,
            bool applicationIsFocused = true,
            long focusDeliveredCount = 0,
            long pauseDeliveredCount = 0)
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
                ["gamepad_connected"] = gamepadConnected,
                ["gamepad_buttons"] = ButtonArray(gamepadButtons),
                ["gamepad_axes"] = AxisArray(gamepadAxes),
                ["application_is_focused"] = applicationIsFocused,
                ["focus_delivered_count"] = focusDeliveredCount,
                ["pause_delivered_count"] = pauseDeliveredCount,
            };
            return facts.ToJsonString();
        }

        // The pressed buttons the managed input state holds.
        private static JsonArray ButtonArray(int[]? buttons)
        {
            JsonArray array = new JsonArray();
            if (buttons == null)
            {
                return array;
            }

            for (int index = 0; index < buttons.Length; index++)
            {
                array.Add(buttons[index]);
            }

            return array;
        }

        // The axes the managed input state moved off their rest position.
        private static JsonArray AxisArray((int Axis, double Value)[]? axes)
        {
            JsonArray array = new JsonArray();
            if (axes == null)
            {
                return array;
            }

            for (int index = 0; index < axes.Length; index++)
            {
                array.Add(new JsonObject
                {
                    ["axis"] = axes[index].Axis,
                    ["value"] = axes[index].Value,
                });
            }

            return array;
        }
    }
}
