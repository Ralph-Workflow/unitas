using System;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using Unitas.Bridge;

namespace Unitas.PlayerHost
{
    public static class PlayerHostEntry
    {
        public static int Init(
            ulong runtimeHandle,
            IntPtr bundleRoot,
            IntPtr persistRoot,
            IntPtr startupScenePath)
        {
            string? bundle = bundleRoot == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(bundleRoot);
            string? persist = persistRoot == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(persistRoot);
            string? scene = startupScenePath == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(startupScenePath);
            return PlayerHostCore.Init(runtimeHandle, bundle, persist, scene);
        }

        public static int Tick(double deltaSeconds)
        {
            return PlayerHostCore.Tick(deltaSeconds);
        }

        public static int Shutdown()
        {
            return PlayerHostCore.Shutdown();
        }

        public static int InjectInput(ulong kind, ulong code, byte pressed, double x, double y)
        {
            BridgeHost? host = PlayerHostCore.Host;
            if (host == null)
            {
                return (int)PlayerHostStage.NotInitialized;
            }

            switch (kind)
            {
                case 0:
                    host.InjectKey((uint)code, pressed != 0);
                    return (int)PlayerHostStage.Ok;
                case 1:
                    host.InjectMouseButton((int)code, pressed != 0);
                    return (int)PlayerHostStage.Ok;
                case 2:
                    host.InjectPointerPosition(x, y);
                    return (int)PlayerHostStage.Ok;
                default:
                    return (int)PlayerHostStage.InvalidArgument;
            }
        }

        [UnmanagedCallersOnly]
        public static int UnitasPlayerInit(
            ulong runtimeHandle,
            IntPtr bundleRoot,
            IntPtr persistRoot,
            IntPtr startupScenePath)
        {
            return Init(runtimeHandle, bundleRoot, persistRoot, startupScenePath);
        }

        [UnmanagedCallersOnly]
        public static int UnitasPlayerTick(double deltaSeconds)
        {
            return Tick(deltaSeconds);
        }

        [UnmanagedCallersOnly]
        public static int UnitasPlayerShutdown()
        {
            return Shutdown();
        }

        [UnmanagedCallersOnly]
        public static int UnitasPlayerInjectInput(ulong kind, ulong code, byte pressed, double x, double y)
        {
            return InjectInput(kind, code, pressed, x, y);
        }

        /// Tells the managed scripts that the player window gained or lost
        /// the focus. The managed host dispatches the Unity focus message and
        /// keeps the focus flag the scripts read.
        public static int SetFocus(bool focused)
        {
            BridgeHost? host = PlayerHostCore.Host;
            if (host == null)
            {
                return (int)PlayerHostStage.NotInitialized;
            }

            host.SetFocus(focused);
            return (int)PlayerHostStage.Ok;
        }

        /// Tells the managed scripts that the player paused or resumed. The
        /// managed host dispatches the Unity pause message.
        public static int SetPaused(bool paused)
        {
            BridgeHost? host = PlayerHostCore.Host;
            if (host == null)
            {
                return (int)PlayerHostStage.NotInitialized;
            }

            host.SetPaused(paused);
            return (int)PlayerHostStage.Ok;
        }

        [UnmanagedCallersOnly]
        public static int UnitasPlayerSetFocus(byte focused)
        {
            return SetFocus(focused != 0);
        }

        [UnmanagedCallersOnly]
        public static int UnitasPlayerSetPaused(byte paused)
        {
            return SetPaused(paused != 0);
        }

        /// Writes the filtered log entries as UTF-8 JSON into the caller buffer.
        /// A null or undersized buffer copies nothing: the call reports
        /// BufferTooSmall and the required byte count through written, so the
        /// caller can size the buffer and call again.
        public static int CollectLogs(
            int severity,
            long afterFrame,
            int limit,
            IntPtr buffer,
            int capacity,
            IntPtr written)
        {
            if (written == IntPtr.Zero || limit <= 0)
            {
                return (int)PlayerHostStage.InvalidArgument;
            }

            byte[] payload = PlayerHostCore.CollectLogsJson(severity, afterFrame, limit);
            Marshal.WriteInt32(written, payload.Length);
            if (buffer == IntPtr.Zero || capacity < payload.Length)
            {
                return (int)PlayerHostStage.BufferTooSmall;
            }

            Marshal.Copy(payload, 0, buffer, payload.Length);
            return (int)PlayerHostStage.Ok;
        }

        /// Runs one edit task request in the live project world and writes
        /// the JSON response into the caller buffer. The request is a
        /// NUL-terminated UTF-8 JSON string; the response is UTF-8 JSON.
        /// A null or undersized buffer copies nothing: the call reports
        /// BufferTooSmall and the required byte count through written, so
        /// the caller can size the buffer and call again.
        [UnmanagedCallersOnly]
        public static int UnitasPlayerEditTask(
            IntPtr requestJson,
            IntPtr responseBuffer,
            int responseCapacity,
            IntPtr written)
        {
            if (requestJson == IntPtr.Zero || written == IntPtr.Zero || responseCapacity <= 0)
            {
                return (int)PlayerHostStage.InvalidArgument;
            }

            string? request = Marshal.PtrToStringUTF8(requestJson);
            byte[] payload;
            try
            {
                payload = DispatchManagedRequest(request ?? string.Empty);
            }
            catch (Exception)
            {
                payload = PlayerHostEditTask.Failure(
                    "task_failed",
                    "the edit task failed inside the player worker");
            }

            Marshal.WriteInt32(written, payload.Length);
            if (responseBuffer == IntPtr.Zero || responseCapacity < payload.Length)
            {
                return (int)PlayerHostStage.BufferTooSmall;
            }

            Marshal.Copy(payload, 0, responseBuffer, payload.Length);
            return (int)PlayerHostStage.Ok;
        }

        /// Routes a managed request to the seam that owns it: a scenario
        /// request runs in the player host, every other request keeps the
        /// edit-task protocol it always had.
        private static byte[] DispatchManagedRequest(string request)
        {
            if (IsScenarioRequest(request))
            {
                return PlayerHostCore.RunScenario(request);
            }

            return PlayerHostEditTask.Execute(request);
        }

        private static bool IsScenarioRequest(string request)
        {
            try
            {
                if (JsonNode.Parse(request) is not JsonObject payload)
                {
                    return false;
                }

                return string.Equals(
                    payload["kind"]?.GetValue<string>(),
                    "scenario",
                    StringComparison.Ordinal);
            }
            catch (JsonException)
            {
                return false;
            }
        }

        [UnmanagedCallersOnly]
        public static int UnitasPlayerCollectLogs(
            int severity,
            long afterFrame,
            int limit,
            IntPtr buffer,
            int capacity,
            IntPtr written)
        {
            return CollectLogs(severity, afterFrame, limit, buffer, capacity, written);
        }
    }
}
