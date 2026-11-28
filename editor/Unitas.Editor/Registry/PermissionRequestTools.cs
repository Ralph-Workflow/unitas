using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    // The person-only request loop: an agent records a pending request, a person
    // lists and resolves it, and the requesting agent reads back its own status.
    public static class PermissionRequestTools
    {
        public const string RequestsOrigin = "unitas://permissions/requests";

        public static void Register(McpHost host)
        {
            ArgumentNullException.ThrowIfNull(host);

            host.RegisterTool(
                new ToolDefinition(
                    "permissions.list_requests",
                    "Enumerate the person requests recorded for this project and their decisions (person-only)",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["status"] = new JsonObject
                            {
                                ["type"] = "string",
                                ["enum"] = new JsonArray("pending", "granted", "denied"),
                            },
                            ["personCredential"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                        ["required"] = new JsonArray("personCredential"),
                    },
                    Scope.ReadProject,
                    PersonOnly: true),
                arguments => HandleListRequests(host, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    "permissions.resolve_request",
                    "Grant or deny a recorded person request and record the decision (person-only)",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["requestId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                            ["decision"] = new JsonObject
                            {
                                ["type"] = "string",
                                ["enum"] = new JsonArray("grant", "deny"),
                            },
                            ["personCredential"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                        ["required"] = new JsonArray("requestId", "decision", "personCredential"),
                    },
                    Scope.ReadProject,
                    PersonOnly: true),
                arguments => HandleResolveRequest(host, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    "permissions.request_status",
                    "Read the status of the person requests recorded by the calling session",
                    new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["requestId"] = new JsonObject
                            {
                                ["type"] = "string",
                            },
                        },
                    },
                    Scope.ReadProject),
                arguments => HandleRequestStatus(host, arguments));
        }

        private static ToolOutput HandleListRequests(McpHost host, JsonNode arguments)
        {
            RequirePerson(host, arguments, "permissions.list_requests");
            PersonRequestStatus? status = null;
            string? statusText = ExtractOptionalString(arguments, "status");
            if (statusText != null)
            {
                if (!PersonRequestStatuses.TryParse(statusText, out PersonRequestStatus parsed))
                {
                    throw new McpError.InvalidParams("permissions.list_requests got an unknown status " + statusText);
                }

                status = parsed;
            }

            JsonArray requests = new JsonArray();
            foreach (PersonRequest request in host.PersonRequests.Enumerate(status))
            {
                requests.Add(RequestValue(request));
            }

            return ToolOutput.Untrusted(RequestsOrigin, new JsonObject
            {
                ["requests"] = requests,
            });
        }

        private static ToolOutput HandleResolveRequest(McpHost host, JsonNode arguments)
        {
            string callerSessionId = RequireCallerSession(host);
            SessionIdentity callerIdentity = host.GetSessionIdentity(callerSessionId);
            RequirePerson(host, arguments, "permissions.resolve_request");

            string requestId = RequireArgument(arguments, "requestId", "permissions.resolve_request");
            string decisionText = RequireArgument(arguments, "decision", "permissions.resolve_request");
            if (!PersonRequestDecisions.TryParse(decisionText, out PersonRequestDecision decision))
            {
                throw new McpError.InvalidParams("permissions.resolve_request got an unknown decision " + decisionText);
            }

            PersonRequest request = host.PersonRequests.Get(requestId)
                ?? throw new McpError.InvalidRequest("unknown person request " + requestId);
            if (request.Status != PersonRequestStatus.Pending)
            {
                throw new McpError.InvalidRequest("person request " + requestId + " is already resolved");
            }

            if (!Scopes.TryParse(request.RequestedScope, out Scope scope))
            {
                throw new McpError.InvalidRequest(
                    "person request " + requestId + " names an unknown scope " + request.RequestedScope);
            }

            if (decision == PersonRequestDecision.Grant)
            {
                // The requesting session is the one that receives the scope; the
                // credential, transport and grant-audit rules stay in the host.
                host.GrantScopeWithCredential(
                    request.SessionId,
                    scope,
                    ExtractOptionalString(arguments, "personCredential"),
                    callerIdentity.Client);
            }

            long now = host.Clock.NowMs();
            PersonRequest resolved = host.PersonRequests.Resolve(requestId, decision, "person", now);
            host.Audit.Record(new AuditEntry(
                now,
                callerSessionId,
                callerIdentity,
                AuditTargetKind.PersonRequest,
                requestId,
                scope,
                new AuditOutcome.PersonRequestResolved(requestId, PersonRequestDecisions.AsString(decision)),
                Array.Empty<string>()));

            JsonObject payload = new JsonObject
            {
                ["requestId"] = resolved.RequestId,
                ["decision"] = PersonRequestDecisions.AsString(decision),
                ["status"] = PersonRequestStatuses.AsString(resolved.Status),
                ["sessionId"] = resolved.SessionId,
                ["requestedScope"] = resolved.RequestedScope,
            };
            if (decision == PersonRequestDecision.Grant)
            {
                payload["grantedScope"] = resolved.RequestedScope;
            }

            return ToolOutput.Untrusted(RequestsOrigin, payload)
                .WithAffectedIdentities(resolved.SessionId);
        }

        private static ToolOutput HandleRequestStatus(McpHost host, JsonNode arguments)
        {
            string callerSessionId = RequireCallerSession(host);
            JsonArray requests = new JsonArray();
            string? requestId = ExtractOptionalString(arguments, "requestId");
            if (requestId != null)
            {
                PersonRequest request = host.PersonRequests.Get(requestId)
                    ?? throw new McpError.InvalidRequest("unknown person request " + requestId);
                if (!string.Equals(request.SessionId, callerSessionId, StringComparison.Ordinal))
                {
                    throw new McpError.InvalidRequest("person request " + requestId + " belongs to another session");
                }

                requests.Add(RequestValue(request));
            }
            else
            {
                foreach (PersonRequest request in host.PersonRequests.Enumerate())
                {
                    if (string.Equals(request.SessionId, callerSessionId, StringComparison.Ordinal))
                    {
                        requests.Add(RequestValue(request));
                    }
                }
            }

            return ToolOutput.Untrusted(RequestsOrigin, new JsonObject
            {
                ["requests"] = requests,
            });
        }

        private static JsonObject RequestValue(PersonRequest request)
        {
            JsonObject value = new JsonObject
            {
                ["requestId"] = request.RequestId,
                ["kind"] = PersonRequestKinds.AsString(request.Kind),
                ["sessionId"] = request.SessionId,
                ["agentClient"] = request.AgentClient,
                ["requestedScope"] = request.RequestedScope,
                ["statement"] = request.Statement,
                ["createdAt"] = request.CreatedAtMs,
                ["status"] = PersonRequestStatuses.AsString(request.Status),
            };

            if (request.Resolution is PersonRequestResolution resolution)
            {
                value["resolution"] = new JsonObject
                {
                    ["resolvedBy"] = resolution.ResolvedBy,
                    ["resolvedAt"] = resolution.ResolvedAtMs,
                    ["decision"] = PersonRequestDecisions.AsString(resolution.Decision),
                };
            }
            else
            {
                value["resolution"] = JsonValue.Create((string?)null);
            }

            return value;
        }

        private static void RequirePerson(McpHost host, JsonNode arguments, string actionName)
        {
            string sessionId = RequireCallerSession(host);
            SessionIdentity identity = host.GetSessionIdentity(sessionId);
            string? token = ExtractOptionalString(arguments, "personCredential");
            host.PersonCredential.RequirePerson(token, identity.Client, actionName);
        }

        private static string RequireCallerSession(McpHost host)
        {
            string? sessionId = host.CurrentSessionId;
            if (string.IsNullOrEmpty(sessionId))
            {
                throw new McpError.InvalidRequest("tool invocation requires an active MCP session");
            }

            return sessionId!;
        }

        private static string RequireArgument(JsonNode arguments, string propertyName, string actionName)
        {
            string? value = ExtractOptionalString(arguments, propertyName);
            if (string.IsNullOrWhiteSpace(value))
            {
                throw new McpError.InvalidParams(actionName + " requires a '" + propertyName + "'");
            }

            return value!;
        }

        private static string? ExtractOptionalString(JsonNode arguments, string propertyName)
        {
            if (arguments is JsonObject obj
                && obj[propertyName] is JsonValue value
                && value.TryGetValue(out string? text)
                && !string.IsNullOrWhiteSpace(text))
            {
                return text;
            }

            return null;
        }
    }
}
