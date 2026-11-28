using System;
using System.Collections.Generic;
using System.IO;
using Unitas.Editor.Mcp;

namespace Unitas.Editor.Tests.Core
{
    public static class PersonRequestStoreTests
    {
        public static void Run()
        {
            PendingAddPersistsAcrossRestart();
            StoreFileLivesOutsideProjectContent();
            AddIsIdempotentWhilePending();
            AnotherSessionOrScopeIsAnotherRequest();
            ResolveGrantsAndDenies();
            ResolvingTwiceOrUnknownIsRefused();
            ListFiltersByStatus();
            UnknownRequestIdIsNull();
            InMemoryStoreKeepsRequestsInMemory();
            AuditTaxonomyKnowsThePersonRequestKind();
            AuditPersonRequestOutcomesSurviveJson();
        }

        private static void PendingAddPersistsAcrossRestart()
        {
            string tempRoot = TempRoot("pending");
            string projectDir = Path.Combine(tempRoot, "project");
            string stateRoot = Path.Combine(tempRoot, "state");
            Directory.CreateDirectory(projectDir);
            Directory.CreateDirectory(stateRoot);
            try
            {
                PersonRequestStore first = PersonRequestStore.ForProject(projectDir, stateRoot);
                Check.That("person_request_store: a project store is persistent", first.IsPersistent);
                PersonRequest added = first.AddOrGetPending(
                    PersonRequestKind.ScopeGrant,
                    "session-1",
                    "agent-a",
                    "unity://project/scenes",
                    "please allow scene edits",
                    1_000L);

                Check.That(
                    "person_request_store: a pending add returns a request id",
                    !string.IsNullOrEmpty(added.RequestId));
                Check.That(
                    "person_request_store: a pending add starts pending",
                    added.Status == PersonRequestStatus.Pending);
                Check.Equal(
                    "person_request_store: a pending add keeps the session id",
                    "session-1",
                    added.SessionId);
                Check.Equal(
                    "person_request_store: a pending add keeps the requested scope",
                    "unity://project/scenes",
                    added.RequestedScope);
                Check.Equal(
                    "person_request_store: a pending add keeps the statement",
                    "please allow scene edits",
                    added.Statement);
                Check.That(
                    "person_request_store: a pending add keeps the creation timestamp",
                    added.CreatedAtMs == 1_000L);
                Check.That(
                    "person_request_store: a pending add carries no resolution",
                    added.Resolution == null);

                PersonRequestStore second = PersonRequestStore.ForProject(projectDir, stateRoot);
                PersonRequest? rehydrated = second.Get(added.RequestId);
                Check.That(
                    "person_request_store: the request survives a restart",
                    rehydrated != null);
                Check.That(
                    "person_request_store: the rehydrated request keeps its id",
                    rehydrated != null && rehydrated.RequestId == added.RequestId);
                Check.That(
                    "person_request_store: the rehydrated request is still pending",
                    rehydrated != null && rehydrated.Status == PersonRequestStatus.Pending);
                Check.Equal(
                    "person_request_store: the rehydrated request keeps the session id",
                    "session-1",
                    rehydrated?.SessionId ?? string.Empty);
                Check.Equal(
                    "person_request_store: the rehydrated request keeps the requested scope",
                    "unity://project/scenes",
                    rehydrated?.RequestedScope ?? string.Empty);
                Check.Equal(
                    "person_request_store: the rehydrated request keeps the statement",
                    "please allow scene edits",
                    rehydrated?.Statement ?? string.Empty);
                Check.That(
                    "person_request_store: the rehydrated request keeps the creation timestamp",
                    rehydrated != null && rehydrated.CreatedAtMs == 1_000L);
            }
            finally
            {
                Delete(tempRoot);
            }
        }

