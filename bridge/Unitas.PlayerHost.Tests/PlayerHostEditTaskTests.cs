using System;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json.Nodes;
using Unitas.Bridge.Scripting;

namespace Unitas.PlayerHost.Tests
{
    // The worker resolves a requested project method through the registry the
    // generated glue fills, so the probe here registers a stand-in method the
    // same way the generated glue does and drives the worker's public entry
    // point with the edit-task request the worker protocol uses.
    public static class PlayerHostEditTaskTests
    {
        private const string ProbeType = "Unitas.PlayerHost.Tests.PlayerHostEditTaskTests";
        private const string ProbeMethod = "Ping";
        private const string ProbeReference = ProbeType + "." + ProbeMethod;

        [ModuleInitializer]
        internal static void Run()
        {
            EditorMethodRegistry.Register(ProbeReference, () => "pong");
            RegisteredMethodIsInvoked();
            UnregisteredMethodIsRefused();
            ArgumentCarryingRequestIsRefused();
            EditorMethodRegistry.Clear();
        }

        private static void RegisteredMethodIsInvoked()
        {
            JsonObject? response = Call(Request(ProbeType, ProbeMethod));
            Check.That(
                "execute_method: a registered method answers a success",
                response?["ok"]?.GetValue<bool>() == true);
            Check.That(
                "execute_method: the declaring type comes from the request",
                string.Equals(ResultField(response, "type"), ProbeType, StringComparison.Ordinal));
            Check.That(
                "execute_method: the method name comes from the request",
                string.Equals(ResultField(response, "method"), ProbeMethod, StringComparison.Ordinal));
            Check.That(
                "execute_method: the registered method returns its value",
                string.Equals(ResultField(response, "returned"), "pong", StringComparison.Ordinal));
        }

        private static void UnregisteredMethodIsRefused()
        {
            JsonObject? response = Call(Request(ProbeType, "Absent"));
            Check.That(
                "execute_method: an unregistered method answers a failure",
                response?["ok"]?.GetValue<bool>() == false);
            Check.That(
                "execute_method: an unregistered method is a task failure",
                string.Equals(ErrorField(response, "kind"), "task_failed", StringComparison.Ordinal));
            Check.That(
                "execute_method: the refusal names the editor callable method contract",
                (ErrorField(response, "message") ?? string.Empty)
                    .Contains("[EditorCallableMethod]", StringComparison.Ordinal));
        }

        private static void ArgumentCarryingRequestIsRefused()
        {
            JsonObject? response = Call(
                "{\"kind\":\"execute_method\",\"args\":{\"type\":\"" + ProbeType + "\",\"method\":\"" +
                ProbeMethod + "\",\"arguments\":[1]}}");
            Check.That(
                "execute_method: a request with arguments answers a failure",
                response?["ok"]?.GetValue<bool>() == false);
            Check.That(
                "execute_method: a request with arguments is an invalid request",
                string.Equals(ErrorField(response, "kind"), "invalid_request", StringComparison.Ordinal));
            string message = ErrorField(response, "message") ?? string.Empty;
            Check.That(
                "execute_method: the refusal names the editor callable method contract",
                message.Contains("[EditorCallableMethod]", StringComparison.Ordinal));
            Check.That(
                "execute_method: the refusal names the parameterless contract",
                message.Contains("parameterless", StringComparison.Ordinal));
        }

        private static string Request(string type, string method)
        {
            return "{\"kind\":\"execute_method\",\"args\":{\"type\":\"" + type + "\",\"method\":\"" +
                method + "\"}}";
        }

        /// Drives the worker's public entry point with one request and
        /// answers with the JSON response the worker produced.
        private static JsonObject? Call(string requestJson)
        {
            byte[] payload = PlayerHostEditTask.Execute(requestJson);
            return JsonNode.Parse(Encoding.UTF8.GetString(payload)) as JsonObject;
        }

        private static string? ResultField(JsonObject? response, string name)
        {
            return response?["result"]?[name]?.GetValue<string>();
        }

        private static string? ErrorField(JsonObject? response, string name)
        {
            return response?["error"]?[name]?.GetValue<string>();
        }
    }
}
