using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public enum PersonRequestStatus
    {
        Pending,
        Granted,
        Denied,
    }

    public enum PersonRequestKind
    {
        ScopeGrant,
        Trust,
        Confirmation,
        ChangeReviewApproval,
    }

    public enum PersonRequestDecision
    {
        Grant,
        Deny,
    }

    public static class PersonRequestStatuses
    {
        public static string AsString(PersonRequestStatus status)
        {
            switch (status)
            {
                case PersonRequestStatus.Pending: return "pending";
                case PersonRequestStatus.Granted: return "granted";
                case PersonRequestStatus.Denied: return "denied";
                default: return status.ToString();
            }
        }

        public static bool TryParse(string name, out PersonRequestStatus status)
        {
            switch (name)
            {
                case "pending":
                    status = PersonRequestStatus.Pending;
                    return true;
                case "granted":
                    status = PersonRequestStatus.Granted;
                    return true;
                case "denied":
                    status = PersonRequestStatus.Denied;
                    return true;
                default:
                    status = default;
                    return false;
            }
        }
    }

    public static class PersonRequestKinds
    {
        public static string AsString(PersonRequestKind kind)
        {
            switch (kind)
            {
                case PersonRequestKind.ScopeGrant: return "scope-grant";
                case PersonRequestKind.Trust: return "trust";
                case PersonRequestKind.Confirmation: return "confirmation";
                case PersonRequestKind.ChangeReviewApproval: return "change-review-approval";
                default: return kind.ToString();
            }
        }

        public static bool TryParse(string name, out PersonRequestKind kind)
        {
            switch (name)
            {
                case "scope-grant":
                    kind = PersonRequestKind.ScopeGrant;
                    return true;
                case "trust":
                    kind = PersonRequestKind.Trust;
                    return true;
                case "confirmation":
                    kind = PersonRequestKind.Confirmation;
                    return true;
                case "change-review-approval":
                    kind = PersonRequestKind.ChangeReviewApproval;
                    return true;
                default:
                    kind = default;
                    return false;
            }
        }
    }

    public static class PersonRequestDecisions
    {
        public static string AsString(PersonRequestDecision decision)
        {
            switch (decision)
            {
                case PersonRequestDecision.Grant: return "grant";
                case PersonRequestDecision.Deny: return "deny";
                default: return decision.ToString();
            }
        }

        public static bool TryParse(string name, out PersonRequestDecision decision)
        {
            switch (name)
            {
                case "grant":
                    decision = PersonRequestDecision.Grant;
                    return true;
                case "deny":
                    decision = PersonRequestDecision.Deny;
                    return true;
                default:
                    decision = default;
                    return false;
            }
        }
    }

    public sealed record PersonRequestResolution(string ResolvedBy, long ResolvedAtMs, PersonRequestDecision Decision)
    {
        public static PersonRequestResolution FromJson(JsonObject obj)
        {
            ArgumentNullException.ThrowIfNull(obj);
            string resolvedBy = obj["resolved_by"]?.GetValue<string>() ?? string.Empty;
            long resolvedAtMs = obj["resolved_at_ms"]?.GetValue<long>() ?? 0;
            string decisionText = obj["decision"]?.GetValue<string>()
                ?? throw new McpError.ParseError("person request resolution missing decision");
            if (!PersonRequestDecisions.TryParse(decisionText, out PersonRequestDecision decision))
            {
                throw new McpError.ParseError("unknown person request decision " + decisionText);
            }

            return new PersonRequestResolution(resolvedBy, resolvedAtMs, decision);
        }

        public JsonObject ToValue()
        {
            return new JsonObject
            {
                ["resolved_by"] = ResolvedBy,
                ["resolved_at_ms"] = ResolvedAtMs,
                ["decision"] = PersonRequestDecisions.AsString(Decision),
            };
        }
    }

    public sealed record PersonRequest(
        string RequestId,
        PersonRequestKind Kind,
        string SessionId,
        string AgentClient,
        string RequestedScope,
        string Statement,
        long CreatedAtMs,
        PersonRequestStatus Status,
        PersonRequestResolution? Resolution)
    {
        public static PersonRequest FromJson(JsonObject obj)
        {
            ArgumentNullException.ThrowIfNull(obj);
            string requestId = obj["request_id"]?.GetValue<string>()
                ?? throw new McpError.ParseError("person request missing request_id");
            string kindText = obj["kind"]?.GetValue<string>()
                ?? throw new McpError.ParseError("person request missing kind");
            if (!PersonRequestKinds.TryParse(kindText, out PersonRequestKind kind))
            {
                throw new McpError.ParseError("unknown person request kind " + kindText);
            }

            string sessionId = obj["session_id"]?.GetValue<string>()
                ?? throw new McpError.ParseError("person request missing session_id");
            string agentClient = obj["agent_client"]?.GetValue<string>() ?? string.Empty;
            string requestedScope = obj["requested_scope"]?.GetValue<string>()
                ?? throw new McpError.ParseError("person request missing requested_scope");
            string statement = obj["statement"]?.GetValue<string>() ?? string.Empty;
            long createdAtMs = obj["created_at_ms"]?.GetValue<long>()
                ?? throw new McpError.ParseError("person request missing created_at_ms");
            string statusText = obj["status"]?.GetValue<string>()
                ?? throw new McpError.ParseError("person request missing status");
            if (!PersonRequestStatuses.TryParse(statusText, out PersonRequestStatus status))
            {
                throw new McpError.ParseError("unknown person request status " + statusText);
            }

            PersonRequestResolution? resolution = null;
            if (obj["resolution"] is JsonObject resolutionObject)
            {
                resolution = PersonRequestResolution.FromJson(resolutionObject);
            }

            return new PersonRequest(
                requestId,
                kind,
                sessionId,
                agentClient,
                requestedScope,
                statement,
                createdAtMs,
                status,
                resolution);
        }

        public JsonObject ToValue()
        {
            JsonObject value = new JsonObject
            {
                ["request_id"] = RequestId,
                ["kind"] = PersonRequestKinds.AsString(Kind),
                ["session_id"] = SessionId,
                ["agent_client"] = AgentClient,
                ["requested_scope"] = RequestedScope,
                ["statement"] = Statement,
                ["created_at_ms"] = CreatedAtMs,
                ["status"] = PersonRequestStatuses.AsString(Status),
                ["resolution"] = Resolution?.ToValue(),
            };
            return value;
        }
    }

    public sealed class PersonRequestStore
    {
        // State-dir resolution delegates to AuditStore.ForProject (shared unitas-owned state dir).
        private const string RequestFileName = "person-requests.json";

        private readonly List<PersonRequest> requests = new List<PersonRequest>();
        private readonly Dictionary<string, PersonRequest> byId =
            new Dictionary<string, PersonRequest>(StringComparer.Ordinal);
        private readonly object gate = new object();
        private readonly bool persistent;
        private long nextSequence;

        private PersonRequestStore()
        {
            RequestsFilePath = string.Empty;
            persistent = false;
        }

        public PersonRequestStore(string requestsFilePath, string? protectedProjectPath = null)
        {
            if (string.IsNullOrWhiteSpace(requestsFilePath))
            {
                throw new McpError.InvalidParams("person request file path must not be empty");
            }

            RequestsFilePath = Path.GetFullPath(requestsFilePath);
            persistent = true;
            if (!string.IsNullOrWhiteSpace(protectedProjectPath))
            {
                ProtectedProjectPath = Path.GetFullPath(protectedProjectPath);
                AuditStore.EnsurePathOutsideProject(
                    RequestsFilePath,
                    ProtectedProjectPath,
                    "person request state directory must reside outside project content (AUT-008)");
            }

            Load();
        }

        public string RequestsFilePath { get; }

        public string? ProtectedProjectPath { get; }

        public bool IsPersistent => persistent;

        // A host with no project scope keeps its requests in memory only, the
        // way a host with no audit store keeps no audit log.
        public static PersonRequestStore InMemory()
        {
            return new PersonRequestStore();
        }

        public static PersonRequestStore ForProject(string projectPath, string? stateRootDir = null)
        {
            // AuditStore owns the state-root resolution and the project hash, so both
            // stores land in the same unitas-owned directory (AUT-008).
            AuditStore auditStore = AuditStore.ForProject(projectPath, stateRootDir);
            string? stateDirectory = Path.GetDirectoryName(auditStore.AuditFilePath);
            if (string.IsNullOrEmpty(stateDirectory))
            {
                throw new McpError.InvalidParams("person request state directory could not be resolved");
            }

            return new PersonRequestStore(
                Path.Combine(stateDirectory, RequestFileName),
                auditStore.ProtectedProjectPath);
        }

        public PersonRequest AddOrGetPending(
            PersonRequestKind kind,
            string sessionId,
            string agentClient,
            string requestedScope,
            string statement,
            long createdAtMs)
        {
            ArgumentException.ThrowIfNullOrWhiteSpace(sessionId);
            ArgumentException.ThrowIfNullOrWhiteSpace(requestedScope);
            ArgumentNullException.ThrowIfNull(agentClient);
            ArgumentNullException.ThrowIfNull(statement);

            lock (gate)
            {
                foreach (PersonRequest request in requests)
                {
                    if (request.Status == PersonRequestStatus.Pending
                        && request.Kind == kind
                        && string.Equals(request.SessionId, sessionId, StringComparison.Ordinal)
                        && string.Equals(request.RequestedScope, requestedScope, StringComparison.Ordinal))
                    {
                        return request;
                    }
                }

                nextSequence++;
                string requestId = "prq-"
                    + createdAtMs.ToString(CultureInfo.InvariantCulture)
                    + "-"
                    + nextSequence.ToString(CultureInfo.InvariantCulture);
                PersonRequest created = new PersonRequest(
                    requestId,
                    kind,
                    sessionId,
                    agentClient,
                    requestedScope,
                    statement,
                    createdAtMs,
                    PersonRequestStatus.Pending,
                    null);

                requests.Add(created);
                byId[created.RequestId] = created;
                try
                {
                    Save();
                }
                catch (McpError)
                {
                    // A request that could not be persisted is not a request.
                    requests.Remove(created);
                    byId.Remove(created.RequestId);
                    throw;
                }

                return created;
            }
        }

        public PersonRequest? Get(string requestId)
        {
            ArgumentException.ThrowIfNullOrWhiteSpace(requestId);
            lock (gate)
            {
                return byId.TryGetValue(requestId, out PersonRequest? request) ? request : null;
            }
        }

        public IReadOnlyList<PersonRequest> Enumerate(PersonRequestStatus? status = null)
        {
            lock (gate)
            {
                List<PersonRequest> selected = new List<PersonRequest>();
                foreach (PersonRequest request in requests)
                {
                    if (status == null || request.Status == status.Value)
                    {
                        selected.Add(request);
                    }
                }

                return selected;
            }
        }

        public PersonRequest Resolve(
            string requestId,
            PersonRequestDecision decision,
            string resolvedBy,
            long resolvedAtMs)
        {
            ArgumentException.ThrowIfNullOrWhiteSpace(requestId);
            ArgumentException.ThrowIfNullOrWhiteSpace(resolvedBy);

            lock (gate)
            {
                if (!byId.TryGetValue(requestId, out PersonRequest? existing))
                {
                    throw new McpError.InvalidRequest("unknown person request " + requestId);
                }

                if (existing.Status != PersonRequestStatus.Pending)
                {
                    throw new McpError.InvalidRequest("person request " + requestId + " is already resolved");
                }

                PersonRequest resolved = existing with
                {
                    Status = decision == PersonRequestDecision.Grant
                        ? PersonRequestStatus.Granted
                        : PersonRequestStatus.Denied,
                    Resolution = new PersonRequestResolution(resolvedBy, resolvedAtMs, decision),
                };

                requests[requests.IndexOf(existing)] = resolved;
                byId[resolved.RequestId] = resolved;
                Save();
                return resolved;
            }
        }

        private void Load()
        {
            if (!persistent || !File.Exists(RequestsFilePath))
            {
                return;
            }

            string content;
            try
            {
                content = File.ReadAllText(RequestsFilePath, Encoding.UTF8);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                throw new McpError.Io(error);
            }

            JsonNode? parsed;
            try
            {
                parsed = JsonNode.Parse(content);
            }
            catch (Exception error)
            {
                throw new McpError.ParseError(error.Message);
            }

            if (parsed is not JsonObject document)
            {
                throw new McpError.ParseError("person request store must be a JSON object");
            }

            if (document["requests"] is not JsonArray stored)
            {
                return;
            }

            foreach (JsonNode? node in stored)
            {
                if (node is not JsonObject requestObject)
                {
                    throw new McpError.ParseError("person request entry must be a JSON object");
                }

                PersonRequest request = PersonRequest.FromJson(requestObject);
                requests.Add(request);
                byId[request.RequestId] = request;
                long sequence = SequenceOf(request.RequestId);
                if (sequence >= nextSequence)
                {
                    nextSequence = sequence + 1;
                }
            }
        }

        private void Save()
        {
            if (!persistent)
            {
                return;
            }

            string? parentDirectory = Path.GetDirectoryName(RequestsFilePath);
            string temporaryPath = RequestsFilePath + ".tmp";
            try
            {
                if (!string.IsNullOrEmpty(parentDirectory))
                {
                    Directory.CreateDirectory(parentDirectory);
                }

                JsonArray entries = new JsonArray();
                foreach (PersonRequest request in requests)
                {
                    entries.Add(request.ToValue());
                }

                JsonObject document = new JsonObject
                {
                    ["version"] = 1,
                    ["requests"] = entries,
                };

                File.WriteAllText(temporaryPath, document.ToJsonString(), Encoding.UTF8);
                File.Move(temporaryPath, RequestsFilePath, overwrite: true);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                TryDelete(temporaryPath);
                throw new McpError.Io(error);
            }
        }

        private static long SequenceOf(string requestId)
        {
            int separator = requestId.LastIndexOf('-');
            if (separator < 0)
            {
                return 0;
            }

            string tail = requestId.Substring(separator + 1);
            if (!long.TryParse(tail, NumberStyles.None, CultureInfo.InvariantCulture, out long sequence))
            {
                return 0;
            }

            return sequence;
        }

        private static void TryDelete(string path)
        {
            try
            {
                File.Delete(path);
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                // The store file itself is intact; a leftover temporary file is harmless.
            }
        }
    }
}