        private static void StoreFileLivesOutsideProjectContent()
        {
            string tempRoot = TempRoot("layout");
            string projectDir = Path.Combine(tempRoot, "project");
            string stateRoot = Path.Combine(tempRoot, "state");
            Directory.CreateDirectory(projectDir);
            Directory.CreateDirectory(stateRoot);
            try
            {
                PersonRequestStore store = PersonRequestStore.ForProject(projectDir, stateRoot);
                AuditStore auditStore = AuditStore.ForProject(projectDir, stateRoot);

                Check.That(
                    "person_request_store: the store file sits under the state root",
                    AuditStore.IsPathInsideDirectory(store.RequestsFilePath, stateRoot));
                Check.That(
                    "person_request_store: the store file is outside the project directory",
                    !AuditStore.IsPathInsideDirectory(store.RequestsFilePath, projectDir));
                Check.Equal(
                    "person_request_store: the store file shares the audit state directory",
                    Path.GetDirectoryName(auditStore.AuditFilePath) ?? string.Empty,
                    Path.GetDirectoryName(store.RequestsFilePath) ?? string.Empty);
                Check.Equal(
                    "person_request_store: the store file has the person request file name",
                    "person-requests.json",
                    Path.GetFileName(store.RequestsFilePath));

                store.AddOrGetPending(
                    PersonRequestKind.ScopeGrant,
                    "session-1",
                    "agent-a",
                    "unity://project/scenes",
                    "please allow scene edits",
                    2_000L);
                Check.That(
                    "person_request_store: the store file exists after an add",
                    File.Exists(store.RequestsFilePath));
                Check.Equal(
                    "person_request_store: nothing is written into the project directory",
                    0,
                    Directory.GetFileSystemEntries(projectDir).Length);
            }
            finally
            {
                Delete(tempRoot);
            }
        }

        private static void AddIsIdempotentWhilePending()
        {
            PersonRequestStore store = PersonRequestStore.InMemory();
            PersonRequest first = store.AddOrGetPending(
                PersonRequestKind.ScopeGrant,
                "session-1",
                "agent-a",
                "unity://project/scenes",
                "please allow scene edits",
                3_000L);
            PersonRequest again = store.AddOrGetPending(
                PersonRequestKind.ScopeGrant,
                "session-1",
                "agent-a",
                "unity://project/scenes",
                "a different statement",
                4_000L);

            Check.Equal(
                "person_request_store: a repeated pending add returns the same request id",
                first.RequestId,
                again.RequestId);
            Check.Equal(
                "person_request_store: a repeated pending add adds no second entry",
                1,
                store.Enumerate().Count);
            Check.That(
                "person_request_store: a repeated pending add keeps the original timestamp",
                again.CreatedAtMs == 3_000L);
        }

        private static void AnotherSessionOrScopeIsAnotherRequest()
        {
            PersonRequestStore store = PersonRequestStore.InMemory();
            PersonRequest baseRequest = store.AddOrGetPending(
                PersonRequestKind.ScopeGrant,
                "session-1",
                "agent-a",
                "unity://project/scenes",
                "please allow scene edits",
                5_000L);
            PersonRequest otherSession = store.AddOrGetPending(
                PersonRequestKind.ScopeGrant,
                "session-2",
                "agent-a",
                "unity://project/scenes",
                "please allow scene edits",
                5_000L);
            PersonRequest otherScope = store.AddOrGetPending(
                PersonRequestKind.ScopeGrant,
                "session-1",
                "agent-a",
                "unity://project/assets",
                "please allow scene edits",
                5_000L);

            Check.That(
                "person_request_store: another session is another request",
                baseRequest.RequestId != otherSession.RequestId);
            Check.That(
                "person_request_store: another scope is another request",
                baseRequest.RequestId != otherScope.RequestId);
            Check.Equal(
                "person_request_store: the store holds one request per key",
                3,
                store.Enumerate().Count);
        }

