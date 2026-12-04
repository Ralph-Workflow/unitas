using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Editor.Mcp;
using Unitas.Editor.Scene;

namespace Unitas.Editor.Tests
{
    public static class PrefabToolsTests
    {
        private const string ScriptGuid = "30000000000000000000000000000002";
        private const string PrefabGuid = "40000000000000000000000000000001";
        private const string PrefabRelativePath = "Assets/Prefabs/Hero.prefab";
        private const string SceneRelativePath = "Assets/Scenes/Stage.unity";
        private const string OverridesSceneRelativePath = "Assets/Scenes/Overrides.unity";
        private const string SampleScene = "samples/marble-rush/Assets/Scenes/MarbleRush.unity";
        private const long StageFileId = 8000;

        public static void Run()
        {
            RegistersPrefabAttachComponentWithLeastPrivilegeScope();
            HoldsTheAttachUntilApprovedAndAppliesIt();
            RejectRestoresTheOriginalPrefabBytes();
            RefusesAnUnresolvableScriptIdentifier();
            RegistersThePrefabAuthoringTools();
            InstantiatesAPrefabIntoTheOpenScene();
            ListsTheTypedOverridesOfAnInstance();
            ListsTheStructuralOverridesOfAnInstance();
            AnInstanceWithoutOverridesHasAnEmptyOverrideSet();
            RefusesAnObjectThatIsNotAPrefabInstance();
            RevertsOnlyTheSelectedOverrides();
            AppliesTheSelectedOverridesToTheSourcePrefab();
            RefusesAMissingPrefabAsABrokenRelationship();
            RefusesAPrefabOutsideTheAssetsFolder();
            RefusesAParentThatIsAPrefabInstanceRoot();
            HoldsTheInstantiateUntilApproved();
            RefusesAnInstantiateWhoseReservedFileIdsWereTakenSinceTheHold();
            AStaleExpectedRevisionConflicts();
            AnAppliedInstantiateAdvancesTheSceneRevision();
            UndoesAndRedoesAnInstantiatedPrefab();
            UndoesARevertedOverride();
            UndoesAnAppliedPrefabAndRestoresTheSourceFile();
            TheChangeReviewRestoresTheSourcePrefabFile();
            RevertingAnAppliedInstantiateLeavesTheSceneAsItWas();
            RevertingAnAppliedApplyRestoresTheSourceAndTheInstance();
            AnUnrestorableChangeIsReported();
            ARejectedPrefabChangeReportsTheSceneItDidNotRestore();
            WritesTheGuidWiringLikeTheSampleScene();
        }

        private static void RegistersPrefabAttachComponentWithLeastPrivilegeScope()
        {
            using McpHost host = NewHost();
            ChangeSetStore store = new ChangeSetStore(host);
            PrefabTools.Register(host, store);

            Check.Equal("prefab: five prefab tools are registered", 5, host.ListTools().Count);
            Check.That("prefab: prefab.attach_component is registered", ScopeOf(host, "prefab.attach_component") != null);
            Check.That(
                "prefab: prefab.attach_component requires edit-content",
                Scope.EditContent == ScopeOf(host, "prefab.attach_component"));
        }

