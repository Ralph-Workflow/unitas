using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using UnityEngine;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost
    {
        private static bool IsCookedScenePath(string scenePath)
        {
            Span<byte> prefix = stackalloc byte[4];
            using FileStream stream = File.OpenRead(scenePath);
            return stream.Read(prefix) == prefix.Length
                && prefix[0] == (byte)'U'
                && prefix[1] == (byte)'C'
                && prefix[2] == (byte)'S'
                && prefix[3] == (byte)'N';
        }

        private void ParseCookedSceneRecords(string scenePath)
        {
            byte[] payload = File.ReadAllBytes(scenePath);
            if (payload.Length < 48)
            {
                throw new InvalidDataException("The cooked scene header is truncated.");
            }

            ulong jsonLength = BitConverter.ToUInt64(payload, 8);
            if (jsonLength > (ulong)(payload.Length - 48) || jsonLength > int.MaxValue)
            {
                throw new InvalidDataException("The cooked scene body length is invalid.");
            }

            _sceneParentEntities.Clear();

            using JsonDocument document = JsonDocument.Parse(payload.AsMemory(48, (int)jsonLength));
            JsonElement root = document.RootElement;
            JsonElement nodes = RequiredCookedArray(root, "nodes");
            MaterializeCookedNodes(nodes);
            MaterializeCookedBodies(RequiredCookedArray(root, "bodies"));
            MaterializeCookedCameras(RequiredCookedArray(root, "cameras"));
            MaterializeCookedAudio(RequiredCookedArray(root, "audio"));
            MaterializeCookedUi(root);
            _nextSceneEntityBase += (ulong)nodes.GetArrayLength();
        }

        private static JsonElement RequiredCookedArray(JsonElement root, string name)
        {
            if (!root.TryGetProperty(name, out JsonElement value) || value.ValueKind != JsonValueKind.Array)
            {
                throw new InvalidDataException("The cooked scene section '" + name + "' is missing or invalid.");
            }
            return value;
        }

        private void MaterializeCookedNodes(JsonElement records)
        {
            foreach (JsonElement record in records.EnumerateArray())
            {
                ulong entity = CookedEntity(record.GetProperty("id"));
                _sceneObjectNames[entity] = record.GetProperty("name").GetString() ?? string.Empty;
                _sceneTransforms[entity] = new SceneTransformMetadata(
                    ReadVector3(record.GetProperty("translation")),
                    ReadQuaternion(record.GetProperty("rotation")),
                    ReadVector3(record.GetProperty("scale")));
                JsonElement parent = record.GetProperty("parent");
                if (parent.ValueKind == JsonValueKind.Number)
                {
                    _sceneParentEntities[entity] = CookedEntity(parent);
                }
            }
        }

        private void MaterializeCookedBodies(JsonElement records)
        {
            foreach (JsonElement record in records.EnumerateArray())
            {
                ulong entity = CookedEntity(record.GetProperty("entity"));
                int layer = record.GetProperty("layer").GetInt32();
                if (layer != 0)
                {
                    _sceneObjectLayers[entity] = layer;
                }

                JsonElement rigidbody = record.GetProperty("rigidbody");
                if (rigidbody.ValueKind == JsonValueKind.Object)
                {
                    _sceneRigidbodies[entity] = new SceneRigidbodyMetadata(
                        rigidbody.GetProperty("mass").GetSingle(),
                        rigidbody.GetProperty("use_gravity").GetBoolean(),
                        rigidbody.GetProperty("is_kinematic").GetBoolean());
                }

                foreach (JsonElement collider in record.GetProperty("colliders").EnumerateArray())
                {
                    MaterializeCookedCollider(entity, collider);
                }
            }
        }

        private void MaterializeCookedCollider(ulong entity, JsonElement record)
        {
            bool isTrigger = record.GetProperty("is_trigger").GetBoolean();
            JsonElement kind = record.GetProperty("kind");
            if (kind.TryGetProperty("Box", out JsonElement box))
            {
                _sceneBoxColliders[entity] = new SceneBoxColliderMetadata(
                    ReadVector3(box.GetProperty("size")),
                    ReadVector3(box.GetProperty("center")),
                    isTrigger);
            }
            else if (kind.TryGetProperty("Sphere", out JsonElement sphere))
            {
                _sceneSphereColliders[entity] = new SceneSphereColliderMetadata(
                    sphere.GetProperty("radius").GetSingle(),
                    ReadVector3(sphere.GetProperty("center")),
                    isTrigger);
            }
            else if (kind.TryGetProperty("Capsule", out JsonElement capsule))
            {
                _sceneCapsuleColliders[entity] = new SceneCapsuleColliderMetadata(
                    capsule.GetProperty("radius").GetSingle(),
                    capsule.GetProperty("height").GetSingle(),
                    capsule.GetProperty("direction").GetInt32(),
                    ReadVector3(capsule.GetProperty("center")),
                    isTrigger);
            }
            else if (kind.TryGetProperty("Mesh", out JsonElement mesh))
            {
                _sceneMeshColliders[entity] = new SceneMeshColliderMetadata(
                    "cooked",
                    string.Empty,
                    mesh.GetProperty("convex").GetBoolean(),
                    isTrigger,
                    ReadVector3(mesh.GetProperty("center")));
            }
        }

        private void MaterializeCookedCameras(JsonElement records)
        {
            foreach (JsonElement record in records.EnumerateArray())
            {
                ulong entity = CookedEntity(record.GetProperty("entity"));
                Vector3 background = ReadVector3(record.GetProperty("background_color"));
                _sceneCameras[entity] = new SceneCameraSettings(
                    new Color(background.x, background.y, background.z, 1f),
                    record.GetProperty("field_of_view").GetSingle(),
                    record.GetProperty("near_clip_plane").GetSingle(),
                    record.GetProperty("far_clip_plane").GetSingle(),
                    record.GetProperty("orthographic").GetBoolean(),
                    record.GetProperty("orthographic_size").GetSingle());
                GameObject cameraOwner = EnsureSceneGameObject(entity);
                WireSceneParent(entity, cameraOwner);
                ApplySceneCameraComponent(entity, cameraOwner);
                _materializedSceneCameras.Add(cameraOwner);
            }
        }

        private void MaterializeCookedAudio(JsonElement records)
        {
            foreach (JsonElement record in records.EnumerateArray())
            {
                ulong entity = CookedEntity(record.GetProperty("entity"));
                _sceneAudioSources[entity] = new SceneAudioSourceMetadata(
                    string.Empty,
                    string.Empty,
                    "SceneAudioClip",
                    string.Empty,
                    string.Empty,
                    record.GetProperty("volume").GetSingle(),
                    record.GetProperty("pitch").GetSingle(),
                    record.GetProperty("spatial_blend").GetSingle(),
                    record.GetProperty("min_distance").GetSingle(),
                    record.GetProperty("max_distance").GetSingle(),
                    record.GetProperty("priority").GetInt32(),
                    record.GetProperty("looping").GetBoolean(),
                    record.GetProperty("play_on_awake").GetBoolean(),
                    record.GetProperty("mute").GetBoolean(),
                    record.GetProperty("enabled").GetBoolean());
            }
        }

        private void MaterializeCookedUi(JsonElement root)
        {
            foreach (JsonElement record in RequiredCookedArray(root, "canvases").EnumerateArray())
            {
                JsonElement scaler = record.GetProperty("scaler");
                if (scaler.ValueKind != JsonValueKind.Object)
                {
                    continue;
                }
                ulong entity = CookedEntity(record.GetProperty("entity"));
                _sceneUiComponents[(entity, Scripting.ScriptGlueRegistry.BuiltInUiComponent.CanvasScaler)] =
                    CookedUiRecord(
                        Scripting.ScriptGlueRegistry.BuiltInUiComponent.CanvasScaler,
                        true,
                        true,
                        string.Empty,
                        14f,
                        Color.white,
                        scaler.GetProperty("ui_scale_mode").GetInt32(),
                        ReadVector2(scaler.GetProperty("reference_resolution")),
                        scaler.GetProperty("screen_match_mode").GetInt32(),
                        scaler.GetProperty("match_width_or_height").GetSingle(),
                        false,
                        10,
                        40,
                        true);
            }

            foreach (JsonElement tagged in RequiredCookedArray(root, "ui_elements").EnumerateArray())
            {
                if (tagged.TryGetProperty("Text", out JsonElement text))
                {
                    AddCookedUiElement(text, Scripting.ScriptGlueRegistry.BuiltInUiComponent.Text);
                }
                else if (tagged.TryGetProperty("Image", out JsonElement image))
                {
                    AddCookedUiElement(image, Scripting.ScriptGlueRegistry.BuiltInUiComponent.Image);
                }
                else if (tagged.TryGetProperty("Button", out JsonElement button))
                {
                    AddCookedUiElement(button, Scripting.ScriptGlueRegistry.BuiltInUiComponent.Button);
                }
            }
        }

        private void AddCookedUiElement(JsonElement record, Scripting.ScriptGlueRegistry.BuiltInUiComponent kind)
        {
            ulong entity = CookedEntity(record.GetProperty("entity"));
            bool enabled = !record.TryGetProperty("enabled", out JsonElement enabledValue) || enabledValue.GetBoolean();
            bool interactable = !record.TryGetProperty("interactable", out JsonElement interactableValue) || interactableValue.GetBoolean();
            string text = record.TryGetProperty("text", out JsonElement textValue) ? textValue.GetString() ?? string.Empty : string.Empty;
            float fontSize = record.TryGetProperty("font_size", out JsonElement fontSizeValue) ? fontSizeValue.GetSingle() : 14f;
            Color color = record.TryGetProperty("color", out JsonElement colorValue) ? ReadColor(colorValue) : Color.white;
            bool bestFit = false;
            int resizeTextMin = 10;
            int resizeTextMax = 40;
            if (record.TryGetProperty("best_fit", out JsonElement bestFitValue) && bestFitValue.ValueKind == JsonValueKind.Object)
            {
                bestFit = bestFitValue.TryGetProperty("enabled", out JsonElement bestFitEnabled) && bestFitEnabled.GetBoolean();
                resizeTextMin = bestFitValue.TryGetProperty("min_size", out JsonElement bestFitMin) ? (int)bestFitMin.GetSingle() : 10;
                resizeTextMax = bestFitValue.TryGetProperty("max_size", out JsonElement bestFitMax) ? (int)bestFitMax.GetSingle() : 40;
            }

            bool richText = !record.TryGetProperty("rich_text", out JsonElement richTextValue) || richTextValue.GetBoolean();
            _sceneUiComponents[(entity, kind)] = CookedUiRecord(kind, enabled, interactable, text, fontSize, color, 1, new Vector2(800f, 600f), 0, 0.5f, bestFit, resizeTextMin, resizeTextMax, richText);
        }

        private static ParsedUiComponentRecord CookedUiRecord(
            Scripting.ScriptGlueRegistry.BuiltInUiComponent kind,
            bool enabled,
            bool interactable,
            string text,
            float fontSize,
            Color color,
            int scaleMode,
            Vector2 referenceResolution,
            int screenMatchMode,
            float matchWidthOrHeight,
            bool bestFit,
            int resizeTextMin,
            int resizeTextMax,
            bool richText)
        {
            return new ParsedUiComponentRecord(
                string.Empty,
                kind,
                enabled,
                interactable,
                text,
                fontSize,
                color,
                string.Empty,
                scaleMode,
                referenceResolution,
                screenMatchMode,
                matchWidthOrHeight,
                bestFit,
                resizeTextMin,
                resizeTextMax,
                richText);
        }

        private ulong CookedEntity(JsonElement value)
        {
            return _nextSceneEntityBase + value.GetUInt64();
        }

        private static Vector2 ReadVector2(JsonElement value)
        {
            JsonElement.ArrayEnumerator values = value.EnumerateArray();
            values.MoveNext();
            float x = values.Current.GetSingle();
            values.MoveNext();
            return new Vector2(x, values.Current.GetSingle());
        }

        private static Vector3 ReadVector3(JsonElement value)
        {
            JsonElement.ArrayEnumerator values = value.EnumerateArray();
            values.MoveNext();
            float x = values.Current.GetSingle();
            values.MoveNext();
            float y = values.Current.GetSingle();
            values.MoveNext();
            return new Vector3(x, y, values.Current.GetSingle());
        }

        private static Quaternion ReadQuaternion(JsonElement value)
        {
            JsonElement.ArrayEnumerator values = value.EnumerateArray();
            values.MoveNext();
            float x = values.Current.GetSingle();
            values.MoveNext();
            float y = values.Current.GetSingle();
            values.MoveNext();
            float z = values.Current.GetSingle();
            values.MoveNext();
            return new Quaternion(x, y, z, values.Current.GetSingle());
        }

        private static Color ReadColor(JsonElement value)
        {
            JsonElement.ArrayEnumerator values = value.EnumerateArray();
            values.MoveNext();
            float r = values.Current.GetSingle();
            values.MoveNext();
            float g = values.Current.GetSingle();
            values.MoveNext();
            float b = values.Current.GetSingle();
            values.MoveNext();
            return new Color(r, g, b, values.Current.GetSingle());
        }
    }
}