        private static void ResolveGrantsAndDenies()
        {
            string tempRoot = TempRoot("resolve");
            string projectDir = Path.Combine(tempRoot, "project");
            string stateRoot = Path.Combine(tempRoot, "state");
            Directory.CreateDirectory(projectDir);
            Directory.CreateDirectory(stateRoot);
            try
            {
                PersonRequestStore store = PersonRequestStore.ForProject(projectDir, stateRoot);
                PersonRequest grantable = store.AddOrGetPending(
                    PersonRequestKind.ScopeGrant,
                    "session-1",
                    "agent-a",
                    "unity://project/scenes",
                    "please allow scene edits",
                    6_000L);
                PersonRequest deniable = store.AddOrGetPending(
                    PersonRequestKind.Trust,
                    "session-2",
                    "agent-a",
                    "unity://project/assets",
                    "please trust me",
                    6_000L);

                PersonRequest granted = store.Resolve(
                    grantable.RequestId,
                    PersonRequestDecision.Grant,
                    "person",
                    7_000L);
                Check.That(
                    "person_request_store: a granted request is granted",
                    granted.Status == PersonRequestStatus.Granted);
                Check.That(
                    "person_request_store: a granted request carries a resolution",
                    granted.Resolution != null);
                Check.Equal(
                    "person_request_store: a granted request records who resolved it",
                    "person",
                    granted.Resolution?.ResolvedBy ?? string.Empty);
                Check.That(
                    "person_request_store: a granted request records the decision",
                    granted.Resolution?.Decision == PersonRequestDecision.Grant);
                Check.That(
                    "person_request_store: a granted request records the resolution time",
                    granted.Resolution?.ResolvedAtMs == 7_000L);
                Check.Equal(
                    "person_request_store: a granted request keeps its request id",
                    grantable.RequestId,
                    granted.RequestId);

                PersonRequest denied = store.Resolve(
                    deniable.RequestId,
                    PersonRequestDecision.Deny,
                    "person",
                    7_500L);
                Check.That(
                    "person_request_store: a denied request is denied",
                    denied.Status == PersonRequestStatus.Denied);
                Check.That(
                    "person_request_store: a denied request carries a resolution",
                    denied.Resolution != null);
                Check.Equal(
                    "person_request_store: a denied request records who resolved it",
                    "person",
                    denied.Resolution?.ResolvedBy ?? string.Empty);
                Check.That(
                    "person_request_store: a denied request records the decision",
                    denied.Resolution?.Decision == PersonRequestDecision.Deny);
                Check.That(
                    "person_request_store: a denied request records the resolution time",
                    denied.Resolution?.ResolvedAtMs == 7_500L);

                PersonRequest? fetched = store.Get(granted.RequestId);
                Check.That(
                    "person_request_store: a resolved request is still gettable",
                    fetched != null && fetched.RequestId == granted.RequestId);
                Check.That(
                    "person_request_store: a resolved request keeps its status when get",
                    fetched != null && fetched.Status == PersonRequestStatus.Granted);

                PersonRequestStore reopened = PersonRequestStore.ForProject(projectDir, stateRoot);
                PersonRequest? rehydrated = reopened.Get(granted.RequestId);
                Check.That(
                    "person_request_store: a resolution survives a restart",
                    rehydrated != null
                        && rehydrated.Status == PersonRequestStatus.Granted
                        && rehydrated.Resolution?.ResolvedBy == "person"
                        && rehydrated.Resolution?.Decision == PersonRequestDecision.Grant
                        && rehydrated.Resolution?.ResolvedAtMs == 7_000L);
            }
            finally
            {
                Delete(tempRoot);
            }
        }

        private static void ResolvingTwiceOrUnknownIsRefused()
        {
            PersonRequestStore store = PersonRequestStore.InMemory();
            PersonRequest request = store.AddOrGetPending(
                PersonRequestKind.ScopeGrant,
                "session-1",
                "agent-a",
                "unity://project/scenes",
                "please allow scene edits",
                8_000L);
            store.Resolve(request.RequestId, PersonRequestDecision.Grant, "person", 8_500L);

            bool refusedAgain = false;
            try
            {
                store.Resolve(request.RequestId, PersonRequestDecision.Deny, "person", 9_000L);
            }
            catch (McpError.InvalidRequest)
            {
                refusedAgain = true;
            }

            Check.That(
                "person_request_store: resolving a resolved request is refused",
                refusedAgain);
            Check.That(
                "person_request_store: a refused resolve leaves the status alone",
                store.Get(request.RequestId)?.Status == PersonRequestStatus.Granted);

            bool refusedUnknown = false;
            try
            {
                store.Resolve("prq-does-not-exist", PersonRequestDecision.Grant, "person", 9_000L);
            }
            catch (McpError.InvalidRequest)
            {
                refusedUnknown = true;
            }

            Check.That(
                "person_request_store: resolving an unknown request is refused",
                refusedUnknown);
        }

