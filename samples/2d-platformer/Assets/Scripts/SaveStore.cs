using System;
using System.Collections.Generic;
using UnityEngine;

namespace Unitas.Samples.Platformer2D
{
    /// <summary>The save payload. Flat on purpose: JsonUtility only serializes registered
    /// types, and this engine's JsonUtility has no nested-type registration.</summary>
    [Serializable]
    public class SaveData
    {
        public string checkpoint = string.Empty;
        public int embers;
        public List<int> phaseSegments = new List<int>();
        public List<float> phaseDistances = new List<float>();
    }

    /// <summary>
    /// JSON save of the run state through PlayerPrefs. A payload that cannot be read back
    /// is reported as a corrupt save instead of throwing.
    /// </summary>
    public static class SaveStore
    {
        public const string SaveKey = "unitas.lanternmill.save";

        private static bool _registered;

        public static void EnsureRegistered()
        {
            if (_registered)
            {
                return;
            }

            JsonUtility.RegisterType<SaveData>(
                () => new SaveData(),
                (SaveData value, JsonSerializeWriter writer) =>
                {
                    writer.WriteString("checkpoint", value.checkpoint);
                    writer.WriteInt("embers", value.embers);
                    writer.WriteIntList("phaseSegments", value.phaseSegments);
                    writer.WriteFloatList("phaseDistances", value.phaseDistances);
                },
                (ref SaveData target, JsonParseNode node) =>
                {
                    target.checkpoint = node.ReadString("checkpoint", target.checkpoint);
                    target.embers = node.ReadInt("embers", target.embers);
                    target.phaseSegments = node.ReadIntList("phaseSegments", target.phaseSegments);
                    target.phaseDistances = node.ReadFloatList("phaseDistances", target.phaseDistances);
                });
            _registered = true;
        }

        public static void Save(string checkpoint, int embers, List<int> segments, List<float> distances)
        {
            EnsureRegistered();
            SaveData data = new SaveData
            {
                checkpoint = checkpoint ?? string.Empty,
                embers = embers,
                phaseSegments = segments ?? new List<int>(),
                phaseDistances = distances ?? new List<float>(),
            };
            PlayerPrefs.SetString(SaveKey, JsonUtility.ToJson(data));
            PlayerPrefs.Save();
            Debug.Log($"save:checkpoint {data.checkpoint} embers={data.embers}");
        }

        public static bool TryLoad(out SaveData data)
        {
            EnsureRegistered();
            data = new SaveData();
            if (PlayerPrefs.IsCorrupt)
            {
                Debug.Log("save:corrupt reason=store");
                return false;
            }

            string raw = PlayerPrefs.GetString(SaveKey, string.Empty);
            if (string.IsNullOrEmpty(raw))
            {
                Debug.Log("save:missing reason=no-save");
                return false;
            }

            try
            {
                SaveData? parsed = JsonUtility.FromJson<SaveData>(raw);
                if (parsed == null)
                {
                    Debug.Log("save:corrupt reason=unreadable");
                    return false;
                }

                data = parsed;
                return true;
            }
            catch (Exception ex) when (!(ex is OutOfMemoryException))
            {
                Debug.Log($"save:corrupt reason=truncated");
                return false;
            }
        }

        /// <summary>The drill: store a payload that cannot be read back.</summary>
        public static void Corrupt()
        {
            EnsureRegistered();
            PlayerPrefs.SetString(SaveKey, "{\"checkpoint\":\"Checkpoint_1\",\"embers\":3");
            PlayerPrefs.Save();
            Debug.Log("save:corrupt reason=drill");
        }
    }
}
