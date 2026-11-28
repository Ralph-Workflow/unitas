using System;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Play
{
    public static class PersonOnlyRequestTests
    {
        private const string PersonToken = "person-secret-token";

        public static void Run()
        {
            RequestGrantRecordsPendingRequestAndAuditEntry();
            RepeatRequestReturnsCurrentStatus();
            AgentResolveAndStdioListAreRefused();
            PersonListsGrantsAndDeniesOverHttp();
            PersonRequestStatusReflectsPersonActions();
        }

        private static McpHost BuildHost()
        {
            McpHost host = new McpHost(new SystemClock(), PersonCredential.FromToken(PersonToken));
            BuiltinDefaults.Register(host);
            return host;
        }

        private static JsonObject RequestGrant(
            McpHost host,
            string sessionId,
            string scope,
            string reason,
            string? requestId = null)
        {
            JsonObject arguments = new JsonObject
            {
                ["scope"] = scope,
                ["reason"] = reason,
            };
            if (requestId != null)
            {
                arguments["requestId"] = requestId;
            }

            return (JsonObject)host.CallTool(sessionId, "permissions.request_grant", arguments);
        }

        private static JsonObject FindRequest(JsonArray requests, string requestId)
        {
            foreach (JsonNode? entry in requests)
            {
                if (entry is JsonObject candidate
                    && string.Equals(
                        candidate["requestId"]?.GetValue<string>(),
                        requestId,
                        StringComparison.Ordinal))
                {
                    return candidate;
                }
            }

            throw new InvalidOperationException("request " + requestId + " not found in list");
        }

        private static void RequestGrantRecordsPendingRequestAndAuditEntry()
        {
            using McpHost host = BuildHost();
            using PlaySessionManager manager = new PlaySessionManager();
            PlayTools.Register(host, manager);
            PermissionRequestTools.Register(host);

            string agentSession = host.CreateSession(new SessionIdentity("agent-requester", "stdio", "stdio-local"));

            JsonObject envelope = RequestGrant(
                host,
                agentSession,
                "execute-project-code",
                "need play mode for testing");
            JsonObject content = (JsonObject)envelope["content"]!;
            string requestId = content["requestId"]?.GetValue<string>() ?? string.Empty;

            Check.Equal(
                "person_only_request: request_grant keeps the pinned requested-person-action status",
                "requested-person-action",
                content["status"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: request_grant does not self-grant the scope",
                false,
                content["granted"]!.GetValue<bool>());
            Check.That(
                "person_only_request: request_grant returns a request id",
                requestId.StartsWith("prq-", StringComparison.Ordinal));
            Check.Equal(
                "person_only_request: a fresh request reports pending request status",
                "pending",
                content["requestStatus"]!.GetValue<string>());
            string statement = content["statement"]?.GetValue<string>() ?? string.Empty;
            Check.That(
                "person_only_request: the statement names the requesting session",
                statement.Contains(agentSession, StringComparison.Ordinal));
            Check.That(
                "person_only_request: the statement names the requested scope",
                statement.Contains("execute-project-code", StringComparison.Ordinal));
            Check.That(
                "person_only_request: the statement carries the agent's reason",
                statement.Contains("need play mode for testing", StringComparison.Ordinal));

            PersonRequest? stored = host.PersonRequests.Get(requestId);
            Check.That(
                "person_only_request: the request is recorded in the person request store",
                stored != null);
            Check.That(
                "person_only_request: the recorded request is pending",
                stored != null && stored.Status == PersonRequestStatus.Pending);
            Check.Equal(
                "person_only_request: the recorded request belongs to the requesting session",
                agentSession,
                stored?.SessionId ?? string.Empty);
            Check.Equal(
                "person_only_request: the recorded request keeps the full statement",
                statement,
                stored?.Statement ?? string.Empty);

            AuditRecord? requestAudit = null;
            foreach (AuditRecord record in host.Audit.Records)
            {
                if (record.TargetKind == AuditTargetKind.PersonRequest
                    && string.Equals(record.Target, requestId, StringComparison.Ordinal)
                    && record.Outcome is AuditOutcome.RequestedPersonAction)
                {
                    requestAudit = record;
                }
            }

            Check.That(
                "person_only_request: the request is recorded in the audit log",
                requestAudit != null);
            Check.Equal(
                "person_only_request: the audit record names the requesting session",
                agentSession,
                requestAudit?.SessionId ?? string.Empty);
            Check.Equal(
                "person_only_request: the audit outcome is requested-person-action",
                "requested-person-action",
                requestAudit?.Outcome.StatusString ?? string.Empty);
            Check.That(
                "person_only_request: the audit outcome carries the request id",
                requestAudit != null
                    && requestAudit.Outcome is AuditOutcome.RequestedPersonAction requested
                    && requested.RequestId == requestId);
        }

        private static void RepeatRequestReturnsCurrentStatus()
        {
            using McpHost host = BuildHost();
            using PlaySessionManager manager = new PlaySessionManager();
            PlayTools.Register(host, manager);
            PermissionRequestTools.Register(host);

            string agentSession = host.CreateSession(new SessionIdentity("agent-requester", "stdio", "stdio-local"));
            string personSession = host.CreateSession(new SessionIdentity("person-console", "http", "http-local"));

            JsonObject first = (JsonObject)RequestGrant(
                host,
                agentSession,
                "execute-project-code",
                "need play mode for testing")["content"]!;
            string requestId = first["requestId"]!.GetValue<string>();

            JsonObject repeatById = (JsonObject)RequestGrant(
                host,
                agentSession,
                "execute-project-code",
                "need play mode for testing",
                requestId)["content"]!;
            Check.Equal(
                "person_only_request: a repeat with the same request id returns the same request",
                requestId,
                repeatById["requestId"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: a repeat with the same request id reports the current status",
                "pending",
                repeatById["requestStatus"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: a repeat while pending records no second request",
                1,
                host.PersonRequests.Query().Count);

            JsonObject repeatByScope = (JsonObject)RequestGrant(
                host,
                agentSession,
                "execute-project-code",
                "need play mode for testing")["content"]!;
            Check.Equal(
                "person_only_request: a repeat without a request id reuses the pending request",
                requestId,
                repeatByScope["requestId"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: a repeat without a request id records no second request",
                1,
                host.PersonRequests.Query().Count);

            host.CallTool(
                personSession,
                "permissions.resolve_request",
                new JsonObject
                {
                    ["requestId"] = requestId,
                    ["decision"] = "grant",
                    ["personCredential"] = PersonToken,
                });

            JsonObject repeatAfterResolve = (JsonObject)RequestGrant(
                host,
                agentSession,
                "execute-project-code",
                "need play mode for testing",
                requestId)["content"]!;
            Check.Equal(
                "person_only_request: a repeat after resolution reports the granted status",
                "granted",
                repeatAfterResolve["requestStatus"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: a repeat after resolution reports granted true",
                true,
                repeatAfterResolve["granted"]!.GetValue<bool>());
            Check.Equal(
                "person_only_request: the pinned status field stays requested-person-action",
                "requested-person-action",
                repeatAfterResolve["status"]!.GetValue<string>());
        }

        private static void AgentResolveAndStdioListAreRefused()
        {
            using McpHost host = BuildHost();
            using PlaySessionManager manager = new PlaySessionManager();
            PlayTools.Register(host, manager);
            PermissionRequestTools.Register(host);

            string stdioSession = host.CreateSession(new SessionIdentity("agent-stdio", "stdio", "stdio-local"));
            string httpAgentSession = host.CreateSession(new SessionIdentity("agent-http", "http", "http-local"));

            JsonObject requested = (JsonObject)RequestGrant(
                host,
                stdioSession,
                "execute-project-code",
                "need play mode for testing")["content"]!;
            string requestId = requested["requestId"]!.GetValue<string>();

            bool agentResolveRefused = false;
            try
            {
                host.CallTool(
                    httpAgentSession,
                    "permissions.resolve_request",
                    new JsonObject
                    {
                        ["requestId"] = requestId,
                        ["decision"] = "grant",
                    });
            }
            catch (McpError.PersonCredentialRequired)
            {
                agentResolveRefused = true;
            }

            Check.That(
                "person_only_request: an agent cannot resolve a request without a person credential (agents never self-widen)",
                agentResolveRefused);
            Check.That(
                "person_only_request: the refused resolve leaves the request pending",
                host.PersonRequests.Get(requestId)?.Status == PersonRequestStatus.Pending);

            bool stdioListRefused = false;
            try
            {
                host.CallTool(stdioSession, "permissions.list_requests", new JsonObject());
            }
            catch (McpError.PersonCredentialRequired)
            {
                stdioListRefused = true;
            }

            Check.That(
                "person_only_request: list_requests over stdio without a credential is refused (AUT-007)",
                stdioListRefused);
        }

        private static void PersonListsGrantsAndDeniesOverHttp()
        {
            using McpHost host = BuildHost();
            using PlaySessionManager manager = new PlaySessionManager();
            PlayTools.Register(host, manager);
            PermissionRequestTools.Register(host);

            string agentSession = host.CreateSession(new SessionIdentity("agent-requester", "stdio", "stdio-local"));
            string personSession = host.CreateSession(new SessionIdentity("person-console", "http", "http-local"));

            JsonObject grantRequest = (JsonObject)RequestGrant(
                host,
                agentSession,
                "execute-project-code",
                "need play mode for testing")["content"]!;
            string grantRequestId = grantRequest["requestId"]!.GetValue<string>();
            string grantStatement = grantRequest["statement"]!.GetValue<string>();

            JsonObject denyRequest = (JsonObject)RequestGrant(
                host,
                agentSession,
                "edit-content",
                "want to rearrange the scene")["content"]!;
            string denyRequestId = denyRequest["requestId"]!.GetValue<string>();

            AssertListShowsPendingRequests(host, personSession, agentSession, grantRequestId, grantStatement);
            AssertResolveGrantAppliesScope(host, agentSession, personSession, grantRequestId);
            AssertDenyAndDuplicateResolve(host, agentSession, personSession, grantRequestId, denyRequestId);
            AssertRequestStatusVisibility(host, agentSession, personSession, grantRequestId, denyRequestId);
        }

        private static void AssertListShowsPendingRequests(
            McpHost host,
            string personSession,
            string agentSession,
            string grantRequestId,
            string grantStatement)
        {
            JsonObject listed = (JsonObject)host.CallTool(
                personSession,
                "permissions.list_requests",
                new JsonObject
                {
                    ["personCredential"] = PersonToken,
                })["content"]!;
            JsonArray requests = (JsonArray)listed["requests"]!;
            Check.Equal(
                "person_only_request: list_requests shows both pending requests to the person",
                2,
                requests.Count);

            JsonObject listedGrant = FindRequest(requests, grantRequestId);
            Check.Equal(
                "person_only_request: list_requests shows the full statement",
                grantStatement,
                listedGrant["statement"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: list_requests shows the requesting session",
                agentSession,
                listedGrant["sessionId"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: list_requests shows the requested scope",
                "execute-project-code",
                listedGrant["requestedScope"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: list_requests shows the pending status",
                "pending",
                listedGrant["status"]!.GetValue<string>());
            Check.That(
                "person_only_request: a pending request carries no resolution",
                listedGrant["resolution"] == null);

        }

        private static void AssertResolveGrantAppliesScope(
            McpHost host,
            string agentSession,
            string personSession,
            string grantRequestId)
        {
            JsonObject resolved = (JsonObject)host.CallTool(
                personSession,
                "permissions.resolve_request",
                new JsonObject
                {
                    ["requestId"] = grantRequestId,
                    ["decision"] = "grant",
                    ["personCredential"] = PersonToken,
                })["content"]!;
            Check.Equal(
                "person_only_request: resolve grant reports the granted status",
                "granted",
                resolved["status"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: resolve grant reports the granted scope",
                "execute-project-code",
                resolved["grantedScope"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: resolve grant names the requesting session",
                agentSession,
                resolved["sessionId"]!.GetValue<string>());

            bool requestingSessionHoldsScope = true;
            try
            {
                host.RequireScope(agentSession, Scope.ExecuteProjectCode);
            }
            catch (McpError.MissingScope)
            {
                requestingSessionHoldsScope = false;
            }

            Check.That(
                "person_only_request: the granted scope applies to the requesting session",
                requestingSessionHoldsScope);

            bool otherSessionStillRefused = false;
            try
            {
                host.RequireScope(personSession, Scope.ExecuteProjectCode);
            }
            catch (McpError.MissingScope)
            {
                otherSessionStillRefused = true;
            }

            Check.That(
                "person_only_request: the granted scope does not leak to another session",
                otherSessionStillRefused);

            AuditRecord? resolveAudit = null;
            foreach (AuditRecord record in host.Audit.Records)
            {
                if (record.TargetKind == AuditTargetKind.PersonRequest
                    && string.Equals(record.Target, grantRequestId, StringComparison.Ordinal)
                    && record.Outcome is AuditOutcome.PersonRequestResolved)
                {
                    resolveAudit = record;
                }
            }

            Check.Equal(
                "person_only_request: the resolution is recorded in the audit log",
                "person-request-resolved",
                resolveAudit?.Outcome.StatusString ?? string.Empty);
            Check.That(
                "person_only_request: the resolution audit names the grant decision",
                resolveAudit != null
                    && resolveAudit.Outcome is AuditOutcome.PersonRequestResolved resolvedOutcome
                    && resolvedOutcome.Decision == "grant");

        }

        private static void AssertDenyAndDuplicateResolve(
            McpHost host,
            string agentSession,
            string personSession,
            string grantRequestId,
            string denyRequestId)
        {
            bool duplicateResolveRefused = false;
            try
            {
                host.CallTool(
                    personSession,
                    "permissions.resolve_request",
                    new JsonObject
                    {
                        ["requestId"] = grantRequestId,
                        ["decision"] = "deny",
                        ["personCredential"] = PersonToken,
                    });
            }
            catch (McpError.InvalidRequest)
            {
                duplicateResolveRefused = true;
            }

            Check.That(
                "person_only_request: resolving an already resolved request is an InvalidRequest",
                duplicateResolveRefused);

            DenyAndStatusFlow(host, agentSession, personSession, grantRequestId, denyRequestId);
        }

        private static void DenyAndStatusFlow(
            McpHost host,
            string agentSession,
            string personSession,
            string grantRequestId,
            string denyRequestId)
        {
            JsonObject denied = (JsonObject)host.CallTool(
                personSession,
                "permissions.resolve_request",
                new JsonObject
                {
                    ["requestId"] = denyRequestId,
                    ["decision"] = "deny",
                    ["personCredential"] = PersonToken,
                })["content"]!;
            Check.Equal(
                "person_only_request: resolve deny records the denied status",
                "denied",
                denied["status"]!.GetValue<string>());
            Check.That(
                "person_only_request: resolve deny reports no granted scope",
                denied["grantedScope"] == null);

            bool deniedScopeStillRefused = false;
            try
            {
                host.RequireScope(agentSession, Scope.EditContent);
            }
            catch (McpError.MissingScope)
            {
                deniedScopeStillRefused = true;
            }

            Check.That(
                "person_only_request: a denied request grants no scope",
                deniedScopeStillRefused);
        }

        private static void PersonRequestStatusReflectsPersonActions()
        {
            using McpHost host = BuildHost();
            using PlaySessionManager manager = new PlaySessionManager();
            PlayTools.Register(host, manager);
            PermissionRequestTools.Register(host);

            string agentSession = host.CreateSession(new SessionIdentity("agent-requester", "stdio", "stdio-local"));
            string personSession = host.CreateSession(new SessionIdentity("person-console", "http", "http-local"));

            JsonObject grantRequest = (JsonObject)RequestGrant(
                host,
                agentSession,
                "execute-project-code",
                "need play mode for testing")["content"]!;
            string grantRequestId = grantRequest["requestId"]!.GetValue<string>();

            JsonObject denyRequest = (JsonObject)RequestGrant(
                host,
                agentSession,
                "edit-content",
                "want to rearrange the scene")["content"]!;
            string denyRequestId = denyRequest["requestId"]!.GetValue<string>();

            host.CallTool(
                personSession,
                "permissions.resolve_request",
                new JsonObject
                {
                    ["requestId"] = grantRequestId,
                    ["decision"] = "grant",
                    ["personCredential"] = PersonToken,
                });
            host.CallTool(
                personSession,
                "permissions.resolve_request",
                new JsonObject
                {
                    ["requestId"] = denyRequestId,
                    ["decision"] = "deny",
                    ["personCredential"] = PersonToken,
                });

        }

        private static void AssertRequestStatusVisibility(
            McpHost host,
            string agentSession,
            string personSession,
            string grantRequestId,
            string denyRequestId)
        {
            JsonObject ownStatus = (JsonObject)host.CallTool(
                agentSession,
                "permissions.request_status",
                new JsonObject())["content"]!;
            JsonArray ownRequests = (JsonArray)ownStatus["requests"]!;
            Check.Equal(
                "person_only_request: request_status shows the caller its own requests",
                2,
                ownRequests.Count);
            JsonObject ownGranted = FindRequest(ownRequests, grantRequestId);
            Check.Equal(
                "person_only_request: request_status reports the granted request after the person acts",
                "granted",
                ownGranted["status"]!.GetValue<string>());
            Check.Equal(
                "person_only_request: request_status names the person as resolver",
                "person",
                ownGranted["resolution"]?["resolvedBy"]?.GetValue<string>() ?? string.Empty);
            Check.Equal(
                "person_only_request: request_status reports the denied request after the person acts",
                "denied",
                FindRequest(ownRequests, denyRequestId)["status"]!.GetValue<string>());

            JsonObject ownById = (JsonObject)host.CallTool(
                agentSession,
                "permissions.request_status",
                new JsonObject
                {
                    ["requestId"] = grantRequestId,
                })["content"]!;
            Check.Equal(
                "person_only_request: request_status by id returns the caller's request",
                grantRequestId,
                FindRequest((JsonArray)ownById["requests"]!, grantRequestId)["requestId"]!.GetValue<string>());

            JsonObject otherStatus = (JsonObject)host.CallTool(
                personSession,
                "permissions.request_status",
                new JsonObject())["content"]!;
            Check.Equal(
                "person_only_request: another session sees none of the agent's requests",
                0,
                ((JsonArray)otherStatus["requests"]!).Count);

            bool crossSessionStatusRefused = false;
            try
            {
                host.CallTool(
                    personSession,
                    "permissions.request_status",
                    new JsonObject
                    {
                        ["requestId"] = grantRequestId,
                    });
            }
            catch (McpError.InvalidRequest)
            {
                crossSessionStatusRefused = true;
            }

            Check.That(
                "person_only_request: another session cannot read the agent's request by id",
                crossSessionStatusRefused);
        }
    }
}