        private static void ListFiltersByStatus()
        {
            PersonRequestStore store = PersonRequestStore.InMemory();
            PersonRequest first = store.AddOrGetPending(
                PersonRequestKind.ScopeGrant,
                "session-1",
                "agent-a",
                "unity://project/scenes",
                "please allow scene edits",
                10_000L);
            PersonRequest second = store.AddOrGetPending(
                PersonRequestKind.Trust,
                "session-2",
                "agent-a",
                "unity://project/assets",
                "please trust me",
                10_000L);
            PersonRequest third = store.AddOrGetPending(
                PersonRequestKind.Confirmation,
                "session-3",
                "agent-a",
                "unity://project/settings",
                "please confirm",
                10_000L);
            store.Resolve(third.RequestId, PersonRequestDecision.Grant, "person", 10_500L);

            Check.Equal(
                "person_request_store: list returns every request",
                3,
                store.Enumerate().Count);
            Check.Equal(
                "person_request_store: list filters by pending status",
                2,
                store.Enumerate(PersonRequestStatus.Pending).Count);
            Check.Equal(
                "person_request_store: list filters by granted status",
                1,
                store.Enumerate(PersonRequestStatus.Granted).Count);
            Check.Equal(
                "person_request_store: list filters by denied status",
                0,
                store.Enumerate(PersonRequestStatus.Denied).Count);
            Check.That(
                "person_request_store: the pending list holds the pending requests",
                Holds(store.Enumerate(PersonRequestStatus.Pending), first.RequestId)
                    && Holds(store.Enumerate(PersonRequestStatus.Pending), second.RequestId)
                    && !Holds(store.Enumerate(PersonRequestStatus.Pending), third.RequestId));
            Check.That(
                "person_request_store: the granted list holds the granted request",
                Holds(store.Enumerate(PersonRequestStatus.Granted), third.RequestId));
        }

        private static void UnknownRequestIdIsNull()
        {
            PersonRequestStore store = PersonRequestStore.InMemory();
            Check.That(
                "person_request_store: an unknown request id is null",
                store.Get("prq-does-not-exist") == null);
        }

        private static void InMemoryStoreKeepsRequestsInMemory()
        {
            PersonRequestStore store = PersonRequestStore.InMemory();
            Check.That(
                "person_request_store: an in-memory store is not persistent",
                !store.IsPersistent);
            Check.That(
                "person_request_store: an in-memory store has no file path",
                string.IsNullOrEmpty(store.RequestsFilePath));

            PersonRequest request = store.AddOrGetPending(
                PersonRequestKind.ScopeGrant,
                "session-1",
                "agent-a",
                "unity://project/scenes",
                "please allow scene edits",
                11_000L);
            Check.That(
                "person_request_store: an in-memory store keeps the request",
                store.Get(request.RequestId) != null);
            Check.Equal(
                "person_request_store: an in-memory store lists the request",
                1,
                store.Enumerate().Count);
        }

        private static void AuditTaxonomyKnowsThePersonRequestKind()
        {
            Check.Equal(
                "person_request_store: the person request target kind maps to its string",
                "person-request",
                AuditTargetKinds.AsString(AuditTargetKind.PersonRequest));
            Check.That(
                "person_request_store: the person request target kind parses back",
                AuditTargetKinds.TryParse("person-request", out AuditTargetKind parsed)
                    && parsed == AuditTargetKind.PersonRequest);
            Check.Equal(
                "person_request_store: the tool target kind is unchanged",
                "tool",
                AuditTargetKinds.AsString(AuditTargetKind.Tool));
            Check.Equal(
                "person_request_store: the resource target kind is unchanged",
                "resource",
                AuditTargetKinds.AsString(AuditTargetKind.Resource));
            Check.Equal(
                "person_request_store: the grant target kind is unchanged",
                "grant",
                AuditTargetKinds.AsString(AuditTargetKind.Grant));
            Check.Equal(
                "person_request_store: the operation target kind is unchanged",
                "operation",
                AuditTargetKinds.AsString(AuditTargetKind.Operation));

            Check.Equal(
                "person_request_store: the requested person action status string",
                "requested-person-action",
                new AuditOutcome.RequestedPersonAction("prq-1-1").StatusString);
            Check.Equal(
                "person_request_store: the requested person action detail",
                "requested person action: prq-1-1",
                new AuditOutcome.RequestedPersonAction("prq-1-1").ToString());
            Check.Equal(
                "person_request_store: the person request resolved status string",
                "person-request-resolved",
                new AuditOutcome.PersonRequestResolved("prq-1-1", "grant").StatusString);
            Check.Equal(
                "person_request_store: the person request resolved detail",
                "person request prq-1-1 resolved: grant",
                new AuditOutcome.PersonRequestResolved("prq-1-1", "grant").ToString());
        }

