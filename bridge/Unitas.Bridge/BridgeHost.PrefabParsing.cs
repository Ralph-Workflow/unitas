using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using UnityEngine;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost
    {
        private void SeedPrefabInstanceTransforms(
            string scenePath,
            List<PrefabInstanceInfo> instances,
            Dictionary<string, ulong> gameObjectEntities,
            Dictionary<string, string> transformGameObjects)
        {
            if (instances.Count == 0)
            {
                return;
            }

            PrefabGuidIndex guidIndex = PrefabGuidIndex.Build(scenePath);
            ulong nextEntity = _nextSceneEntityBase + (ulong)gameObjectEntities.Count;
            List<PrefabModification> composed = new List<PrefabModification>();
            for (int index = 0; index < instances.Count; index++)
            {
                PrefabInstanceInfo instance = instances[index];
                ulong parentEntity = 0;
                if (instance.TransformParentFileId.Length > 0
                    && transformGameObjects.TryGetValue(instance.TransformParentFileId, out string? parentGameObjectFileId)
                    && gameObjectEntities.TryGetValue(parentGameObjectFileId, out ulong parentLocalEntity))
                {
                    parentEntity = _nextSceneEntityBase + parentLocalEntity;
                }

                ExpandPrefabInstanceIntoScene(instance, guidIndex, parentEntity, composed, 0, ref nextEntity);
            }

            _nextSceneEntityBase = nextEntity;
        }

        private void ExpandPrefabInstanceIntoScene(
            PrefabInstanceInfo instance,
            PrefabGuidIndex guidIndex,
            ulong parentEntity,
            List<PrefabModification> inheritedComposed,
            int depth,
            ref ulong nextEntity)
        {
            if (depth >= MaxPrefabInstanceDepth)
            {
                return;
            }

            string? prefabPath = guidIndex.Resolve(instance.SourceGuid);
            if (prefabPath == null || !File.Exists(prefabPath))
            {
                return;
            }

            (PrefabFileInfo file, PrefabParseState prefabState) = ParsePrefabFile(prefabPath);
            List<PrefabModification> direct = new List<PrefabModification>();
            List<PrefabModification> nextComposed = new List<PrefabModification>(inheritedComposed);
            SplitPrefabModifications(instance, inheritedComposed, direct, nextComposed);
            Dictionary<string, ulong> localGoEntities = SeedOwnPrefabEntities(
                file,
                prefabState,
                direct,
                parentEntity,
                ref nextEntity,
                out Dictionary<string, string> localTransformGameObjects);

            for (int index = 0; index < file.Instances.Count; index++)
            {
                PrefabInstanceInfo nested = file.Instances[index];
                ulong nestedParent = ResolvePrefabParentEntity(nested.TransformParentFileId, localTransformGameObjects, localGoEntities, parentEntity);
                ExpandPrefabInstanceIntoScene(nested, guidIndex, nestedParent, nextComposed, depth + 1, ref nextEntity);
            }

            nextEntity += (ulong)instance.AddedGameObjectFileIds.Count;
        }

        private static void SplitPrefabModifications(
            PrefabInstanceInfo instance,
            List<PrefabModification> inheritedComposed,
            List<PrefabModification> direct,
            List<PrefabModification> nextComposed)
        {
            string guid = instance.SourceGuid;
            for (int i = 0; i < instance.Modifications.Count; i++)
            {
                PrefabModification mod = instance.Modifications[i];
                if (string.IsNullOrEmpty(mod.TargetGuid) || string.Equals(mod.TargetGuid, guid, StringComparison.Ordinal))
                {
                    direct.Add(mod);
                }
                else
                {
                    nextComposed.Add(mod);
                }
            }

            for (int i = 0; i < inheritedComposed.Count; i++)
            {
                PrefabModification mod = inheritedComposed[i];
                if (string.Equals(mod.TargetGuid, guid, StringComparison.Ordinal))
                {
                    direct.Add(mod);
                }
            }
        }

        private Dictionary<string, ulong> SeedOwnPrefabEntities(
            PrefabFileInfo file,
            PrefabParseState prefabState,
            List<PrefabModification> direct,
            ulong parentEntity,
            ref ulong nextEntity,
            out Dictionary<string, string> localTransformGameObjects)
        {
            Dictionary<string, ulong> localGoEntities = new Dictionary<string, ulong>(StringComparer.Ordinal);
            localTransformGameObjects = new Dictionary<string, string>(StringComparer.Ordinal);
            for (int i = 0; i < file.GameObjectFileIds.Count; i++)
            {
                string goFileId = file.GameObjectFileIds[i];
                if (!file.IsOwnGameObject(goFileId))
                {
                    continue;
                }

                ulong entity = nextEntity++;
                localGoEntities[goFileId] = entity;
                string name = file.GameObjectNames.TryGetValue(goFileId, out string? parsedName) && !string.IsNullOrEmpty(parsedName)
                    ? parsedName
                    : "GameObject";
                ApplyPrefabNameModifications(ref name, direct, goFileId);
                _sceneObjectNames[entity] = name;
            }

            SeedOwnPrefabTransforms(file, direct, parentEntity, localGoEntities, localTransformGameObjects);
            SeedOwnPrefabPhysics(file, localGoEntities);
            CollectPrefabScriptFields(prefabState, direct, localGoEntities);
            return localGoEntities;
        }

        /// <summary>
        /// Records the serialized-field overrides an instance applies to the
        /// MonoBehaviour components of the prefab it instantiates, so the script
        /// sees them before its Awake. The key carries the GameObject entity,
        /// because one GameObject entity can hold several scripts.
        /// </summary>
        private void CollectPrefabScriptFields(
            PrefabParseState prefabState,
            List<PrefabModification> direct,
            Dictionary<string, ulong> localGoEntities)
        {
            if (prefabState.ComponentCount == 0)
            {
                return;
            }

            Dictionary<(ulong Entity, ulong GuidHi, ulong GuidLo), Dictionary<string, string>> fieldsByScript =
                new Dictionary<(ulong, ulong, ulong), Dictionary<string, string>>();

            // The prefab's own values come first: the instance overrides are
            // applied on top of them, so an override wins over the prefab.
            foreach (PrefabScriptComponent component in prefabState.Components)
            {
                if (component.OwnFields.Count == 0)
                {
                    continue;
                }

                if (!localGoEntities.TryGetValue(component.GameObjectFileId, out ulong ownEntity))
                {
                    continue;
                }

                if (!TryParseScriptGuid(component.ScriptGuid, out ulong ownGuidHi, out ulong ownGuidLo))
                {
                    continue;
                }

                if (Scripting.ScriptGlueRegistry.GetBuiltInUiComponent(ownGuidHi, ownGuidLo)
                    != Scripting.ScriptGlueRegistry.BuiltInUiComponent.None)
                {
                    // The built-in UI components carry their state in the UI
                    // records of the scene, not in a field map.
                    continue;
                }

                (ulong Entity, ulong GuidHi, ulong GuidLo) ownKey = (ownEntity, ownGuidHi, ownGuidLo);
                if (!fieldsByScript.TryGetValue(ownKey, out Dictionary<string, string>? ownFields))
                {
                    ownFields = new Dictionary<string, string>(StringComparer.Ordinal);
                    fieldsByScript[ownKey] = ownFields;
                }

                foreach (KeyValuePair<string, string> field in component.OwnFields)
                {
                    string? ownEncoded = EncodePrefabScriptFieldValue(field.Value);
                    if (ownEncoded == null)
                    {
                        continue;
                    }

                    ownFields[field.Key] = ownEncoded;
                }
            }

            for (int index = 0; index < direct.Count; index++)
            {
                PrefabModification modification = direct[index];
                string propertyPath = modification.PropertyPath;
                if (propertyPath.Length == 0
                    || propertyPath.Contains('.', StringComparison.Ordinal)
                    || propertyPath.Contains('[', StringComparison.Ordinal))
                {
                    continue;
                }

                if (!prefabState.TryGetComponent(modification.TargetFileId, out PrefabScriptComponent? component)
                    || component == null)
                {
                    continue;
                }

                if (!localGoEntities.TryGetValue(component.GameObjectFileId, out ulong entity))
                {
                    continue;
                }

                if (!TryParseScriptGuid(component.ScriptGuid, out ulong guidHi, out ulong guidLo))
                {
                    continue;
                }

                if (Scripting.ScriptGlueRegistry.GetBuiltInUiComponent(guidHi, guidLo)
                    != Scripting.ScriptGlueRegistry.BuiltInUiComponent.None)
                {
                    continue;
                }

                string? encoded = EncodePrefabScriptFieldValue(modification.Value);
                if (encoded == null)
                {
                    continue;
                }

                (ulong Entity, ulong GuidHi, ulong GuidLo) key = (entity, guidHi, guidLo);
                if (!fieldsByScript.TryGetValue(key, out Dictionary<string, string>? fields))
                {
                    fields = new Dictionary<string, string>(StringComparer.Ordinal);
                    fieldsByScript[key] = fields;
                }

                fields[propertyPath] = encoded;
            }

            foreach (KeyValuePair<(ulong Entity, ulong GuidHi, ulong GuidLo), Dictionary<string, string>> entry in fieldsByScript)
            {
                _sceneScriptFields[entry.Key] = BuildPrefabScriptFieldsJson(entry.Value);
            }
        }

        /// <summary>
        /// Encodes an authored field value as JSON. The bridge does not know the
        /// field type, so 0 and 1 become the JSON booleans the glue reads for a
        /// bool field, a number stays a number, and everything else is a string.
        /// </summary>
        private static string? EncodePrefabScriptFieldValue(string value)
        {
            if (string.IsNullOrEmpty(value))
            {
                return null;
            }

            if (string.Equals(value, "1", StringComparison.Ordinal))
            {
                return "true";
            }

            if (string.Equals(value, "0", StringComparison.Ordinal))
            {
                return "false";
            }

            if (int.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out int intValue))
            {
                return intValue.ToString(CultureInfo.InvariantCulture);
            }

            if (float.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out float floatValue)
                && float.IsFinite(floatValue))
            {
                return floatValue.ToString("R", CultureInfo.InvariantCulture);
            }

            return QuoteJsonString(value);
        }

        private static string BuildPrefabScriptFieldsJson(Dictionary<string, string> fields)
        {
            StringBuilder builder = new StringBuilder();
            builder.Append('{');
            bool first = true;
            foreach (KeyValuePair<string, string> field in fields)
            {
                if (!first)
                {
                    builder.Append(',');
                }

                first = false;
                builder.Append(QuoteJsonString(field.Key)).Append(':').Append(field.Value);
            }

            builder.Append('}');
            return builder.ToString();
        }

        private static string QuoteJsonString(string value)
        {
            StringBuilder builder = new StringBuilder(value.Length + 2);
            builder.Append('"');
            for (int index = 0; index < value.Length; index++)
            {
                char character = value[index];
                switch (character)
                {
                    case '"':
                        builder.Append("\\\"");
                        break;
                    case '\\':
                        builder.Append("\\\\");
                        break;
                    case '\b':
                        builder.Append("\\b");
                        break;
                    case '\f':
                        builder.Append("\\f");
                        break;
                    case '\n':
                        builder.Append("\\n");
                        break;
                    case '\r':
                        builder.Append("\\r");
                        break;
                    case '\t':
                        builder.Append("\\t");
                        break;
                    default:
                        if (character < ' ')
                        {
                            builder.Append("\\u").Append(((int)character).ToString("x4", CultureInfo.InvariantCulture));
                        }
                        else
                        {
                            builder.Append(character);
                        }

                        break;
                }
            }

            builder.Append('"');
            return builder.ToString();
        }

        private void SeedOwnPrefabTransforms(
            PrefabFileInfo file,
            List<PrefabModification> direct,
            ulong parentEntity,
            Dictionary<string, ulong> localGoEntities,
            Dictionary<string, string> localTransformGameObjects)
        {
            for (int i = 0; i < file.Transforms.Count; i++)
            {
                ParsedTransformRecord tr = file.Transforms[i];
                if (!localGoEntities.ContainsKey(tr.GameObjectFileId))
                {
                    continue;
                }

                localTransformGameObjects[tr.TransformFileId] = tr.GameObjectFileId;
            }

            for (int i = 0; i < file.Transforms.Count; i++)
            {
                ParsedTransformRecord tr = file.Transforms[i];
                if (!localGoEntities.TryGetValue(tr.GameObjectFileId, out ulong entity))
                {
                    continue;
                }

                Vector3 position = tr.Position;
                Quaternion rotation = tr.Rotation;
                Vector3 scale = tr.Scale;
                ApplyPrefabModifications(ref position, ref rotation, ref scale, direct, tr.TransformFileId);
                _sceneTransforms[entity] = new SceneTransformMetadata(position, rotation, scale);
                ulong fatherEntity = ResolvePrefabParentEntity(tr.FatherFileId, localTransformGameObjects, localGoEntities, parentEntity);
                if (fatherEntity != 0)
                {
                    _sceneParentEntities[entity] = fatherEntity;
                }
            }
        }

        private static ulong ResolvePrefabParentEntity(
            string fatherTransformFileId,
            Dictionary<string, string> localTransformGameObjects,
            Dictionary<string, ulong> localGoEntities,
            ulong fallbackParentEntity)
        {
            if (!string.IsNullOrEmpty(fatherTransformFileId)
                && fatherTransformFileId != "0"
                && localTransformGameObjects.TryGetValue(fatherTransformFileId, out string? fatherGoId)
                && localGoEntities.TryGetValue(fatherGoId, out ulong fatherEntity))
            {
                return fatherEntity;
            }

            return fallbackParentEntity;
        }

        private static void ApplyPrefabNameModifications(
            ref string name,
            List<PrefabModification> modifications,
            string gameObjectFileId)
        {
            for (int i = 0; i < modifications.Count; i++)
            {
                PrefabModification mod = modifications[i];
                if (string.Equals(mod.TargetFileId, gameObjectFileId, StringComparison.Ordinal)
                    && string.Equals(mod.PropertyPath, "m_Name", StringComparison.Ordinal)
                    && !string.IsNullOrEmpty(mod.Value))
                {
                    name = mod.Value;
                }
            }
        }
        private static void ApplyPrefabModifications(
            ref Vector3 position,
            ref Quaternion rotation,
            ref Vector3 scale,
            List<PrefabModification> modifications,
            string rootTransformFileId)
        {
            for (int index = 0; index < modifications.Count; index++)
            {
                PrefabModification modification = modifications[index];
                if (!string.Equals(modification.TargetFileId, rootTransformFileId, StringComparison.Ordinal))
                {
                    continue;
                }

                string propertyPath = modification.PropertyPath;
                if (!propertyPath.StartsWith("m_LocalPosition.", StringComparison.Ordinal)
                    && !propertyPath.StartsWith("m_LocalRotation.", StringComparison.Ordinal)
                    && !propertyPath.StartsWith("m_LocalScale.", StringComparison.Ordinal))
                {
                    continue;
                }

                if (!float.TryParse(modification.Value, NumberStyles.Float, CultureInfo.InvariantCulture, out float value))
                {
                    continue;
                }

                string axis = propertyPath.Substring(propertyPath.LastIndexOf('.') + 1);
                if (propertyPath.StartsWith("m_LocalPosition.", StringComparison.Ordinal))
                {
                    position = axis switch
                    {
                        "x" => new Vector3(value, position.y, position.z),
                        "y" => new Vector3(position.x, value, position.z),
                        "z" => new Vector3(position.x, position.y, value),
                        _ => position,
                    };
                }
                else if (propertyPath.StartsWith("m_LocalRotation.", StringComparison.Ordinal))
                {
                    rotation = axis switch
                    {
                        "x" => new Quaternion(value, rotation.y, rotation.z, rotation.w),
                        "y" => new Quaternion(rotation.x, value, rotation.z, rotation.w),
                        "z" => new Quaternion(rotation.x, rotation.y, value, rotation.w),
                        "w" => new Quaternion(rotation.x, rotation.y, rotation.z, value),
                        _ => rotation,
                    };
                }
                else
                {
                    scale = axis switch
                    {
                        "x" => new Vector3(value, scale.y, scale.z),
                        "y" => new Vector3(scale.x, value, scale.z),
                        "z" => new Vector3(scale.x, scale.y, value),
                        _ => scale,
                    };
                }
            }
        }

        private static (PrefabFileInfo File, PrefabParseState State) ParsePrefabFile(string path)
        {
            PrefabFileInfo info = new PrefabFileInfo();
            PrefabParseState prefabState = new PrefabParseState();
            string[] lines = File.ReadAllLines(path);
            SceneDocumentParseState state = new SceneDocumentParseState();
            for (int index = 0; index < lines.Length; index++)
            {
                string rawLine = lines[index];
                string line = rawLine.Trim();
                if (line.StartsWith("--- !u!", StringComparison.Ordinal))
                {
                    FlushPrefabStateToInfo(info, prefabState, state);
                    ParseDocumentHeader(line, out state.CurrentClassId, out state.CurrentFileId);
                    ResetPrefabParseState(state);
                    prefabState.ResetDocument();
                    if (state.CurrentClassId == PREFAB_INSTANCE_CLASS)
                    {
                        state.CurrentPrefabInstance = new PrefabInstanceInfo { FileId = state.CurrentFileId };
                        info.Instances.Add(state.CurrentPrefabInstance);
                    }
                    continue;
                }

                ApplyPrefabLineToState(info, prefabState, state, line, MeasureIndent(rawLine));
            }

            FlushPrefabStateToInfo(info, prefabState, state);
            foreach (PrefabInstanceInfo prefabInstance in info.Instances)
            {
                foreach (string addedFileId in prefabInstance.AddedGameObjectFileIds)
                {
                    info.AddedGameObjectFileIds.Add(addedFileId);
                }
            }

            return (info, prefabState);
        }

        private static void ResetPrefabParseState(SceneDocumentParseState state)
        {
            state.CurrentGameObjectFileId = string.Empty;
            state.CurrentName = string.Empty;
            state.CurrentFatherFileId = string.Empty;
            state.CurrentLocalPosition = Vector3.zero;
            state.CurrentLocalRotation = Quaternion.identity;
            state.CurrentLocalScale = Vector3.one;
            state.CurrentMass = 1f;
            state.CurrentUseGravity = true;
            state.CurrentIsKinematic = false;
            state.CurrentRadius = 0.5f;
            state.CurrentHeight = 2f;
            state.CurrentDirection = 1;
            state.CurrentIsTrigger = false;
            state.CurrentCenter = Vector3.zero;
            state.CurrentSize = Vector3.one;
            state.CurrentPrefabInstance = null;
            state.CurrentModificationTarget = string.Empty;
            state.CurrentModificationTargetGuid = string.Empty;
            state.CurrentModificationProperty = null;
            ResetSceneWheelState(state);
        }

        private static void ApplyPrefabLineToState(PrefabFileInfo info, PrefabParseState prefabState, SceneDocumentParseState state, string line, int indent)
        {
            if (state.CurrentClassId == GAME_OBJECT_CLASS)
            {
                if (line.StartsWith("m_PrefabInstance:", StringComparison.Ordinal))
                {
                    string owner = ExtractFileId(line);
                    if (owner.Length > 0 && owner != "0" && state.CurrentFileId.Length > 0)
                    {
                        info.GameObjectPrefabInstanceFileIds[state.CurrentFileId] = owner;
                    }
                }
                else if (line.StartsWith("m_Name:", StringComparison.Ordinal))
                {
                    state.CurrentName = ParseStringValue(line);
                }
            }
            else if (state.CurrentClassId == TRANSFORM_CLASS)
            {
                ApplyPrefabTransformLine(state, line);
            }
            else if (state.CurrentClassId == 54)
            {
                ApplyPrefabRigidbodyLine(state, line);
            }
            else if (state.CurrentClassId == 65 || state.CurrentClassId == 135 || state.CurrentClassId == 136)
            {
                ApplyPrefabColliderLine(state, line);
            }
            else if (state.CurrentClassId == WHEEL_COLLIDER_CLASS)
            {
                ApplyWheelColliderLine(state, line);
            }
            else if (state.CurrentClassId == MONO_BEHAVIOUR_CLASS)
            {
                ApplyPrefabMonoBehaviourLine(prefabState, line, indent);
            }
            else if (state.CurrentClassId == PREFAB_INSTANCE_CLASS && state.CurrentPrefabInstance != null)
            {
                ApplyPrefabInstanceLine(prefabState, state, line);
            }
        }

        private static void ApplyPrefabMonoBehaviourLine(PrefabParseState prefabState, string line, int indent)
        {
            if (line.StartsWith("m_GameObject:", StringComparison.Ordinal))
            {
                prefabState.CurrentGameObjectFileId = ExtractFileId(line);
            }
            else if (line.StartsWith("m_Script:", StringComparison.Ordinal))
            {
                prefabState.CurrentScriptGuid = ExtractGuidValue(line);
            }
            else if (prefabState.FieldLevel.Accepts(indent)
                && TryParseScriptOwnField(line, out string key, out string value))
            {
                prefabState.CurrentOwnFields[key] = value;
            }
        }

        private static void ApplyPrefabTransformLine(SceneDocumentParseState state, string line)
        {
            if (line.StartsWith("m_GameObject:", StringComparison.Ordinal))
            {
                state.CurrentGameObjectFileId = ExtractFileId(line);
            }
            else if (line.StartsWith("m_Father:", StringComparison.Ordinal))
            {
                state.CurrentFatherFileId = ExtractFileId(line);
            }
            else if (line.StartsWith("m_LocalPosition:", StringComparison.Ordinal))
            {
                state.CurrentLocalPosition = ParseVector3Value(line, Vector3.zero);
            }
            else if (line.StartsWith("m_LocalRotation:", StringComparison.Ordinal))
            {
                state.CurrentLocalRotation = ParseQuaternionValue(line, Quaternion.identity);
            }
            else if (line.StartsWith("m_LocalScale:", StringComparison.Ordinal))
            {
                state.CurrentLocalScale = ParseVector3Value(line, Vector3.one);
            }
        }

        private static void ApplyPrefabRigidbodyLine(SceneDocumentParseState state, string line)
        {
            if (line.StartsWith("m_GameObject:", StringComparison.Ordinal))
            {
                state.CurrentGameObjectFileId = ExtractFileId(line);
            }
            else if (line.StartsWith("m_Mass:", StringComparison.Ordinal))
            {
                state.CurrentMass = ParseFloatValue(line, 1f);
            }
            else if (line.StartsWith("m_UseGravity:", StringComparison.Ordinal))
            {
                state.CurrentUseGravity = ParseBoolValue(line, true);
            }
            else if (line.StartsWith("m_IsKinematic:", StringComparison.Ordinal))
            {
                state.CurrentIsKinematic = ParseBoolValue(line, false);
            }
        }

        private static void ApplyPrefabColliderLine(SceneDocumentParseState state, string line)
        {
            if (line.StartsWith("m_GameObject:", StringComparison.Ordinal))
            {
                state.CurrentGameObjectFileId = ExtractFileId(line);
            }
            else if (line.StartsWith("m_IsTrigger:", StringComparison.Ordinal))
            {
                state.CurrentIsTrigger = ParseBoolValue(line, false);
            }
            else if (line.StartsWith("m_Radius:", StringComparison.Ordinal))
            {
                state.CurrentRadius = ParseFloatValue(line, 0.5f);
            }
            else if (line.StartsWith("m_Height:", StringComparison.Ordinal))
            {
                state.CurrentHeight = ParseFloatValue(line, 2f);
            }
            else if (line.StartsWith("m_Direction:", StringComparison.Ordinal))
            {
                state.CurrentDirection = (int)ParseFloatValue(line, 1f);
            }
            else if (line.StartsWith("m_Center:", StringComparison.Ordinal))
            {
                state.CurrentCenter = ParseVector3Value(line, Vector3.zero);
            }
            else if (line.StartsWith("m_Size:", StringComparison.Ordinal))
            {
                state.CurrentSize = ParseVector3Value(line, Vector3.one);
            }
        }

        private static void ApplyPrefabInstanceLine(PrefabParseState prefabState, SceneDocumentParseState state, string line)
        {
            PrefabInstanceInfo instance = state.CurrentPrefabInstance!;
            if (line.StartsWith("m_SourcePrefab:", StringComparison.Ordinal))
            {
                instance.SourceGuid = ExtractGuidValue(line);
            }
            else if (line.StartsWith("m_TransformParent:", StringComparison.Ordinal))
            {
                instance.TransformParentFileId = ExtractFileId(line);
            }
            else if (line.StartsWith("- target:", StringComparison.Ordinal))
            {
                state.CurrentModificationTarget = ExtractFileId(line);
                state.CurrentModificationTargetGuid = ExtractGuidValue(line);
                state.CurrentModificationProperty = null;
                prefabState.PendingModificationIndex = -1;
            }
            else if (line.StartsWith("propertyPath:", StringComparison.Ordinal))
            {
                state.CurrentModificationProperty = ParseStringValue(line);
            }
            else if (line.StartsWith("value:", StringComparison.Ordinal) && state.CurrentModificationProperty != null)
            {
                instance.Modifications.Add(new PrefabModification(
                    state.CurrentModificationTarget,
                    state.CurrentModificationTargetGuid,
                    state.CurrentModificationProperty,
                    ParseStringValue(line)));
                prefabState.PendingModificationIndex = instance.Modifications.Count - 1;
                state.CurrentModificationProperty = null;
            }
            else if (line.StartsWith("objectReference:", StringComparison.Ordinal))
            {
                string referenceFileId = ExtractFileId(line);
                if (referenceFileId.Length > 0
                    && referenceFileId != "0"
                    && prefabState.PendingModificationIndex >= 0)
                {
                    instance.Modifications.RemoveAt(prefabState.PendingModificationIndex);
                    prefabState.PendingModificationIndex = -1;
                }
            }
            else if (line.StartsWith("addedObject:", StringComparison.Ordinal))
            {
                string addedFileId = ExtractFileId(line);
                if (addedFileId.Length > 0)
                {
                    instance.AddedGameObjectFileIds.Add(addedFileId);
                }
            }
        }

        private static void FlushPrefabStateToInfo(PrefabFileInfo info, PrefabParseState prefabState, SceneDocumentParseState state)
        {
            if (state.CurrentClassId == GAME_OBJECT_CLASS && state.CurrentFileId.Length > 0)
            {
                info.GameObjectFileIds.Add(state.CurrentFileId);
                info.GameObjectNames[state.CurrentFileId] = state.CurrentName;
            }
            else if (state.CurrentClassId == TRANSFORM_CLASS && state.CurrentFileId.Length > 0)
            {
                info.Transforms.Add(new ParsedTransformRecord(
                    state.CurrentFileId,
                    state.CurrentGameObjectFileId,
                    state.CurrentFatherFileId,
                    state.CurrentLocalPosition,
                    state.CurrentLocalRotation,
                    state.CurrentLocalScale));
            }
            else if (state.CurrentClassId == WHEEL_COLLIDER_CLASS && state.CurrentGameObjectFileId.Length > 0)
            {
                info.WheelColliders.Add(WheelRecordFromState(state));
            }
            else if (state.CurrentClassId == MONO_BEHAVIOUR_CLASS && state.CurrentFileId.Length > 0)
            {
                prefabState.RecordComponent(state.CurrentFileId);
            }
            else
            {
                FlushPrefabPhysicsDocument(
                    info,
                    state.CurrentClassId,
                    state.CurrentGameObjectFileId,
                    state.CurrentMass,
                    state.CurrentUseGravity,
                    state.CurrentIsKinematic,
                    state.CurrentRadius,
                    state.CurrentHeight,
                    state.CurrentDirection,
                    state.CurrentIsTrigger,
                    state.CurrentCenter,
                    state.CurrentSize);
            }
        }

        private static void FlushPrefabPhysicsDocument(
            PrefabFileInfo info,
            int classId,
            string gameObjectFileId,
            float mass,
            bool useGravity,
            bool isKinematic,
            float radius,
            float height,
            int direction,
            bool isTrigger,
            Vector3 center,
            Vector3 size)
        {
            if (string.IsNullOrEmpty(gameObjectFileId))
            {
                return;
            }
            if (classId == 54)
            {
                info.Rigidbodies.Add(new ParsedRigidbodyRecord(gameObjectFileId, mass, useGravity, isKinematic));
            }
            else if (classId == 65)
            {
                info.BoxColliders.Add(new ParsedBoxColliderRecord(gameObjectFileId, size, center, isTrigger));
            }
            else if (classId == 135)
            {
                info.SphereColliders.Add(new ParsedSphereColliderRecord(gameObjectFileId, radius, center, isTrigger));
            }
            else if (classId == 136)
            {
                info.CapsuleColliders.Add(new ParsedCapsuleColliderRecord(gameObjectFileId, radius, height, direction, center, isTrigger));
            }
        }

        private void SeedOwnPrefabPhysics(PrefabFileInfo file, Dictionary<string, ulong> localGoEntities)
        {
            for (int i = 0; i < file.Rigidbodies.Count; i++)
            {
                ParsedRigidbodyRecord r = file.Rigidbodies[i];
                if (localGoEntities.TryGetValue(r.GameObjectFileId, out ulong entity))
                {
                    _sceneRigidbodies[entity] = new SceneRigidbodyMetadata(r.Mass, r.UseGravity, r.IsKinematic);
                }
            }
            for (int i = 0; i < file.SphereColliders.Count; i++)
            {
                ParsedSphereColliderRecord r = file.SphereColliders[i];
                if (localGoEntities.TryGetValue(r.GameObjectFileId, out ulong entity))
                {
                    _sceneSphereColliders[entity] = new SceneSphereColliderMetadata(r.Radius, r.Center, r.IsTrigger);
                }
            }
            for (int i = 0; i < file.BoxColliders.Count; i++)
            {
                ParsedBoxColliderRecord r = file.BoxColliders[i];
                if (localGoEntities.TryGetValue(r.GameObjectFileId, out ulong entity))
                {
                    _sceneBoxColliders[entity] = new SceneBoxColliderMetadata(r.Size, r.Center, r.IsTrigger);
                }
            }
            for (int i = 0; i < file.CapsuleColliders.Count; i++)
            {
                ParsedCapsuleColliderRecord r = file.CapsuleColliders[i];
                if (localGoEntities.TryGetValue(r.GameObjectFileId, out ulong entity))
                {
                    _sceneCapsuleColliders[entity] = new SceneCapsuleColliderMetadata(r.Radius, r.Height, r.Direction, r.Center, r.IsTrigger);
                }
            }
            for (int i = 0; i < file.WheelColliders.Count; i++)
            {
                ParsedWheelColliderRecord r = file.WheelColliders[i];
                if (localGoEntities.TryGetValue(r.GameObjectFileId, out ulong entity))
                {
                    _sceneWheels.Add(new SceneWheelRecord(entity, WheelSpecFromRecord(r)));
                }
            }
        }

        /// <summary>A MonoBehaviour component of a prefab: the GameObject it sits on, the script it runs and the fields it authors itself.</summary>
        private sealed class PrefabScriptComponent
        {
            public PrefabScriptComponent(string gameObjectFileId, string scriptGuid, Dictionary<string, string> ownFields)
            {
                GameObjectFileId = gameObjectFileId;
                ScriptGuid = scriptGuid;
                OwnFields = ownFields;
            }

            public string GameObjectFileId { get; }

            public string ScriptGuid { get; }

            /// <summary>The fields the component's own document authors.</summary>
            public Dictionary<string, string> OwnFields { get; }
        }

        /// <summary>
        /// Tracks the level the fields of a MonoBehaviour document sit at, so the
        /// lines of a nested block are not read as fields of the script.
        /// </summary>
        private sealed class ScriptFieldLevel
        {
            private int _indent = -1;

            /// <summary>True when a line at this indent is a field of the script.</summary>
            public bool Accepts(int indent)
            {
                if (_indent < 0)
                {
                    if (indent <= 0)
                    {
                        // The root key of the document carries no field.
                        return false;
                    }

                    _indent = indent;
                    return true;
                }

                return indent == _indent;
            }

            public void Reset()
            {
                _indent = -1;
            }
        }

        /// <summary>
        /// The keys every MonoBehaviour document carries. They belong to Unity,
        /// not to the script, so they never reach it.
        /// </summary>
        private static readonly string[] ScriptReservedKeys =
        {
            "m_ObjectHideFlags",
            "m_GameObject",
            "m_Script",
            "m_PrefabInstance",
            "m_CorrespondingSourceObject",
            "m_PrefabAsset",
            "serializedVersion",
        };

        /// <summary>
        /// The number of leading blanks a document line carries.
        /// </summary>
        private static int MeasureIndent(string rawLine)
        {
            int indent = 0;
            while (indent < rawLine.Length && (rawLine[indent] == ' ' || rawLine[indent] == '\t'))
            {
                indent++;
            }

            return indent;
        }

        /// <summary>
        /// Reads one `key: value` line of a MonoBehaviour document as a field the
        /// script owns. The value is the authored text, because the bridge does
        /// not know the field type. An object reference, a nested block and an
        /// array item are not values the line parser can type, so they are not
        /// fields of the script.
        /// </summary>
        private static bool TryParseScriptOwnField(string line, out string key, out string value)
        {
            key = string.Empty;
            value = string.Empty;
            int colon = line.IndexOf(':', StringComparison.Ordinal);
            if (colon <= 0)
            {
                return false;
            }

            key = line.Substring(0, colon).Trim();
            if (!IsScriptFieldName(key) || IsScriptReservedKey(key))
            {
                return false;
            }

            string raw = line.Substring(colon + 1).Trim();
            if (raw.Length == 0 || raw[0] == '{' || raw[0] == '[')
            {
                return false;
            }

            value = UnquoteYamlScalar(raw);
            return true;
        }

        private static bool IsScriptFieldName(string key)
        {
            if (key.Length == 0)
            {
                return false;
            }

            for (int index = 0; index < key.Length; index++)
            {
                char character = key[index];
                if (character == '_' || (character >= 'a' && character <= 'z') || (character >= 'A' && character <= 'Z'))
                {
                    continue;
                }

                if (index > 0 && character >= '0' && character <= '9')
                {
                    continue;
                }

                return false;
            }

            return true;
        }

        private static bool IsScriptReservedKey(string key)
        {
            for (int index = 0; index < ScriptReservedKeys.Length; index++)
            {
                if (string.Equals(ScriptReservedKeys[index], key, StringComparison.Ordinal))
                {
                    return true;
                }
            }

            return false;
        }

        /// <summary>
        /// The text of a scalar the document quotes, without the quotes.
        /// </summary>
        private static string UnquoteYamlScalar(string raw)
        {
            if (raw.Length >= 2 && (raw[0] == '"' || raw[0] == '\'') && raw[raw.Length - 1] == raw[0])
            {
                return UnescapeYamlString(raw.Substring(1, raw.Length - 2));
            }

            return raw;
        }

        /// <summary>
        /// The state the prefab parser keeps beside the shared document state:
        /// the MonoBehaviour components the prefab declares, keyed by the file id
        /// of the component, and the modification block it is reading.
        /// </summary>
        private sealed class PrefabParseState
        {
            private readonly Dictionary<string, PrefabScriptComponent> _components =
                new Dictionary<string, PrefabScriptComponent>(StringComparer.Ordinal);

            /// <summary>The GameObject the MonoBehaviour document being read sits on.</summary>
            public string CurrentGameObjectFileId { get; set; } = string.Empty;

            /// <summary>The script the MonoBehaviour document being read runs.</summary>
            public string CurrentScriptGuid { get; set; } = string.Empty;

            /// <summary>The fields the MonoBehaviour document being read authors itself.</summary>
            public Dictionary<string, string> CurrentOwnFields { get; } = new Dictionary<string, string>(StringComparer.Ordinal);

            /// <summary>The level the fields of the MonoBehaviour document being read sit at.</summary>
            public ScriptFieldLevel FieldLevel { get; } = new ScriptFieldLevel();

            /// <summary>The index of the modification an object reference line belongs to.</summary>
            public int PendingModificationIndex { get; set; } = -1;

            public int ComponentCount => _components.Count;

            /// <summary>The MonoBehaviour components the prefab declares.</summary>
            public IEnumerable<PrefabScriptComponent> Components => _components.Values;

            public void ResetDocument()
            {
                CurrentGameObjectFileId = string.Empty;
                CurrentScriptGuid = string.Empty;
                CurrentOwnFields.Clear();
                FieldLevel.Reset();
            }

            public void RecordComponent(string componentFileId)
            {
                if (componentFileId.Length == 0 || CurrentScriptGuid.Length == 0)
                {
                    return;
                }

                _components[componentFileId] = new PrefabScriptComponent(
                    CurrentGameObjectFileId,
                    CurrentScriptGuid,
                    new Dictionary<string, string>(CurrentOwnFields, StringComparer.Ordinal));
            }

            public bool TryGetComponent(string componentFileId, out PrefabScriptComponent? component) =>
                _components.TryGetValue(componentFileId, out component);
        }
    }
}
