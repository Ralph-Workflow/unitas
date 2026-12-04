using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    [Serializable]
    public struct SaveCoordStruct
    {
        public int gridX;
        public int gridY;
        [SerializeField]
        private float _elevation;

        public float GetElevation() => _elevation;

        public void SetElevation(float value) => _elevation = value;
    }

    [Serializable]
    public sealed class SaveInventoryEntry
    {
        public string itemId = string.Empty;
        public int quantity;
        [SerializeField]
        private int _durability = 100;
        [NonSerialized]
        public int cachedTooltipHash = 77;

        public int GetDurability() => _durability;

        public void SetDurability(int value) => _durability = value;
    }

    [Serializable]
    public sealed class SaveGameEnvelopeRoundTrip
    {
        public string profileId = string.Empty;
        public int schemaVersion = 2;
        public float playTimeSeconds;
        public bool hardcoreMode;
        [SerializeField]
        private string _checkpointToken = "init_token";
        [SerializeField]
        private int _secretSeed = 42;
        private int _unserializedPrivateCounter = 19;
        [NonSerialized]
        public string runtimeSessionNote = "transient_only";
        public SaveCoordStruct lastCheckpointCoord;
        public SaveInventoryEntry primaryWeapon = new SaveInventoryEntry();
        public int[] unlockedChapters = Array.Empty<int>();
        public string[] activeModifiers = Array.Empty<string>();
        public List<int> completedMilestones = new List<int>();
        public List<SaveInventoryEntry> backpackItems = new List<SaveInventoryEntry>();

        public string GetCheckpointToken() => _checkpointToken;

        public void SetCheckpointToken(string value) => _checkpointToken = value;

        public int GetSecretSeed() => _secretSeed;

        public void SetSecretSeed(int value) => _secretSeed = value;

        public int GetUnserializedPrivateCounter() => _unserializedPrivateCounter;

        public void SetUnserializedPrivateCounter(int value) => _unserializedPrivateCounter = value;
    }

    [Serializable]
    public sealed class SaveVersionProbe
    {
        public int version;
    }

    [Serializable]
    public sealed class SavePayloadV1
    {
        public int version = 1;
        public string heroName = string.Empty;
        public int gold;
        public int legacyStageIndex;
        [SerializeField]
        private string _legacyDifficultyTag = "normal";
        public string[] unlockedItemIds = Array.Empty<string>();

        public string GetLegacyDifficultyTag() => _legacyDifficultyTag;

        public void SetLegacyDifficultyTag(string value) => _legacyDifficultyTag = value;
    }

    [Serializable]
    public sealed class SavePayloadV2
    {
        public int version = 2;
        public int migratedFromVersion;
        public string heroName = string.Empty;
        public int currencyGold;
        public SaveCoordStruct worldCoord;
        [SerializeField]
        private int _difficultyTier = 1;
        [NonSerialized]
        public string transientMigrationScratch = "unpersisted";
        public List<SaveInventoryEntry> inventory = new List<SaveInventoryEntry>();

        public int GetDifficultyTier() => _difficultyTier;

        public void SetDifficultyTier(int value) => _difficultyTier = value;
    }

    [Serializable]
    public sealed class TypedCoercionProbe
    {
        public int intValue = 42;
        public long longValue = 43;
        public float floatValue = 0.5f;
        public double doubleValue = 0.25;
        public bool boolValue = true;
        public bool altBoolValue;
    }

    public sealed class SaveMigrationReport
    {
        public int SourceVersion { get; set; }

        public int TargetVersion { get; set; }

        public string Outcome { get; set; } = string.Empty;

        public string PersistedPath { get; set; } = string.Empty;
    }

    public static class JsonUtilityRoundTripTests
    {
        private static bool _registered;

        public static void Run()
        {
            EnsureRegistered();
            TestRoundTripPublicPrivateNonSerializedNestedClassesStructsArraysAndGenericLists();
            TestFromJsonOverwritePreservesReferenceAndUpdatesSelectiveFields();
            TestSaveDataVersionMigrationFromV1ToV2WithAtomicPersistence();
            TestReaderSideCoercionAcrossAuthoredTextForms();
        }

        public static void RunAll() => Run();

        private static void EnsureRegistered()
        {
            if (_registered)
            {
                return;
            }

            _registered = true;

            JsonUtility.RegisterType<SaveCoordStruct>(
                () => new SaveCoordStruct(),
                (val, w) =>
                {
                    w.WriteInt("gridX", val.gridX);
                    w.WriteInt("gridY", val.gridY);
                    w.WriteFloat("_elevation", val.GetElevation());
                },
                (ref SaveCoordStruct target, JsonParseNode n) =>
                {
                    target.gridX = n.ReadInt("gridX", target.gridX);
                    target.gridY = n.ReadInt("gridY", target.gridY);
                    target.SetElevation(n.ReadFloat("_elevation", target.GetElevation()));
                });

            JsonUtility.RegisterType<SaveInventoryEntry>(
                () => new SaveInventoryEntry(),
                (val, w) =>
                {
                    w.WriteString("itemId", val.itemId);
                    w.WriteInt("quantity", val.quantity);
                    w.WriteInt("_durability", val.GetDurability());
                },
                (ref SaveInventoryEntry target, JsonParseNode n) =>
                {
                    target.itemId = n.ReadString("itemId", target.itemId);
                    target.quantity = n.ReadInt("quantity", target.quantity);
                    target.SetDurability(n.ReadInt("_durability", target.GetDurability()));
                });

            JsonUtility.RegisterType<SaveGameEnvelopeRoundTrip>(
                () => new SaveGameEnvelopeRoundTrip(),
                (val, w) =>
                {
                    w.WriteString("profileId", val.profileId);
                    w.WriteInt("schemaVersion", val.schemaVersion);
                    w.WriteFloat("playTimeSeconds", val.playTimeSeconds);
                    w.WriteBool("hardcoreMode", val.hardcoreMode);
                    w.WriteString("_checkpointToken", val.GetCheckpointToken());
                    w.WriteInt("_secretSeed", val.GetSecretSeed());
                    w.WriteNested("lastCheckpointCoord", val.lastCheckpointCoord);
                    w.WriteNested("primaryWeapon", val.primaryWeapon);
                    w.WriteIntList("unlockedChapters", val.unlockedChapters);
                    w.WriteStringList("activeModifiers", val.activeModifiers);
                    w.WriteIntList("completedMilestones", val.completedMilestones);
                    w.WriteNestedList("backpackItems", val.backpackItems);
                },
                (ref SaveGameEnvelopeRoundTrip target, JsonParseNode n) =>
                {
                    target.profileId = n.ReadString("profileId", target.profileId);
                    target.schemaVersion = n.ReadInt("schemaVersion", target.schemaVersion);
                    target.playTimeSeconds = n.ReadFloat("playTimeSeconds", target.playTimeSeconds);
                    target.hardcoreMode = n.ReadBool("hardcoreMode", target.hardcoreMode);
                    target.SetCheckpointToken(n.ReadString("_checkpointToken", target.GetCheckpointToken()));
                    target.SetSecretSeed(n.ReadInt("_secretSeed", target.GetSecretSeed()));
                    target.lastCheckpointCoord = n.ReadNested("lastCheckpointCoord", target.lastCheckpointCoord);
                    target.primaryWeapon = n.ReadNested("primaryWeapon", target.primaryWeapon);
                    target.unlockedChapters = n.ReadIntArray("unlockedChapters", target.unlockedChapters);
                    target.activeModifiers = n.ReadStringArray("activeModifiers", target.activeModifiers);
                    target.completedMilestones = n.ReadIntList("completedMilestones", target.completedMilestones);
                    target.backpackItems = n.ReadNestedList("backpackItems", target.backpackItems);
                });

            JsonUtility.RegisterType<SaveVersionProbe>(
                () => new SaveVersionProbe(),
                (val, w) =>
                {
                    w.WriteInt("version", val.version);
                },
                (ref SaveVersionProbe target, JsonParseNode n) =>
                {
                    target.version = n.ReadInt("version", target.version);
                });

            JsonUtility.RegisterType<SavePayloadV1>(
                () => new SavePayloadV1(),
                (val, w) =>
                {
                    w.WriteInt("version", val.version);
                    w.WriteString("heroName", val.heroName);
                    w.WriteInt("gold", val.gold);
                    w.WriteInt("legacyStageIndex", val.legacyStageIndex);
                    w.WriteString("_legacyDifficultyTag", val.GetLegacyDifficultyTag());
                    w.WriteStringList("unlockedItemIds", val.unlockedItemIds);
                },
                (ref SavePayloadV1 target, JsonParseNode n) =>
                {
                    target.version = n.ReadInt("version", target.version);
                    target.heroName = n.ReadString("heroName", target.heroName);
                    target.gold = n.ReadInt("gold", target.gold);
                    target.legacyStageIndex = n.ReadInt("legacyStageIndex", target.legacyStageIndex);
                    target.SetLegacyDifficultyTag(n.ReadString("_legacyDifficultyTag", target.GetLegacyDifficultyTag()));
                    target.unlockedItemIds = n.ReadStringArray("unlockedItemIds", target.unlockedItemIds);
                });

            JsonUtility.RegisterType<SavePayloadV2>(
                () => new SavePayloadV2(),
                (val, w) =>
                {
                    w.WriteInt("version", val.version);
                    w.WriteInt("migratedFromVersion", val.migratedFromVersion);
                    w.WriteString("heroName", val.heroName);
                    w.WriteInt("currencyGold", val.currencyGold);
                    w.WriteNested("worldCoord", val.worldCoord);
                    w.WriteInt("_difficultyTier", val.GetDifficultyTier());
                    w.WriteNestedList("inventory", val.inventory);
                },
                (ref SavePayloadV2 target, JsonParseNode n) =>
                {
                    target.version = n.ReadInt("version", target.version);
                    target.migratedFromVersion = n.ReadInt("migratedFromVersion", target.migratedFromVersion);
                    target.heroName = n.ReadString("heroName", target.heroName);
                    target.currencyGold = n.ReadInt("currencyGold", target.currencyGold);
                    target.worldCoord = n.ReadNested("worldCoord", target.worldCoord);
                    target.SetDifficultyTier(n.ReadInt("_difficultyTier", target.GetDifficultyTier()));
                    target.inventory = n.ReadNestedList("inventory", target.inventory);
                });

            JsonUtility.RegisterType<TypedCoercionProbe>(
                () => new TypedCoercionProbe(),
                (val, w) =>
                {
                    w.WriteInt("intValue", val.intValue);
                    w.WriteLong("longValue", val.longValue);
                    w.WriteFloat("floatValue", val.floatValue);
                    w.WriteDouble("doubleValue", val.doubleValue);
                    w.WriteBool("boolValue", val.boolValue);
                    w.WriteBool("altBoolValue", val.altBoolValue);
                },
                (ref TypedCoercionProbe target, JsonParseNode n) =>
                {
                    target.intValue = n.ReadInt("intValue", target.intValue);
                    target.longValue = n.ReadLong("longValue", target.longValue);
                    target.floatValue = n.ReadFloat("floatValue", target.floatValue);
                    target.doubleValue = n.ReadDouble("doubleValue", target.doubleValue);
                    target.boolValue = n.ReadBool("boolValue", target.boolValue);
                    target.altBoolValue = n.ReadBool("altBoolValue", target.altBoolValue);
                });
        }

        private static void TestRoundTripPublicPrivateNonSerializedNestedClassesStructsArraysAndGenericLists()
        {
            SaveCoordStruct coord = new SaveCoordStruct
            {
                gridX = 12,
                gridY = -7
            };
            coord.SetElevation(48.5f);

            SaveInventoryEntry sword = new SaveInventoryEntry
            {
                itemId = "relic_blade",
                quantity = 1,
                cachedTooltipHash = 12345
            };
            sword.SetDurability(92);

            SaveInventoryEntry potion = new SaveInventoryEntry
            {
                itemId = "healing_draught",
                quantity = 5,
                cachedTooltipHash = 8888
            };
            potion.SetDurability(100);

            SaveInventoryEntry keyItem = new SaveInventoryEntry
            {
                itemId = "vault_sigil",
                quantity = 2,
                cachedTooltipHash = 9999
            };
            keyItem.SetDurability(50);

            SaveGameEnvelopeRoundTrip source = new SaveGameEnvelopeRoundTrip
            {
                profileId = "slot_alpha",
                schemaVersion = 2,
                playTimeSeconds = 3725.25f,
                hardcoreMode = true,
                runtimeSessionNote = "should_not_serialize",
                lastCheckpointCoord = coord,
                primaryWeapon = sword,
                unlockedChapters = new[] { 1, 2, 3, 5 },
                activeModifiers = new[] { "ironman", "double_xp" }
            };
            source.SetCheckpointToken("sanctuary_gate_04");
            source.SetSecretSeed(987654);
            source.SetUnserializedPrivateCounter(555);
            source.completedMilestones.Add(10);
            source.completedMilestones.Add(20);
            source.completedMilestones.Add(35);
            source.backpackItems.Add(potion);
            source.backpackItems.Add(keyItem);

            string json = JsonUtility.ToJson(source);
            Check.That("Serialized save envelope JSON is non-empty", !string.IsNullOrEmpty(json));
            Check.That("JSON includes public field profileId", json.Contains("\"profileId\":\"slot_alpha\"", StringComparison.Ordinal));
            Check.That("JSON includes private [SerializeField] _checkpointToken", json.Contains("\"_checkpointToken\":\"sanctuary_gate_04\"", StringComparison.Ordinal));
            Check.That("JSON includes private [SerializeField] _secretSeed", json.Contains("\"_secretSeed\":987654", StringComparison.Ordinal));
            Check.That("JSON excludes [NonSerialized] runtimeSessionNote", !json.Contains("runtimeSessionNote", StringComparison.Ordinal));
            Check.That("JSON excludes [NonSerialized] cachedTooltipHash", !json.Contains("cachedTooltipHash", StringComparison.Ordinal));
            Check.That("JSON excludes unmarked private field _unserializedPrivateCounter", !json.Contains("_unserializedPrivateCounter", StringComparison.Ordinal));

            SaveGameEnvelopeRoundTrip? loaded = JsonUtility.FromJson<SaveGameEnvelopeRoundTrip>(json);
            Check.That("FromJson deserializes SaveGameEnvelopeRoundTrip instance", loaded != null);
            if (loaded != null)
            {
                Check.Equal("Round-trip public profileId", "slot_alpha", loaded.profileId);
                Check.Equal("Round-trip public schemaVersion", 2, loaded.schemaVersion);
                Check.Equal("Round-trip public playTimeSeconds", 3725.25f, loaded.playTimeSeconds);
                Check.Equal("Round-trip public hardcoreMode", true, loaded.hardcoreMode);
                Check.Equal("Round-trip private [SerializeField] _checkpointToken", "sanctuary_gate_04", loaded.GetCheckpointToken());
                Check.Equal("Round-trip private [SerializeField] _secretSeed", 987654, loaded.GetSecretSeed());
                Check.Equal("[NonSerialized] field keeps default value on deserialized object", "transient_only", loaded.runtimeSessionNote);
                Check.Equal("Unmarked private field keeps default value on deserialized object", 19, loaded.GetUnserializedPrivateCounter());

                Check.Equal("Round-trip nested struct gridX", 12, loaded.lastCheckpointCoord.gridX);
                Check.Equal("Round-trip nested struct gridY", -7, loaded.lastCheckpointCoord.gridY);
                Check.Equal("Round-trip nested struct private [SerializeField] _elevation", 48.5f, loaded.lastCheckpointCoord.GetElevation());

                Check.Equal("Round-trip nested class itemId", "relic_blade", loaded.primaryWeapon.itemId);
                Check.Equal("Round-trip nested class quantity", 1, loaded.primaryWeapon.quantity);
                Check.Equal("Round-trip nested class private [SerializeField] _durability", 92, loaded.primaryWeapon.GetDurability());
                Check.Equal("Nested class [NonSerialized] field keeps default value", 77, loaded.primaryWeapon.cachedTooltipHash);

                Check.Equal("Round-trip int[] unlockedChapters length", 4, loaded.unlockedChapters.Length);
                Check.Equal("Round-trip int[] unlockedChapters[3]", 5, loaded.unlockedChapters[3]);
                Check.Equal("Round-trip string[] activeModifiers length", 2, loaded.activeModifiers.Length);
                Check.Equal("Round-trip string[] activeModifiers[0]", "ironman", loaded.activeModifiers[0]);
                Check.Equal("Round-trip string[] activeModifiers[1]", "double_xp", loaded.activeModifiers[1]);

                Check.Equal("Round-trip generic int collection count", 3, loaded.completedMilestones.Count);
                Check.Equal("Round-trip generic int collection[2]", 35, loaded.completedMilestones[2]);
                Check.Equal("Round-trip nested generic item collection count", 2, loaded.backpackItems.Count);
                Check.Equal("Round-trip nested generic item collection[0] itemId", "healing_draught", loaded.backpackItems[0].itemId);
                Check.Equal("Round-trip nested generic item collection[0] quantity", 5, loaded.backpackItems[0].quantity);
                Check.Equal("Round-trip nested generic item collection[1] itemId", "vault_sigil", loaded.backpackItems[1].itemId);
                Check.Equal("Round-trip nested generic item collection[1] private durability", 50, loaded.backpackItems[1].GetDurability());
            }
        }

        private static void TestFromJsonOverwritePreservesReferenceAndUpdatesSelectiveFields()
        {
            SaveGameEnvelopeRoundTrip existing = new SaveGameEnvelopeRoundTrip
            {
                profileId = "slot_beta",
                schemaVersion = 2,
                playTimeSeconds = 100.0f,
                hardcoreMode = false,
                runtimeSessionNote = "keep_me_in_memory"
            };
            existing.SetCheckpointToken("initial_token");
            existing.SetSecretSeed(111);

            SaveGameEnvelopeRoundTrip originalRef = existing;
            string patchJson = "{\"playTimeSeconds\":950.5,\"_checkpointToken\":\"updated_checkpoint\",\"unlockedChapters\":[1,2,3]}";
            JsonUtility.FromJsonOverwrite(patchJson, ref existing);

            Check.That("FromJsonOverwrite mutates existing instance in place", ReferenceEquals(originalRef, existing));
            Check.Equal("FromJsonOverwrite preserves unmentioned public field profileId", "slot_beta", existing.profileId);
            Check.Equal("FromJsonOverwrite updates playTimeSeconds", 950.5f, existing.playTimeSeconds);
            Check.Equal("FromJsonOverwrite updates private [SerializeField] _checkpointToken", "updated_checkpoint", existing.GetCheckpointToken());
            Check.Equal("FromJsonOverwrite preserves unmentioned private [SerializeField] _secretSeed", 111, existing.GetSecretSeed());
            Check.Equal("FromJsonOverwrite preserves [NonSerialized] runtimeSessionNote", "keep_me_in_memory", existing.runtimeSessionNote);
            Check.Equal("FromJsonOverwrite updates int[] unlockedChapters length", 3, existing.unlockedChapters.Length);
        }

        private static void TestSaveDataVersionMigrationFromV1ToV2WithAtomicPersistence()
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "unitas_sav001_migration_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string? savedAppOverride = Application.PersistentDataPathOverride;
            Application.PersistentDataPathOverride = tempDir;
            try
            {
                string saveFilePath = Path.Combine(Application.persistentDataPath, "profile_save.json");

                SavePayloadV1 legacySave = new SavePayloadV1
                {
                    version = 1,
                    heroName = "Lyra",
                    gold = 450,
                    legacyStageIndex = 6,
                    unlockedItemIds = new[] { "grappling_hook", "sun_compass" }
                };
                legacySave.SetLegacyDifficultyTag("veteran");

                string v1Json = JsonUtility.ToJson(legacySave, true);
                File.WriteAllText(saveFilePath, v1Json, new UTF8Encoding(false));

                SaveMigrationReport report = LoadAndMigrateSaveSlot(saveFilePath);

                Check.Equal("Migration report identifies source version 1", 1, report.SourceVersion);
                Check.Equal("Migration report identifies target version 2", 2, report.TargetVersion);
                Check.Equal("Migration report outcome is Migrated", "Migrated", report.Outcome);
                Check.Equal("Migration report records persisted save path", saveFilePath, report.PersistedPath);

                string[] leftoverTmpFiles = Directory.GetFiles(Application.persistentDataPath, "*.tmp*");
                Check.Equal("Atomic save migration leaves zero temporary files", 0, leftoverTmpFiles.Length);

                string persistedV2Json = File.ReadAllText(saveFilePath, Encoding.UTF8);
                SaveVersionProbe? postProbe = JsonUtility.FromJson<SaveVersionProbe>(persistedV2Json);
                Check.That("Persisted save version probe deserializes cleanly", postProbe != null);
                if (postProbe != null)
                {
                    Check.Equal("Persisted save file on disk now reports version 2", 2, postProbe.version);
                }

                SavePayloadV2? loadedV2 = JsonUtility.FromJson<SavePayloadV2>(persistedV2Json);
                Check.That("Migrated v2 payload loads cleanly through JsonUtility", loadedV2 != null);
                if (loadedV2 != null)
                {
                    Check.Equal("Migrated v2 payload has version 2", 2, loadedV2.version);
                    Check.Equal("Migrated v2 payload records migratedFromVersion 1", 1, loadedV2.migratedFromVersion);
                    Check.Equal("Migrated v2 payload preserves heroName", "Lyra", loadedV2.heroName);
                    Check.Equal("Migrated v2 payload maps v1 gold to currencyGold", 450, loadedV2.currencyGold);
                    Check.Equal("Migrated v2 payload maps legacyStageIndex to worldCoord.gridX", 60, loadedV2.worldCoord.gridX);
                    Check.Equal("Migrated v2 payload maps legacyStageIndex to worldCoord.gridY", 18, loadedV2.worldCoord.gridY);
                    Check.Equal("Migrated v2 payload maps legacyStageIndex to worldCoord._elevation", 9.0f, loadedV2.worldCoord.GetElevation());
                    Check.Equal("Migrated v2 payload maps veteran tag to _difficultyTier 2", 2, loadedV2.GetDifficultyTier());
                    Check.Equal("Migrated v2 payload converts unlockedItemIds to inventory count 2", 2, loadedV2.inventory.Count);
                    Check.Equal("Migrated v2 payload inventory[0] itemId", "grappling_hook", loadedV2.inventory[0].itemId);
                    Check.Equal("Migrated v2 payload inventory[0] quantity", 1, loadedV2.inventory[0].quantity);
                    Check.Equal("Migrated v2 payload inventory[1] itemId", "sun_compass", loadedV2.inventory[1].itemId);
                    Check.Equal("Migrated v2 payload inventory[1] durability", 100, loadedV2.inventory[1].GetDurability());
                }
            }
            finally
            {
                Application.PersistentDataPathOverride = savedAppOverride;
                if (Directory.Exists(tempDir))
                {
                    Directory.Delete(tempDir, true);
                }
            }
        }

        private static SaveMigrationReport LoadAndMigrateSaveSlot(string saveFilePath)
        {
            if (!File.Exists(saveFilePath))
            {
                return new SaveMigrationReport
                {
                    SourceVersion = 0,
                    TargetVersion = 2,
                    Outcome = "Absent",
                    PersistedPath = saveFilePath
                };
            }

            string rawJson = File.ReadAllText(saveFilePath, Encoding.UTF8);
            SaveVersionProbe? probe = JsonUtility.FromJson<SaveVersionProbe>(rawJson);
            if (probe == null || probe.version <= 0)
            {
                return new SaveMigrationReport
                {
                    SourceVersion = 0,
                    TargetVersion = 2,
                    Outcome = "Corrupt",
                    PersistedPath = saveFilePath
                };
            }

            if (probe.version == 1)
            {
                SavePayloadV1? v1 = JsonUtility.FromJson<SavePayloadV1>(rawJson);
                if (v1 == null)
                {
                    return new SaveMigrationReport
                    {
                        SourceVersion = 1,
                        TargetVersion = 2,
                        Outcome = "Corrupt",
                        PersistedPath = saveFilePath
                    };
                }

                SaveCoordStruct migratedCoord = new SaveCoordStruct
                {
                    gridX = v1.legacyStageIndex * 10,
                    gridY = v1.legacyStageIndex * 3
                };
                migratedCoord.SetElevation(v1.legacyStageIndex * 1.5f);

                int mappedTier = string.Equals(v1.GetLegacyDifficultyTag(), "veteran", StringComparison.Ordinal) ? 2 : 1;

                SavePayloadV2 v2 = new SavePayloadV2
                {
                    version = 2,
                    migratedFromVersion = 1,
                    heroName = v1.heroName,
                    currencyGold = v1.gold,
                    worldCoord = migratedCoord
                };
                v2.SetDifficultyTier(mappedTier);

                for (int i = 0; i < v1.unlockedItemIds.Length; i++)
                {
                    SaveInventoryEntry entry = new SaveInventoryEntry
                    {
                        itemId = v1.unlockedItemIds[i],
                        quantity = 1
                    };
                    entry.SetDurability(100);
                    v2.inventory.Add(entry);
                }

                WriteSaveFileAtomically(saveFilePath, JsonUtility.ToJson(v2, true));
                return new SaveMigrationReport
                {
                    SourceVersion = 1,
                    TargetVersion = 2,
                    Outcome = "Migrated",
                    PersistedPath = saveFilePath
                };
            }

            return new SaveMigrationReport
            {
                SourceVersion = probe.version,
                TargetVersion = probe.version,
                Outcome = "Current",
                PersistedPath = saveFilePath
            };
        }

        private static void TestReaderSideCoercionAcrossAuthoredTextForms()
        {
            TypedCoercionProbe booleanAuthored = ParseCoercionProbe(
                "{\"intValue\":true,\"longValue\":true,\"floatValue\":true,\"doubleValue\":true,\"altBoolValue\":true}");
            Check.Equal("Boolean-authored int field coerces to 1", 1, booleanAuthored.intValue);
            Check.That("Boolean-authored long field coerces to 1", booleanAuthored.longValue == 1L);
            Check.Equal("Boolean-authored float field coerces to 1", 1f, booleanAuthored.floatValue);
            Check.Equal("Boolean-authored double field coerces to 1", 1.0, booleanAuthored.doubleValue);
            Check.Equal("Boolean-authored bool field coerces to true", true, booleanAuthored.altBoolValue);

            TypedCoercionProbe booleanFalseAuthored = ParseCoercionProbe(
                "{\"intValue\":false,\"longValue\":false,\"floatValue\":false,\"doubleValue\":false,\"boolValue\":false}");
            Check.Equal("Boolean-authored false int field coerces to 0", 0, booleanFalseAuthored.intValue);
            Check.That("Boolean-authored false long field coerces to 0", booleanFalseAuthored.longValue == 0L);
            Check.Equal("Boolean-authored false float field coerces to 0", 0f, booleanFalseAuthored.floatValue);
            Check.Equal("Boolean-authored false double field coerces to 0", 0.0, booleanFalseAuthored.doubleValue);
            Check.Equal("Boolean-authored false bool field coerces to false", false, booleanFalseAuthored.boolValue);

            TypedCoercionProbe stringAuthored = ParseCoercionProbe(
                "{\"intValue\":\"7\",\"longValue\":\"7\",\"floatValue\":\"0.95\",\"doubleValue\":\"0.5\",\"altBoolValue\":\"true\"}");
            Check.Equal("String-authored int field parses to 7", 7, stringAuthored.intValue);
            Check.That("String-authored long field parses to 7", stringAuthored.longValue == 7L);
            Check.Equal("String-authored float field parses to 0.95", 0.95f, stringAuthored.floatValue);
            Check.Equal("String-authored double field parses to 0.5", 0.5, stringAuthored.doubleValue);
            Check.Equal("String-authored bool field \"true\" parses to true", true, stringAuthored.altBoolValue);

            TypedCoercionProbe negativeStringAuthored = ParseCoercionProbe("{\"intValue\":\"-3\",\"longValue\":\"-3\"}");
            Check.Equal("Negative string-authored int field parses to -3", -3, negativeStringAuthored.intValue);
            Check.That("Negative string-authored long field parses to -3", negativeStringAuthored.longValue == -3L);

            TypedCoercionProbe numericBoolZeroAuthored = ParseCoercionProbe("{\"boolValue\":0}");
            Check.Equal("Number-authored bool field 0 parses to false", false, numericBoolZeroAuthored.boolValue);

            TypedCoercionProbe numericBoolOneAuthored = ParseCoercionProbe("{\"altBoolValue\":1}");
            Check.Equal("Number-authored bool field 1 parses to true", true, numericBoolOneAuthored.altBoolValue);

            TypedCoercionProbe stringBoolFalseAuthored = ParseCoercionProbe("{\"boolValue\":\"false\"}");
            Check.Equal("String-authored bool field \"false\" parses to false", false, stringBoolFalseAuthored.boolValue);

            TypedCoercionProbe stringBoolCaseAuthored = ParseCoercionProbe("{\"altBoolValue\":\"TRUE\"}");
            Check.Equal("String-authored bool field \"TRUE\" parses to true", true, stringBoolCaseAuthored.altBoolValue);

            TypedCoercionProbe stringBoolOneAuthored = ParseCoercionProbe("{\"altBoolValue\":\"1\"}");
            Check.Equal("String-authored bool field \"1\" parses to true", true, stringBoolOneAuthored.altBoolValue);

            TypedCoercionProbe stringBoolZeroAuthored = ParseCoercionProbe("{\"boolValue\":\"0\"}");
            Check.Equal("String-authored bool field \"0\" parses to false", false, stringBoolZeroAuthored.boolValue);

            TypedCoercionProbe unknownBoolAuthored = ParseCoercionProbe("{\"altBoolValue\":\"maybe\"}");
            Check.Equal("Unrecognised string bool field keeps the default", false, unknownBoolAuthored.altBoolValue);

            TypedCoercionProbe numberAuthored = ParseCoercionProbe(
                "{\"intValue\":3,\"longValue\":4,\"floatValue\":1.5,\"doubleValue\":2.25}");
            Check.Equal("Number-authored int field reads as a number", 3, numberAuthored.intValue);
            Check.That("Number-authored long field reads as a number", numberAuthored.longValue == 4L);
            Check.Equal("Number-authored float field reads as a number", 1.5f, numberAuthored.floatValue);
            Check.Equal("Number-authored double field reads as a number", 2.25, numberAuthored.doubleValue);

            TypedCoercionProbe boolAuthored = ParseCoercionProbe("{\"altBoolValue\":true}");
            Check.Equal("Bool-authored bool field reads as a bool", true, boolAuthored.altBoolValue);

            TypedCoercionProbe missingAuthored = ParseCoercionProbe("{}");
            Check.Equal("Missing int field keeps the default", 42, missingAuthored.intValue);
            Check.That("Missing long field keeps the default", missingAuthored.longValue == 43L);
            Check.Equal("Missing float field keeps the default", 0.5f, missingAuthored.floatValue);
            Check.Equal("Missing double field keeps the default", 0.25, missingAuthored.doubleValue);
            Check.Equal("Missing bool field keeps the default", true, missingAuthored.boolValue);
            Check.Equal("Missing second bool field keeps the default", false, missingAuthored.altBoolValue);

            TypedCoercionProbe unparsableAuthored = ParseCoercionProbe(
                "{\"intValue\":\"abc\",\"longValue\":\"abc\",\"floatValue\":\"abc\",\"doubleValue\":\"abc\"}");
            Check.Equal("Unparsable string int field keeps the default", 42, unparsableAuthored.intValue);
            Check.That("Unparsable string long field keeps the default", unparsableAuthored.longValue == 43L);
            Check.Equal("Unparsable string float field keeps the default", 0.5f, unparsableAuthored.floatValue);
            Check.Equal("Unparsable string double field keeps the default", 0.25, unparsableAuthored.doubleValue);
        }

        private static TypedCoercionProbe ParseCoercionProbe(string json)
        {
            TypedCoercionProbe? probe = JsonUtility.FromJson<TypedCoercionProbe>(json);
            if (probe == null)
            {
                throw new InvalidOperationException("Coercion probe did not deserialize: " + json);
            }

            return probe;
        }

        private static void WriteSaveFileAtomically(string targetPath, string serializedJson)
        {
            string directory = Path.GetDirectoryName(targetPath) ?? Application.persistentDataPath;
            Directory.CreateDirectory(directory);
            string tempPath = Path.Combine(directory, Path.GetFileName(targetPath) + ".tmp." + Guid.NewGuid().ToString("N"));
            try
            {
                File.WriteAllText(tempPath, serializedJson, new UTF8Encoding(false));
                if (File.Exists(targetPath))
                {
                    File.Delete(targetPath);
                }

                File.Move(tempPath, targetPath);
            }
            finally
            {
                if (File.Exists(tempPath))
                {
                    File.Delete(tempPath);
                }
            }
        }
    }
}