        private static void HoldsTheAttachUntilApprovedAndAppliesIt()
        {
            string project = CreateProject("attach-held");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                PrefabTools.Register(host, store);
                Driver driver = new Driver();
                RegisterDriver(host, driver);
                string session = NewEditingSession(host);

                string prefabRelative = "Assets/Prefabs/Hero.prefab";
                string prefabFile = Path.Combine(project, "Assets", "Prefabs", "Hero.prefab");
                byte[] originalBytes = File.ReadAllBytes(prefabFile);
                int tempFilesBefore = CountTempCopies();

                JsonNode envelope = host.CallTool(
                    session,
                    "prefab.attach_component",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = prefabRelative,
                        ["scriptPath"] = "Assets/Gameplay/ShieldBooster.cs",
                        ["targetObjectName"] = "HeroRoot",
                        ["fields"] = new JsonObject
                        {
                            ["ShieldPoints"] = "120",
                        },
                    });

                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal("prefab: the held attach reports pending review", "pending-review", content["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the held attach names the prefab", prefabRelative, content["prefabPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the held attach names the script", "Assets/Gameplay/ShieldBooster.cs", content["scriptPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the held attach names the script guid", ScriptGuid, content["guid"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the held attach names the target object", "HeroRoot", content["objectPath"]?.GetValue<string>() ?? string.Empty);
                string changeId = content["changeId"]?.GetValue<string>() ?? string.Empty;
                Check.Equal("prefab: the held attach reports one change set", 1, store.All.Count);
                Check.Equal("prefab: the held change set records one operation", 1, store.All[0].Operations.Count);
                Check.Equal(
                    "prefab: the held operation names the prefab path",
                    prefabRelative,
                    store.All[0].Operations[0]["path"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "prefab: the held operation names the tool",
                    "prefab.attach_component",
                    store.All[0].Operations[0]["tool"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "prefab: the held operation is utf-8 text",
                    "utf-8",
                    store.All[0].Operations[0]["encoding"]?.GetValue<string>() ?? string.Empty);
                Check.That("prefab: the held attach leaves the prefab unchanged", ByteArraysEqual(originalBytes, File.ReadAllBytes(prefabFile)));
                Check.That("prefab: the held attach leaves no temp copy behind", CountTempCopies() <= tempFilesBefore);

                foreach (ChangeItem item in store.Get(changeId).Items)
                {
                    string itemId = item.Id;
                    Drive(host, session, driver, () => store.AcceptItem(changeId, itemId).ToValue());
                }

                Drive(host, session, driver, () => store.Approve(changeId).ToValue());

                string applied = File.ReadAllText(prefabFile);
                Check.That("prefab: the approved attach writes the component document", applied.Contains("--- !u!114 &", StringComparison.Ordinal));
                Check.That(
                    "prefab: the approved attach names the script guid",
                    applied.Contains("guid: " + ScriptGuid, StringComparison.Ordinal));
                Check.That(
                    "prefab: the approved attach writes the serialized field",
                    applied.Contains("ShieldPoints: 120", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RejectRestoresTheOriginalPrefabBytes()
        {
            string project = CreateProject("attach-reject");
            try
            {
                using McpHost host = new McpHost(new FixedClock(7_000), PersonCredential.FromToken("person-token"));
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                PrefabTools.Register(host, store);
                Driver driver = new Driver();
                RegisterDriver(host, driver);
                host.OpenProject(project);
                string session = NewEditingSession(host);

                string prefabFile = Path.Combine(project, "Assets", "Prefabs", "Hero.prefab");
                byte[] originalBytes = File.ReadAllBytes(prefabFile);

                JsonNode envelope = host.CallTool(
                    session,
                    "prefab.attach_component",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = "Assets/Prefabs/Hero.prefab",
                        ["scriptPath"] = "Assets/Gameplay/ShieldBooster.cs",
                    });
                JsonObject content = (JsonObject)envelope["content"]!;
                Check.Equal("prefab: the auto-applied attach reports attached", "attached", content["status"]?.GetValue<string>() ?? string.Empty);
                Check.That("prefab: the auto-applied attach changed the prefab", !ByteArraysEqual(originalBytes, File.ReadAllBytes(prefabFile)));

                string changeId = content["changeId"]?.GetValue<string>() ?? string.Empty;
                Drive(host, session, driver, () => store.Reject(changeId, "revert attached component").ToValue());

                Check.That("prefab: the rejected attach restores the original bytes", ByteArraysEqual(originalBytes, File.ReadAllBytes(prefabFile)));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RefusesAnUnresolvableScriptIdentifier()
        {
            string project = CreateProject("attach-missing-script");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                PrefabTools.Register(host, store);
                string session = NewEditingSession(host);

                string prefabFile = Path.Combine(project, "Assets", "Prefabs", "Hero.prefab");
                byte[] originalBytes = File.ReadAllBytes(prefabFile);

                McpError? error = null;
                try
                {
                    host.CallTool(
                        session,
                        "prefab.attach_component",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["prefabPath"] = "Assets/Prefabs/Hero.prefab",
                            ["scriptPath"] = "Assets/Gameplay/Missing.cs",
                        });
                }
                catch (McpError failure)
                {
                    error = failure;
                }

                Check.That("prefab: an unresolvable script is a clean McpError", error is McpError.InvalidRequest);
                Check.That(
                    "prefab: the refusal names the missing script",
                    error != null && error.Message.Contains("Missing.cs", StringComparison.Ordinal));
                Check.Equal("prefab: the refused attach recorded no change set", 0, store.All.Count);
                Check.That("prefab: the refused attach leaves the prefab unchanged", ByteArraysEqual(originalBytes, File.ReadAllBytes(prefabFile)));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RegistersThePrefabAuthoringTools()
        {
            using McpHost host = NewHost();
            ChangeSetStore store = new ChangeSetStore(host);
            PrefabTools.Register(host, store);

            Check.That("prefab: prefab.instantiate is registered", ScopeOf(host, "prefab.instantiate") != null);
            Check.That("prefab: prefab.overrides.list is registered", ScopeOf(host, "prefab.overrides.list") != null);
            Check.That("prefab: prefab.overrides.revert is registered", ScopeOf(host, "prefab.overrides.revert") != null);
            Check.That("prefab: prefab.apply is registered", ScopeOf(host, "prefab.apply") != null);
            Check.That(
                "prefab: prefab.instantiate requires edit-content",
                Scope.EditContent == ScopeOf(host, "prefab.instantiate"));
            Check.That(
                "prefab: prefab.overrides.list requires read-project",
                Scope.ReadProject == ScopeOf(host, "prefab.overrides.list"));
            Check.That(
                "prefab: prefab.overrides.revert requires edit-content",
                Scope.EditContent == ScopeOf(host, "prefab.overrides.revert"));
            Check.That(
                "prefab: prefab.apply requires edit-content",
                Scope.EditContent == ScopeOf(host, "prefab.apply"));
        }

        private static void InstantiatesAPrefabIntoTheOpenScene()
        {
            string project = CreatePrefabProject("instantiate");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                JsonNode created = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["name"] = "Hero_1",
                        ["position"] = new JsonArray(1.5, 0.0, -2.0),
                    });

                JsonObject content = (JsonObject)created["content"]!;
                Check.Equal("prefab: the instantiate reports applied", "applied", content["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the instantiate names the source prefab", PrefabRelativePath, content["prefabPath"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the instantiate names the source guid", PrefabGuid, content["sourceGuid"]?.GetValue<string>() ?? string.Empty);
                long instanceFileId = content["fileId"]?.GetValue<long>() ?? 0;
                long gameObjectFileId = content["gameObjectFileId"]?.GetValue<long>() ?? 0;
                Check.That("prefab: the instantiate reports the instance file id", instanceFileId != 0);
                Check.That("prefab: the instantiate reports the instance object file id", gameObjectFileId != 0);

                host.CallTool(session, "scene.save", new JsonObject());
                host.CallTool(
                    session,
                    "scene.open",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = SceneRelativePath,
                    });

                SceneDocument document = SceneDocument.Open(SceneFile(project));
                SceneObject instance = document.Find(gameObjectFileId);
                Check.Equal("prefab: the reopened scene holds the instance object", "Hero_1", instance.Name);
                Check.Equal("prefab: the instance object hangs under the stage", (int)StageFileId, (int)instance.ParentFileId);
                SceneInspection inspection = document.Inspect(gameObjectFileId);
                Check.Equal("prefab: the instance object keeps the requested position", "{x: 1.5, y: 0, z: -2}", inspection.Position);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void ListsTheTypedOverridesOfAnInstance()
        {
            string project = CreatePrefabProject("overrides");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                long instanceFileId = InstantiateHero(host, session, project, "Hero_1");

                JsonNode list = host.CallTool(
                    session,
                    "prefab.overrides.list",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                    });

                JsonObject content = (JsonObject)list["content"]!;
                Check.Equal("prefab: the override list names the source prefab", PrefabRelativePath, content["sourcePrefab"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the override list names the source guid", PrefabGuid, content["sourceGuid"]?.GetValue<string>() ?? string.Empty);
                JsonArray? overrides = content["overrides"] as JsonArray;
                Check.Equal("prefab: the instance holds three overrides", 3, overrides?.Count ?? 0);
                Check.Equal("prefab: the name override names the source value", "Hero", OverrideField(overrides, "m_Name", "sourceValue"));
                Check.Equal("prefab: the name override names the instance value", "Hero_1", OverrideField(overrides, "m_Name", "instanceValue"));
                Check.Equal("prefab: the name override is a property override", "property", OverrideField(overrides, "m_Name", "kind"));
                Check.Equal("prefab: the position override names the instance value", "1.5", OverrideField(overrides, "m_LocalPosition.x", "instanceValue"));
                Check.Equal("prefab: the position override names the source value", "0", OverrideField(overrides, "m_LocalPosition.x", "sourceValue"));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void ListsTheStructuralOverridesOfAnInstance()
        {
            string project = CreatePrefabProject("structural-overrides");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                host.CallTool(
                    session,
                    "scene.open",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["path"] = OverridesSceneRelativePath,
                    });

                JsonNode list = host.CallTool(
                    session,
                    "prefab.overrides.list",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = 8002,
                    });

                JsonArray? overrides = ((JsonObject)list["content"]!)["overrides"] as JsonArray;
                Check.Equal("prefab: the instance holds five overrides", 5, overrides?.Count ?? 0);
                Check.Equal("prefab: the property override is typed", "property", OverrideField(overrides, "m_Name", "kind"));
                Check.Equal("prefab: the removed source component is typed", "removed-source-component", OverrideField(overrides, "removedComponent:11400000", "kind"));
                Check.Equal("prefab: the removed source child is typed", "removed-source-child", OverrideField(overrides, "removedChild:2400001", "kind"));
                Check.Equal("prefab: the added component is typed", "added-component", OverrideField(overrides, "addedComponent:8100", "kind"));
                Check.Equal("prefab: the added child is typed", "added-child", OverrideField(overrides, "addedChild:8101", "kind"));
                Check.Equal("prefab: the removed source component names the source value", "MonoBehaviour", OverrideField(overrides, "removedComponent:11400000", "sourceValue"));
                Check.Equal("prefab: the removed source child names the source value", "HeroVisual", OverrideField(overrides, "removedChild:2400001", "sourceValue"));
                Check.Equal("prefab: the added child names the instance value", "HeroExtra", OverrideField(overrides, "addedChild:8101", "instanceValue"));

                JsonNode applied = host.CallTool(
                    session,
                    "prefab.apply",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = 8002,
                        ["paths"] = new JsonArray("removedComponent:11400000"),
                    });
                Check.Equal(
                    "prefab: the structural apply reports applied",
                    "applied",
                    ((JsonObject)applied["content"]!)["status"]?.GetValue<string>() ?? string.Empty);

                SceneDocument source = SceneDocument.Open(PrefabFile(project));
                Check.Equal(
                    "prefab: the apply removes the component from the source",
                    1,
                    source.Find(2400000).ComponentFileIds.Count);

                JsonNode afterApply = host.CallTool(
                    session,
                    "prefab.overrides.list",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = 8002,
                    });
                JsonArray? remaining = ((JsonObject)afterApply["content"]!)["overrides"] as JsonArray;
                Check.Equal(
                    "prefab: the apply clears the applied override",
                    4,
                    remaining?.Count ?? 0);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void AnInstanceWithoutOverridesHasAnEmptyOverrideSet()
        {
            string project = CreatePrefabProject("empty-overrides");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                JsonNode created = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                    });
                long instanceFileId = ((JsonObject)created["content"]!)["fileId"]?.GetValue<long>() ?? 0;

                JsonNode list = host.CallTool(
                    session,
                    "prefab.overrides.list",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                    });

                JsonArray? overrides = ((JsonObject)list["content"]!)["overrides"] as JsonArray;
                Check.That("prefab: an instance without overrides lists an empty set", overrides != null && overrides.Count == 0);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RefusesAnObjectThatIsNotAPrefabInstance()
        {
            string project = CreatePrefabProject("not-an-instance");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                McpError? refused = null;
                try
                {
                    host.CallTool(
                        session,
                        "prefab.overrides.list",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["fileId"] = StageFileId,
                        });
                }
                catch (McpError failure)
                {
                    refused = failure;
                }

                Check.That("prefab: a plain object is refused by the override list", refused != null);
                Check.That(
                    "prefab: the refusal names the file id",
                    refused != null && refused.Message.Contains("8000", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RevertsOnlyTheSelectedOverrides()
        {
            string project = CreatePrefabProject("revert");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                long instanceFileId = InstantiateHero(host, session, project, "Hero_1");
                long gameObjectFileId = GameObjectFileIdOf(host, session, "Hero_1");

                JsonNode reverted = host.CallTool(
                    session,
                    "prefab.overrides.revert",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                        ["paths"] = new JsonArray("m_Name"),
                    });

                JsonObject content = (JsonObject)reverted["content"]!;
                Check.Equal("prefab: the revert reports applied", "applied", content["status"]?.GetValue<string>() ?? string.Empty);
                JsonArray? revertedPaths = content["revertedPaths"] as JsonArray;
                Check.Equal("prefab: the revert names the reverted path", 1, revertedPaths?.Count ?? 0);
                Check.Equal("prefab: the revert names the reverted path", "m_Name", revertedPaths?[0]?.GetValue<string>() ?? string.Empty);

                JsonNode list = host.CallTool(
                    session,
                    "prefab.overrides.list",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                    });
                JsonArray? overrides = ((JsonObject)list["content"]!)["overrides"] as JsonArray;
                Check.Equal("prefab: the revert keeps the other overrides", 2, overrides?.Count ?? 0);
                Check.Equal("prefab: the revert drops the name override", string.Empty, OverrideField(overrides, "m_Name", "instanceValue"));

                host.CallTool(session, "scene.save", new JsonObject());
                SceneDocument document = SceneDocument.Open(SceneFile(project));
                Check.Equal("prefab: the reverted instance takes the source name again", "Hero", document.Find(gameObjectFileId).Name);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void AppliesTheSelectedOverridesToTheSourcePrefab()
        {
            string project = CreatePrefabProject("apply");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                long instanceFileId = InstantiateHero(host, session, project, "Hero_1");

                JsonNode applied = host.CallTool(
                    session,
                    "prefab.apply",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                        ["paths"] = new JsonArray("m_Name"),
                    });

                JsonObject content = (JsonObject)applied["content"]!;
                Check.Equal("prefab: the apply reports applied", "applied", content["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the apply names the source prefab", PrefabRelativePath, content["sourcePrefab"]?.GetValue<string>() ?? string.Empty);
                Check.That(
                    "prefab: the apply names the sibling instances",
                    (content["siblingInstances"]?.GetValue<string>() ?? string.Empty).Contains("next load", StringComparison.Ordinal));

                SceneDocument source = SceneDocument.Open(PrefabFile(project));
                Check.Equal("prefab: the apply writes the source prefab", "Hero_1", source.Find(2400000).Name);

                JsonNode list = host.CallTool(
                    session,
                    "prefab.overrides.list",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                    });
                JsonArray? overrides = ((JsonObject)list["content"]!)["overrides"] as JsonArray;
                Check.Equal("prefab: the apply clears the applied override", 2, overrides?.Count ?? 0);
                Check.Equal("prefab: the apply clears the applied override", string.Empty, OverrideField(overrides, "m_Name", "instanceValue"));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RefusesAMissingPrefabAsABrokenRelationship()
        {
            string project = CreatePrefabProject("missing-prefab");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                McpError? refused = null;
                try
                {
                    host.CallTool(
                        session,
                        "prefab.instantiate",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["prefabPath"] = "Assets/Prefabs/Missing.prefab",
                            ["parentFileId"] = StageFileId,
                        });
                }
                catch (McpError failure)
                {
                    refused = failure;
                }

                Check.That("prefab: a missing prefab is refused", refused != null);
                Check.That(
                    "prefab: the refusal names the missing prefab",
                    refused != null && refused.Message.Contains("Missing.prefab", StringComparison.Ordinal));
                Check.That(
                    "prefab: the refusal names the broken relationship",
                    refused != null && refused.Message.Contains("broken", StringComparison.OrdinalIgnoreCase));
                Check.Equal("prefab: the refused instantiate staged nothing", 0, store.All.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RefusesAParentThatIsAPrefabInstanceRoot()
        {
            string project = CreatePrefabProject("instance-root-parent");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                JsonNode created = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["name"] = "Hero_1",
                    });

                long rootObjectFileId = ((JsonObject)created["content"]!)["gameObjectFileId"]?.GetValue<long>() ?? 0;
                Check.That("prefab: the first instance has an object", rootObjectFileId != 0);

                McpError? refused = null;
                try
                {
                    host.CallTool(
                        session,
                        "prefab.instantiate",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["prefabPath"] = PrefabRelativePath,
                            ["parentFileId"] = rootObjectFileId,
                            ["name"] = "Hero_2",
                        });
                }
                catch (McpError failure)
                {
                    refused = failure;
                }

                Check.That("prefab: a prefab instance root is refused as a parent", refused != null);
                Check.That(
                    "prefab: the refusal names the instance root",
                    refused != null && refused.Message.Contains("prefab instance root", StringComparison.Ordinal));
                Check.Equal("prefab: the refused instantiate staged nothing", 1, store.All.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RefusesAPrefabOutsideTheAssetsFolder()
        {
            string project = CreatePrefabProject("outside-assets");
            try
            {
                string outside = Path.Combine(project, "Packages", "Prefabs");
                Directory.CreateDirectory(outside);
                File.Copy(FixturePath("Hero.prefab"), Path.Combine(outside, "Outside.prefab"));
                File.Copy(FixturePath("Hero.prefab.meta"), Path.Combine(outside, "Outside.prefab.meta"));

                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                McpError? refused = null;
                try
                {
                    host.CallTool(
                        session,
                        "prefab.instantiate",
                        new JsonObject
                        {
                            ["projectPath"] = project,
                            ["prefabPath"] = "Packages/Prefabs/Outside.prefab",
                            ["parentFileId"] = StageFileId,
                        });
                }
                catch (McpError failure)
                {
                    refused = failure;
                }

                Check.That("prefab: a prefab outside Assets is refused", refused != null);
                Check.That(
                    "prefab: the refusal names the unresolvable source",
                    refused != null && refused.Message.Contains("Assets", StringComparison.Ordinal));
                Check.Equal("prefab: the refused instantiate staged nothing", 0, store.All.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void HoldsTheInstantiateUntilApproved()
        {
            string project = CreatePrefabProject("held");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                JsonNode held = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["name"] = "Hero_Held",
                    });

                JsonObject content = (JsonObject)held["content"]!;
                Check.Equal("prefab: the held instantiate reports pending review", "pending-review", content["status"]?.GetValue<string>() ?? string.Empty);
                string changeId = content["changeId"]?.GetValue<string>() ?? string.Empty;
                Check.That("prefab: the held instantiate names its change set", changeId.Length > 0);
                Check.Equal("prefab: the held instantiate records one change set", 1, store.All.Count);

                JsonNode hierarchy = host.CallTool(session, "scene.hierarchy", new JsonObject());
                Check.That(
                    "prefab: the held instantiate leaves the scene alone",
                    NameOf(hierarchy, content["gameObjectFileId"]?.GetValue<long>() ?? 0).Length == 0);

                Driver driver = new Driver();
                RegisterDriver(host, driver);
                foreach (ChangeItem item in store.Get(changeId).Items)
                {
                    string itemId = item.Id;
                    Drive(host, session, driver, () => store.AcceptItem(changeId, itemId).ToValue());
                }

                Drive(host, session, driver, () => store.Approve(changeId).ToValue());

                JsonNode afterApproval = host.CallTool(session, "scene.hierarchy", new JsonObject());
                Check.Equal(
                    "prefab: the approved instantiate lands in the scene",
                    "Hero_Held",
                    NameOf(afterApproval, content["gameObjectFileId"]?.GetValue<long>() ?? 0));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RefusesAnInstantiateWhoseReservedFileIdsWereTakenSinceTheHold()
        {
            string project = CreatePrefabProject("taken-ids");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                JsonNode held = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["name"] = "Hero_Taken",
                    });
                JsonObject content = (JsonObject)held["content"]!;
                string instantiateChangeId = content["changeId"]?.GetValue<string>() ?? string.Empty;
                long instanceFileId = content["fileId"]?.GetValue<long>() ?? 0;

                JsonNode created = host.CallTool(
                    session,
                    "scene.create_object",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["name"] = "Squatter",
                    });
                string createChangeId = ((JsonObject)created["content"]!)["changeId"]?.GetValue<string>() ?? string.Empty;

                Driver driver = new Driver();
                RegisterDriver(host, driver);
                foreach (ChangeItem item in store.Get(createChangeId).Items)
                {
                    string itemId = item.Id;
                    Drive(host, session, driver, () => store.AcceptItem(createChangeId, itemId).ToValue());
                }
                Drive(host, session, driver, () => store.Approve(createChangeId).ToValue());

                long squatterFileId = GameObjectFileIdOf(host, session, "Squatter");
                Check.That(
                    "prefab: the squatter took a file id inside the reserved block",
                    squatterFileId > 0 && squatterFileId < instanceFileId);

                foreach (ChangeItem item in store.Get(instantiateChangeId).Items)
                {
                    string itemId = item.Id;
                    Drive(host, session, driver, () => store.AcceptItem(instantiateChangeId, itemId).ToValue());
                }

                McpError? error = null;
                try
                {
                    Drive(host, session, driver, () => store.Approve(instantiateChangeId).ToValue());
                }
                catch (McpError failure)
                {
                    error = failure;
                }

                Check.That(
                    "prefab: the refused apply names the taken file id",
                    error != null && error.Message.Contains(squatterFileId.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal));
                Check.That(
                    "prefab: the refused instantiate did not apply",
                    store.Get(instantiateChangeId).Status == ChangeSetStatus.Pending);
                Check.That(
                    "prefab: the refused instance did not land",
                    GameObjectFileIdOf(host, session, "Hero_Taken") == 0);

                host.CallTool(session, "scene.save", new JsonObject());
                Check.That(
                    "prefab: the scene keeps one file id per document",
                    !HasDuplicateFileIds(File.ReadAllText(SceneFile(project))));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static bool HasDuplicateFileIds(string sceneText)
        {
            HashSet<string> seen = new HashSet<string>(StringComparer.Ordinal);
            foreach (string line in sceneText.Split('\n'))
            {
                string trimmed = line.Trim();
                if (!trimmed.StartsWith("--- !u!", StringComparison.Ordinal))
                {
                    continue;
                }

                int marker = trimmed.IndexOf('&', StringComparison.Ordinal);
                if (marker < 0)
                {
                    continue;
                }

                if (!seen.Add(trimmed.Substring(marker + 1).Trim()))
                {
                    return true;
                }
            }

            return false;
        }

        private static void AStaleExpectedRevisionConflicts()
        {
            string project = CreatePrefabProject("conflict");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                host.CallTool(
                    session,
                    "scene.set_property",
                    new JsonObject
                    {
                        ["fileId"] = StageFileId,
                        ["path"] = "m_Name",
                        ["value"] = "Stage Renamed",
                    });

                JsonNode conflict = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["expected_revision"] = 1,
                    });

                JsonObject content = (JsonObject)conflict["content"]!;
                Check.Equal("prefab: a stale write reports a conflict", "conflict", content["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal("prefab: the conflict names the expected revision", 1, (int)(content["expectedRevision"]?.GetValue<long>() ?? 0));
                Check.Equal("prefab: the conflict names the current revision", 2, (int)(content["currentRevision"]?.GetValue<long>() ?? 0));
                Check.Equal("prefab: the stale write staged nothing", 1, store.All.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void AnAppliedInstantiateAdvancesTheSceneRevision()
        {
            string project = CreatePrefabProject("revision");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                long before = RevisionOf(host, session);
                JsonNode created = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["name"] = "Hero_1",
                    });

                JsonObject content = (JsonObject)created["content"]!;
                Check.That("prefab: the payload revision is a number", content["revision"] is JsonValue);
                Check.Equal(
                    "prefab: the applied instantiate advances the scene revision",
                    (int)before + 1,
                    (int)RevisionOf(host, session));
                Check.Equal(
                    "prefab: the applied instantiate reports the new revision",
                    (int)before + 1,
                    (int)(content["revision"]?.GetValue<long>() ?? 0));

                JsonNode conflict = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["name"] = "Hero_2",
                        ["expected_revision"] = before,
                    });

                JsonObject conflictContent = (JsonObject)conflict["content"]!;
                Check.Equal(
                    "prefab: a stale write after the instantiate conflicts",
                    "conflict",
                    conflictContent["status"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "prefab: the conflict names the current revision",
                    (int)before + 1,
                    (int)(conflictContent["currentRevision"]?.GetValue<long>() ?? 0));
                Check.Equal(
                    "prefab: the conflict changes nothing",
                    (int)before + 1,
                    (int)RevisionOf(host, session));
                Check.Equal("prefab: the conflict stages nothing", 1, store.All.Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void UndoesAndRedoesAnInstantiatedPrefab()
        {
            string project = CreatePrefabProject("undo-instantiate");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                JsonNode created = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["name"] = "Hero_1",
                    });
                long gameObjectFileId = ((JsonObject)created["content"]!)["gameObjectFileId"]?.GetValue<long>() ?? 0;
                Check.Equal(
                    "prefab: the instance is in the scene",
                    "Hero_1",
                    NameOf(host.CallTool(session, "scene.hierarchy", new JsonObject()), gameObjectFileId));

                host.CallTool(session, "editor.undo", new JsonObject());
                Check.Equal(
                    "prefab: the undo takes the instance out of the scene",
                    string.Empty,
                    NameOf(host.CallTool(session, "scene.hierarchy", new JsonObject()), gameObjectFileId));

                host.CallTool(session, "editor.redo", new JsonObject());
                Check.Equal(
                    "prefab: the redo puts the instance back",
                    "Hero_1",
                    NameOf(host.CallTool(session, "scene.hierarchy", new JsonObject()), gameObjectFileId));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void UndoesARevertedOverride()
        {
            string project = CreatePrefabProject("undo-revert");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                long instanceFileId = InstantiateHero(host, session, project, "Hero_1");
                long gameObjectFileId = GameObjectFileIdOf(host, session, "Hero_1");

                host.CallTool(
                    session,
                    "prefab.overrides.revert",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                        ["paths"] = new JsonArray("m_Name"),
                    });
                Check.Equal(
                    "prefab: the revert takes the source name again",
                    "Hero",
                    NameOf(host.CallTool(session, "scene.hierarchy", new JsonObject()), gameObjectFileId));

                host.CallTool(session, "editor.undo", new JsonObject());
                Check.Equal(
                    "prefab: the undo brings the reverted override back",
                    "Hero_1",
                    NameOf(host.CallTool(session, "scene.hierarchy", new JsonObject()), gameObjectFileId));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void UndoesAnAppliedPrefabAndRestoresTheSourceFile()
        {
            string project = CreatePrefabProject("undo-apply");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                string prefabBefore = File.ReadAllText(PrefabFile(project));
                long instanceFileId = InstantiateHero(host, session, project, "Hero_1");

                host.CallTool(
                    session,
                    "prefab.apply",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                        ["paths"] = new JsonArray("m_Name"),
                    });
                Check.Equal(
                    "prefab: the apply writes the source prefab",
                    "Hero_1",
                    SceneDocument.Open(PrefabFile(project)).Find(2400000).Name);

                host.CallTool(session, "editor.undo", new JsonObject());
                Check.Equal(
                    "prefab: the undo restores the source prefab file",
                    prefabBefore,
                    File.ReadAllText(PrefabFile(project)));

                JsonNode list = host.CallTool(
                    session,
                    "prefab.overrides.list",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                    });
                JsonArray? overrides = ((JsonObject)list["content"]!)["overrides"] as JsonArray;
                Check.Equal("prefab: the undo brings the overrides back", 3, overrides?.Count ?? 0);
                Check.Equal(
                    "prefab: the undo brings the name override back",
                    "Hero_1",
                    OverrideField(overrides, "m_Name", "instanceValue"));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void TheChangeReviewRestoresTheSourcePrefabFile()
        {
            string project = CreatePrefabProject("change-review");
            try
            {
                using McpHost host = new McpHost(new FixedClock(9_000), PersonCredential.FromToken("person-token"));
                ChangeSetStore store = new ChangeSetStore(host);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                ChangeReviewTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                string personSession = host.CreateSession(new SessionIdentity("person-ui", "http", "person-1"));
                OpenStageScene(host, session, project);

                string prefabBefore = File.ReadAllText(PrefabFile(project));

                JsonNode held = host.CallTool(
                    session,
                    "prefab.instantiate",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["prefabPath"] = PrefabRelativePath,
                        ["parentFileId"] = StageFileId,
                        ["name"] = "Hero_1",
                    });
                JsonObject heldContent = (JsonObject)held["content"]!;
                long instanceFileId = heldContent["fileId"]?.GetValue<long>() ?? 0;
                ApproveChange(host, personSession, heldContent["changeId"]?.GetValue<string>() ?? string.Empty);

                JsonNode applied = host.CallTool(
                    session,
                    "prefab.apply",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                        ["paths"] = new JsonArray("m_Name"),
                    });
                JsonObject appliedContent = (JsonObject)applied["content"]!;
                string changeId = appliedContent["changeId"]?.GetValue<string>() ?? string.Empty;

                JsonObject operation = (JsonObject)store.Get(changeId).Operations[0];
                Check.Equal(
                    "prefab: the apply records the source prefab path",
                    PrefabRelativePath,
                    operation["path"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "prefab: the apply records the previous source text",
                    prefabBefore,
                    operation["before"]?.GetValue<string>() ?? string.Empty);

                ApproveChange(host, personSession, changeId);
                Check.Equal(
                    "prefab: the approved apply writes the source prefab",
                    "Hero_1",
                    SceneDocument.Open(PrefabFile(project)).Find(2400000).Name);
                Check.That(
                    "prefab: the approved apply records the new source text",
                    (store.Get(changeId).Operations[0]["after"]?.GetValue<string>() ?? string.Empty)
                        .Contains("m_Name: Hero_1", StringComparison.Ordinal));

                JsonNode reverted = host.CallTool(
                    personSession,
                    "changes.revert",
                    new JsonObject
                    {
                        ["id"] = changeId,
                        ["personCredential"] = "person-token",
                    });
                JsonObject restore = (JsonObject)((JsonObject)reverted["content"]!)["restore"]!;
                Check.Equal(
                    "prefab: the change review restores the source prefab file",
                    prefabBefore,
                    File.ReadAllText(PrefabFile(project)));
                Check.Equal(
                    "prefab: the change review reports the restored file",
                    PrefabRelativePath,
                    restore["restoredPaths"]?[0]?.GetValue<string>() ?? string.Empty);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RevertingAnAppliedInstantiateLeavesTheSceneAsItWas()
        {
            string project = CreatePrefabProject("revert-instantiate");
            try
            {
                using McpHost host = NewReviewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                ChangeReviewTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                string personSession = host.CreateSession(new SessionIdentity("person-ui", "http", "person-1"));
                OpenStageScene(host, session, project);

                JsonObject held = InstantiateHeld(host, session, project, "Hero_1");
                long gameObjectFileId = held["gameObjectFileId"]?.GetValue<long>() ?? 0;
                string changeId = held["changeId"]?.GetValue<string>() ?? string.Empty;
                ApproveChange(host, personSession, changeId);
                Check.Equal(
                    "prefab: the approved instantiate puts the instance in the scene",
                    "Hero_1",
                    NameOf(host.CallTool(session, "scene.hierarchy", new JsonObject()), gameObjectFileId));

                JsonObject restore = RevertChangeSet(host, personSession, changeId);
                Check.Equal(
                    "prefab: the revert takes the instance out of the scene",
                    string.Empty,
                    NameOf(host.CallTool(session, "scene.hierarchy", new JsonObject()), gameObjectFileId));
                Check.That(
                    "prefab: the revert reports the scene as restored",
                    PathListed(restore["restoredPaths"], SceneRelativePath));
                Check.Equal(
                    "prefab: the revert reports nothing unrestored",
                    0,
                    ((JsonArray)restore["unrestoredPaths"]!).Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void RevertingAnAppliedApplyRestoresTheSourceAndTheInstance()
        {
            string project = CreatePrefabProject("revert-apply");
            try
            {
                using McpHost host = NewReviewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                ChangeReviewTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                string personSession = host.CreateSession(new SessionIdentity("person-ui", "http", "person-1"));
                OpenStageScene(host, session, project);

                string prefabBefore = File.ReadAllText(PrefabFile(project));
                JsonObject held = InstantiateHeld(host, session, project, "Hero_1");
                long instanceFileId = held["fileId"]?.GetValue<long>() ?? 0;
                ApproveChange(host, personSession, held["changeId"]?.GetValue<string>() ?? string.Empty);
                JsonArray? before = OverridesOf(host, session, project, instanceFileId);
                Check.Equal("prefab: the instance holds three overrides", 3, before?.Count ?? 0);

                JsonNode applied = host.CallTool(
                    session,
                    "prefab.apply",
                    new JsonObject
                    {
                        ["projectPath"] = project,
                        ["fileId"] = instanceFileId,
                        ["paths"] = new JsonArray("m_Name"),
                    });
                string applyId = ((JsonObject)applied["content"]!)["changeId"]?.GetValue<string>() ?? string.Empty;
                ApproveChange(host, personSession, applyId);
                Check.Equal(
                    "prefab: the approved apply writes the source prefab",
                    "Hero_1",
                    SceneDocument.Open(PrefabFile(project)).Find(2400000).Name);
                JsonArray? afterApply = OverridesOf(host, session, project, instanceFileId);
                Check.Equal("prefab: the apply clears the applied override", 2, afterApply?.Count ?? 0);

                JsonObject restore = RevertChangeSet(host, personSession, applyId);
                Check.Equal(
                    "prefab: the revert restores the source prefab file",
                    prefabBefore,
                    File.ReadAllText(PrefabFile(project)));
                JsonArray? overrides = OverridesOf(host, session, project, instanceFileId);
                Check.Equal("prefab: the revert brings the instance overrides back", 3, overrides?.Count ?? 0);
                Check.Equal(
                    "prefab: the revert brings the name override back",
                    "Hero_1",
                    OverrideField(overrides, "m_Name", "instanceValue"));
                Check.That(
                    "prefab: the revert reports the source prefab as restored",
                    PathListed(restore["restoredPaths"], PrefabRelativePath));
                Check.That(
                    "prefab: the revert reports the scene as restored",
                    PathListed(restore["restoredPaths"], SceneRelativePath));
                Check.Equal(
                    "prefab: the revert reports nothing unrestored",
                    0,
                    ((JsonArray)restore["unrestoredPaths"]!).Count);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void ARejectedPrefabChangeReportsTheSceneItDidNotRestore()
        {
            string project = CreatePrefabProject("reject-report");
            try
            {
                using McpHost host = NewReviewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                ChangeReviewTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                string personSession = host.CreateSession(new SessionIdentity("person-ui", "http", "person-1"));
                OpenStageScene(host, session, project);

                JsonObject held = InstantiateHeld(host, session, project, "Hero_Rejected");
                string changeId = held["changeId"]?.GetValue<string>() ?? string.Empty;

                JsonNode rejected = host.CallTool(
                    personSession,
                    "changes.reject",
                    new JsonObject
                    {
                        ["id"] = changeId,
                        ["reason"] = "not wanted",
                        ["personCredential"] = "person-token",
                    });
                JsonObject restore = (JsonObject)((JsonObject)rejected["content"]!)["restore"]!;
                Check.That(
                    "prefab: the rejected change reports no restored scene",
                    (restore["restoredPaths"] as JsonArray)?.Count == 0);
                Check.That(
                    "prefab: the rejected change reports the scene it did not restore",
                    (restore["unrestoredPaths"] as JsonArray)?.Count == 1);
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static void AnUnrestorableChangeIsReported()
        {
            string project = CreatePrefabProject("revert-unrestored");
            try
            {
                using McpHost host = NewReviewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                ChangeReviewTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                string personSession = host.CreateSession(new SessionIdentity("person-ui", "http", "person-1"));
                OpenStageScene(host, session, project);

                JsonObject first = InstantiateHeld(host, session, project, "Hero_1");
                ApproveChange(host, personSession, first["changeId"]?.GetValue<string>() ?? string.Empty);
                JsonObject second = InstantiateHeld(host, session, project, "Hero_2");
                ApproveChange(host, personSession, second["changeId"]?.GetValue<string>() ?? string.Empty);

                JsonObject restore = RevertChangeSet(host, personSession, first["changeId"]?.GetValue<string>() ?? string.Empty);
                Check.Equal(
                    "prefab: the revert restores nothing when the scene moved on",
                    0,
                    restore["restoredCount"]!.GetValue<int>());
                Check.That(
                    "prefab: the revert reports the scene it cannot restore",
                    PathListed(restore["unrestoredPaths"], SceneRelativePath));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static McpHost NewReviewHost()
        {
            return new McpHost(new FixedClock(9_000), PersonCredential.FromToken("person-token"));
        }

        private static JsonObject InstantiateHeld(McpHost host, string session, string project, string name)
        {
            JsonNode created = host.CallTool(
                session,
                "prefab.instantiate",
                new JsonObject
                {
                    ["projectPath"] = project,
                    ["prefabPath"] = PrefabRelativePath,
                    ["parentFileId"] = StageFileId,
                    ["name"] = name,
                    ["position"] = new JsonArray(1.5, 0.0, -2.0),
                });
            return (JsonObject)created["content"]!;
        }

        private static JsonObject RevertChangeSet(McpHost host, string personSession, string changeId)
        {
            JsonNode reverted = host.CallTool(
                personSession,
                "changes.revert",
                new JsonObject
                {
                    ["id"] = changeId,
                    ["personCredential"] = "person-token",
                });
            return (JsonObject)((JsonObject)reverted["content"]!)["restore"]!;
        }

        private static JsonArray? OverridesOf(McpHost host, string session, string project, long fileId)
        {
            JsonNode list = host.CallTool(
                session,
                "prefab.overrides.list",
                new JsonObject
                {
                    ["projectPath"] = project,
                    ["fileId"] = fileId,
                });
            return ((JsonObject)list["content"]!)["overrides"] as JsonArray;
        }

        private static bool PathListed(JsonNode? paths, string path)
        {
            foreach (JsonNode? entry in paths as JsonArray ?? new JsonArray())
            {
                if (entry?.GetValue<string>() == path)
                {
                    return true;
                }
            }

            return false;
        }

        private static void ApproveChange(McpHost host, string personSession, string changeId)
        {
            host.CallTool(
                personSession,
                "changes.accept_item",
                new JsonObject
                {
                    ["id"] = changeId,
                    ["itemId"] = changeId + ".1",
                    ["personCredential"] = "person-token",
                });
            host.CallTool(
                personSession,
                "changes.approve",
                new JsonObject
                {
                    ["id"] = changeId,
                    ["personCredential"] = "person-token",
                });
        }

        // The one raw-text assertion: the instance the tools write wires its source
        // and its targets with the same guid shape the sample scene carries.
        private static void WritesTheGuidWiringLikeTheSampleScene()
        {
            string project = CreatePrefabProject("wiring");
            try
            {
                using McpHost host = NewHost();
                ChangeSetStore store = new ChangeSetStore(host);
                UseAutoApplyPolicy(project);
                SceneTools.Register(host, store);
                PrefabTools.Register(host, store);
                host.OpenProject(project);
                string session = NewEditingSession(host);
                OpenStageScene(host, session, project);

                InstantiateHero(host, session, project, "Hero_1");
                host.CallTool(session, "scene.save", new JsonObject());

                string scene = File.ReadAllText(SceneFile(project));
                Check.That(
                    "prefab: the instance names its source prefab with the guid",
                    scene.Contains("m_SourcePrefab: {fileID: 100100000, guid: " + PrefabGuid + ", type: 3}", StringComparison.Ordinal));
                Check.That(
                    "prefab: the instance targets the source objects with the guid",
                    scene.Contains("target: {fileID: 2400000, guid: " + PrefabGuid + ", type: 3}", StringComparison.Ordinal));
                Check.That(
                    "prefab: the instance holds a stripped document with the guid wiring",
                    scene.Contains("m_CorrespondingSourceObject: {fileID: 2400001, guid: " + PrefabGuid + ", type: 3}", StringComparison.Ordinal));
                Check.That(
                    "prefab: the instance holds a stripped document",
                    scene.Contains(" stripped", StringComparison.Ordinal));

                string sample = File.ReadAllText(ResolveRepoPath(SampleScene));
                Check.That(
                    "prefab: the sample scene wires its source prefab the same way",
                    sample.Contains("m_SourcePrefab: {fileID: 100100000, guid: ", StringComparison.Ordinal));
                Check.That(
                    "prefab: the sample scene targets its source objects the same way",
                    sample.Contains("target: {fileID: 2400000, guid: ", StringComparison.Ordinal));
            }
            finally
            {
                DeleteDirectory(project);
            }
        }

        private static long InstantiateHero(McpHost host, string session, string project, string name)
        {
            JsonNode created = host.CallTool(
                session,
                "prefab.instantiate",
                new JsonObject
                {
                    ["projectPath"] = project,
                    ["prefabPath"] = PrefabRelativePath,
                    ["parentFileId"] = StageFileId,
                    ["name"] = name,
                    ["position"] = new JsonArray(1.5, 0.0, -2.0),
                });
            return ((JsonObject)created["content"]!)["fileId"]?.GetValue<long>() ?? 0;
        }

        private static long RevisionOf(McpHost host, string session)
        {
            JsonNode hierarchy = host.CallTool(session, "scene.hierarchy", new JsonObject());
            return hierarchy["content"]?["revision"]?.GetValue<long>() ?? 0;
        }

        private static long GameObjectFileIdOf(McpHost host, string session, string name)
        {
            JsonNode hierarchy = host.CallTool(session, "scene.hierarchy", new JsonObject());
            JsonArray? objects = hierarchy["content"]?["objects"] as JsonArray;
            foreach (JsonNode? entry in objects ?? new JsonArray())
            {
                if (entry?["name"]?.GetValue<string>() == name)
                {
                    return entry?["fileId"]?.GetValue<long>() ?? 0;
                }
            }

            return 0;
        }

        private static string OverrideField(JsonArray? overrides, string path, string field)
        {
            foreach (JsonNode? entry in overrides ?? new JsonArray())
            {
                if (entry?["path"]?.GetValue<string>() == path)
                {
                    return entry?[field]?.GetValue<string>() ?? string.Empty;
                }
            }

            return string.Empty;
        }

        private static string NameOf(JsonNode envelope, long fileId)
        {
            JsonArray? objects = envelope["content"]?["objects"] as JsonArray;
            foreach (JsonNode? entry in objects ?? new JsonArray())
            {
                if (entry?["fileId"]?.GetValue<long>() == fileId)
                {
                    return entry?["name"]?.GetValue<string>() ?? string.Empty;
                }
            }

            return string.Empty;
        }

        private sealed class Driver
        {
            public Func<ToolOutput>? Next;
        }

        private static void RegisterDriver(McpHost host, Driver driver)
        {
            host.RegisterTool(
                new ToolDefinition(
                    "test.drive",
                    "Synthetic driver that runs store calls inside a session",
                    new JsonObject
                    {
                        ["type"] = "object",
                    },
                    Scope.ReadProject),
                _ => driver.Next!());
        }

        private static void Drive(McpHost host, string session, Driver driver, Func<JsonObject> action)
        {
            driver.Next = () => ToolOutput.Untrusted("test://driver", action());
            host.CallTool(session, "test.drive", new JsonObject());
        }

        private static void UseAutoApplyPolicy(string project)
        {
            string directory = Path.Combine(project, ".unitas");
            Directory.CreateDirectory(directory);
            File.WriteAllText(
                Path.Combine(directory, "review-policy.json"),
                new ReviewPolicy(requireApproval: false, holdAgentWrites: false).ToValue().ToJsonString());
        }

        private static int CountTempCopies()
        {
            int count = 0;
            foreach (string file in Directory.GetFiles(Path.GetTempPath(), "unitas-prefab-*.prefab"))
            {
                count++;
            }

            return count;
        }

        private static bool ByteArraysEqual(byte[] left, byte[] right)
        {
            if (left.Length != right.Length)
            {
                return false;
            }

            for (int index = 0; index < left.Length; index++)
            {
                if (left[index] != right[index])
                {
                    return false;
                }
            }

            return true;
        }

        private static McpHost NewHost()
        {
            return new McpHost(new FixedClock(1_700_000_000_000L));
        }

        private static string NewEditingSession(McpHost host)
        {
            string session = host.CreateSession(new SessionIdentity("agent-1", "stdio", "stdio-local"));
            host.GrantScope(session, Scope.ReadProject, GrantAuthority.Person);
            host.GrantScope(session, Scope.EditContent, GrantAuthority.Person);
            return session;
        }

        private static void OpenStageScene(McpHost host, string session, string project)
        {
            host.CallTool(
                session,
                "scene.open",
                new JsonObject
                {
                    ["projectPath"] = project,
                    ["path"] = SceneRelativePath,
                });
        }

        private static Scope? ScopeOf(McpHost host, string name)
        {
            foreach (ToolDefinition definition in host.ListTools())
            {
                if (string.Equals(definition.Name, name, StringComparison.Ordinal))
                {
                    return definition.RequiredScope;
                }
            }

            return null;
        }

        private static string CreateProject(string label)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-u4-prefab-" + label + "-" + Guid.NewGuid().ToString("N"));
            string prefabsDir = Path.Combine(root, "Assets", "Prefabs");
            string gameplayDir = Path.Combine(root, "Assets", "Gameplay");
            Directory.CreateDirectory(prefabsDir);
            Directory.CreateDirectory(gameplayDir);

            File.WriteAllText(
                Path.Combine(prefabsDir, "Hero.prefab"),
                "%YAML 1.1\n"
                + "%TAG !u! tag:unity3d.com,2011:\n"
                + "--- !u!1 &2400000\n"
                + "GameObject:\n"
                + "  m_ObjectHideFlags: 0\n"
                + "  m_Component:\n"
                + "  - component: {fileID: 400000}\n"
                + "  m_Layer: 0\n"
                + "  m_Name: HeroRoot\n"
                + "  m_IsActive: 1\n"
                + "--- !u!4 &400000\n"
                + "Transform:\n"
                + "  m_ObjectHideFlags: 0\n"
                + "  m_GameObject: {fileID: 2400000}\n"
                + "  serializedVersion: 2\n"
                + "  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n"
                + "  m_LocalPosition: {x: 0, y: 0, z: 0}\n"
                + "  m_LocalScale: {x: 1, y: 1, z: 1}\n"
                + "  m_Children: []\n"
                + "  m_Father: {fileID: 0}\n");
            File.WriteAllText(
                Path.Combine(prefabsDir, "Hero.prefab.meta"),
                "fileFormatVersion: 2\nguid: 40000000000000000000000000000001\nNativeFormatImporter:\n  mainObjectFileID: 100100000\n");

            File.WriteAllText(
                Path.Combine(gameplayDir, "ShieldBooster.cs"),
                "using UnityEngine;\n"
                + "\n"
                + "namespace MyGame.Gameplay\n"
                + "{\n"
                + "    public class ShieldBooster : MonoBehaviour\n"
                + "    {\n"
                + "        public int ShieldPoints = 0;\n"
                + "    }\n"
                + "}\n");
            File.WriteAllText(
                Path.Combine(gameplayDir, "ShieldBooster.cs.meta"),
                "fileFormatVersion: 2\nguid: " + ScriptGuid + "\nMonoImporter:\n  serializedVersion: 2\n");
            return root;
        }

        private static string CreatePrefabProject(string label)
        {
            string root = Path.Combine(
                Path.GetTempPath(),
                "unitas-u1-prefab-" + label + "-" + Guid.NewGuid().ToString("N"));
            string prefabs = Path.Combine(root, "Assets", "Prefabs");
            string scenes = Path.Combine(root, "Assets", "Scenes");
            Directory.CreateDirectory(prefabs);
            Directory.CreateDirectory(scenes);
            File.Copy(FixturePath("Hero.prefab"), Path.Combine(prefabs, "Hero.prefab"));
            File.Copy(FixturePath("Hero.prefab.meta"), Path.Combine(prefabs, "Hero.prefab.meta"));
            File.Copy(FixturePath("Stage.unity"), Path.Combine(scenes, "Stage.unity"));
            File.Copy(FixturePath("Overrides.unity"), Path.Combine(scenes, "Overrides.unity"));
            return root;
        }

        private static string FixturePath(string name)
        {
            return Path.Combine(
                ResolveRepoRoot(),
                "editor",
                "Unitas.Editor.Tests",
                "Registry",
                "fixtures",
                "prefab",
                name);
        }

        private static string SceneFile(string project)
        {
            return Path.Combine(project, "Assets", "Scenes", "Stage.unity");
        }

        private static string PrefabFile(string project)
        {
            return Path.Combine(project, "Assets", "Prefabs", "Hero.prefab");
        }

        private static void DeleteDirectory(string directory)
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, true);
            }
        }

        private static string ResolveRepoRoot()
        {
            DirectoryInfo? directory = new DirectoryInfo(Directory.GetCurrentDirectory());
            for (int depth = 0; depth < 12 && directory != null; depth++)
            {
                if (Directory.Exists(Path.Combine(directory.FullName, "samples", "marble-rush")))
                {
                    return directory.FullName;
                }

                directory = directory.Parent;
            }

            throw new DirectoryNotFoundException("repo root not found from current directory");
        }

        private static string ResolveRepoPath(string relativePath)
        {
            return Path.Combine(ResolveRepoRoot(), relativePath);
        }
    }
}