        private static void AuditPersonRequestOutcomesSurviveJson()
        {
            SessionIdentity identity = new SessionIdentity("agent-a", "stdio", "person-1");
            AuditRecord requested = new AuditRecord(
                1,
                12_000L,
                "session-1",
                identity,
                AuditTargetKind.PersonRequest,
                "prq-1-1",
                Scope.ReadProject,
                new AuditOutcome.RequestedPersonAction("prq-1-1"),
                Array.Empty<string>());
            AuditRecord parsedRequested = AuditRecord.FromJson(requested.ToValue());
            Check.That(
                "person_request_store: the person request target kind survives json",
                parsedRequested.TargetKind == AuditTargetKind.PersonRequest);
            Check.Equal(
                "person_request_store: the requested person action status survives json",
                "requested-person-action",
                parsedRequested.Outcome.StatusString);
            Check.That(
                "person_request_store: the requested person action request id survives json",
                parsedRequested.Outcome is AuditOutcome.RequestedPersonAction action
                    && action.RequestId == "prq-1-1");

            AuditRecord resolved = new AuditRecord(
                2,
                13_000L,
                "session-1",
                identity,
                AuditTargetKind.PersonRequest,
                "prq-1-1",
                Scope.ReadProject,
                new AuditOutcome.PersonRequestResolved("prq-1-1", "grant"),
                Array.Empty<string>());
            AuditRecord parsedResolved = AuditRecord.FromJson(resolved.ToValue());
            Check.Equal(
                "person_request_store: the person request resolved status survives json",
                "person-request-resolved",
                parsedResolved.Outcome.StatusString);
            Check.That(
                "person_request_store: the person request resolved decision survives json",
                parsedResolved.Outcome is AuditOutcome.PersonRequestResolved resolution
                    && resolution.RequestId == "prq-1-1"
                    && resolution.Decision == "grant");

            Check.That(
                "person_request_store: the requested person action rebuilds from its detail",
                AuditOutcome.FromJson("requested-person-action", "requested person action: prq-1-1")
                    is AuditOutcome.RequestedPersonAction rebuilt
                    && rebuilt.RequestId == "prq-1-1");
            Check.That(
                "person_request_store: the person request resolved rebuilds from its detail",
                AuditOutcome.FromJson("person-request-resolved", "person request prq-1-1 resolved: grant")
                    is AuditOutcome.PersonRequestResolved rebuiltResolution
                    && rebuiltResolution.RequestId == "prq-1-1"
                    && rebuiltResolution.Decision == "grant");

            bool unknownOutcomeRefused = false;
            try
            {
                AuditOutcome.FromJson("not-a-real-outcome", "not-a-real-outcome");
            }
            catch (McpError.ParseError)
            {
                unknownOutcomeRefused = true;
            }

            Check.That(
                "person_request_store: an unknown audit outcome is a parse error",
                unknownOutcomeRefused);
        }

        private static bool Holds(IReadOnlyList<PersonRequest> requests, string requestId)
        {
            foreach (PersonRequest request in requests)
            {
                if (request.RequestId == requestId)
                {
                    return true;
                }
            }

            return false;
        }

        private static string TempRoot(string label)
        {
            return Path.Combine(
                Path.GetTempPath(),
                "unitas-person-request-" + label + "-" + Guid.NewGuid().ToString("N"));
        }

        private static void Delete(string tempRoot)
        {
            if (Directory.Exists(tempRoot))
            {
                Directory.Delete(tempRoot, true);
            }
        }
    }
}
