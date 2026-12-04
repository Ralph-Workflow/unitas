using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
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
            MaterializeCookedScripts(RequiredCookedArray(root, "scripts"));
            MaterializeCookedBodies(RequiredCookedArray(root, "bodies"));
            MaterializeCookedRigidbodies2D(root);
            MaterializeCookedColliders2D(root);
            MaterializeCookedEffectors2D(root);
            MaterializeCookedCameras(RequiredCookedArray(root, "cameras"));
            MaterializeCookedAudio(RequiredCookedArray(root, "audio"));
            MaterializeCookedUi(root);
            _nextSceneEntityBase += (ulong)nodes.GetArrayLength();
        }

        /// <summary>
        /// Reads the scripts of a cooked payload. The cooker merges the prefab
        /// defaults and the instance modifications of a script into one field
        /// map, so the packaged player hands the script the same instance
        /// overrides the editor path hands it. The prefab defaults ride along
        /// in the packaged player only: the editor path hands the script the
        /// C# defaults until an instance overrides them.
        /// </summary>
        private void MaterializeCookedScripts(JsonElement records)
        {
            foreach (JsonElement record in records.EnumerateArray())
            {
                ulong entity = CookedEntity(record.GetProperty("entity"));
                string guid = record.GetProperty("guid").GetString() ?? string.Empty;
                if (!TryParseScriptGuid(guid, out ulong guidHi, out ulong guidLo))
                {
                    continue;
                }

                if (Scripting.ScriptGlueRegistry.GetBuiltInUiComponent(guidHi, guidLo)
                    != Scripting.ScriptGlueRegistry.BuiltInUiComponent.None)
                {
                    // The built-in UI components carry their state in the UI
                    // sections of the payload, which the bridge applies on its own.
                    continue;
                }

                if (!record.TryGetProperty("fields", out JsonElement fields) || fields.ValueKind != JsonValueKind.Object)
                {
                    continue;
                }

                string? fieldsJson = BuildCookedScriptFieldsJson(fields);
                if (fieldsJson == null)
                {
                    continue;
                }

                _sceneScriptFields[(entity, guidHi, guidLo)] = fieldsJson;
            }
        }

        /// <summary>
        /// Encodes the field map of one cooked script as the JSON object the
        /// script glue reads.
        /// </summary>
        private static string? BuildCookedScriptFieldsJson(JsonElement fields)
        {
            StringBuilder builder = new StringBuilder();
            bool first = true;
            foreach (JsonProperty field in fields.EnumerateObject())
            {
                if (field.Value.ValueKind != JsonValueKind.String)
                {
                    continue;
                }

                string? encoded = EncodeCookedScriptFieldValue(field.Value.GetString() ?? string.Empty);
                if (encoded == null)
                {
                    continue;
                }

                if (!first)
                {
                    builder.Append(',');
                }

                first = false;
                builder.Append(JsonSerializer.Serialize(field.Name)).Append(':').Append(encoded);
            }

            return builder.Length == 0 ? null : "{" + builder.ToString() + "}";
        }

        /// <summary>
        /// Encodes one authored field value as JSON. The bridge does not know the
        /// field type, so 0 and 1 become the JSON booleans the glue reads for a
        /// bool field, a number stays a number, and everything else is a string.
        /// </summary>
        private static string? EncodeCookedScriptFieldValue(string value)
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

            return JsonSerializer.Serialize(value);
        }

        /// <summary>
        /// Reads the 2D rigidbodies of a cooked payload. The section is optional,
        /// so a payload cooked before the 2D bodies existed still loads.
        /// </summary>
        private void MaterializeCookedRigidbodies2D(JsonElement root)
        {
            if (!root.TryGetProperty("rigidbodies_2d", out JsonElement records) || records.ValueKind != JsonValueKind.Array)
            {
                return;
            }

            foreach (JsonElement record in records.EnumerateArray())
            {
                ulong entity = CookedEntity(record.GetProperty("entity"));
                _sceneRigidbodies2D[entity] = new SceneRigidbody2DMetadata(
                    ToRigidbodyType2D(record.GetProperty("body_type").GetInt32()),
                    record.GetProperty("simulated").GetBoolean(),
                    record.GetProperty("mass").GetSingle(),
                    record.GetProperty("gravity_scale").GetSingle(),
                    ToRigidbodyInterpolation2D(record.GetProperty("interpolation").GetInt32()),
                    ToCollisionDetectionMode2D(record.GetProperty("collision_detection").GetInt32()),
                    (RigidbodyConstraints2D)record.GetProperty("constraints").GetInt32());
            }
        }

        /// <summary>
        /// Reads the 2D colliders of a cooked payload. The section is optional, so a
        /// payload cooked before the 2D colliders existed still loads. The payload
        /// brings the native colliders, so the bridge mirrors them into managed
        /// components instead of declaring them again: a second native box or circle
        /// collider would report every trigger of the scene twice.
        /// </summary>
        private void MaterializeCookedColliders2D(JsonElement root)
        {
            if (!root.TryGetProperty("colliders_2d", out JsonElement records) || records.ValueKind != JsonValueKind.Array)
            {
                return;
            }

            foreach (JsonElement record in records.EnumerateArray())
            {
                if (!record.GetProperty("enabled").GetBoolean())
                {
                    continue;
                }

                ulong entity = CookedEntity(record.GetProperty("entity"));
                ApplyCookedSceneLayer(entity, record.GetProperty("layer").GetInt32());
                Vector2 offset = ReadVector2(record.GetProperty("offset"));
                bool isTrigger = record.GetProperty("is_trigger").GetBoolean();
                bool usedByEffector = record.GetProperty("used_by_effector").GetBoolean();
                bool usedByComposite = record.GetProperty("used_by_composite").GetBoolean();
                JsonElement shape = record.GetProperty("shape");
                GameObject owner = EnsureSceneGameObject(entity);
                WireSceneParent(entity, owner);
                if (shape.TryGetProperty("Box", out JsonElement box))
                {
                    BoxCollider2D collider = CookedCollider<BoxCollider2D>(owner);
                    collider.size = ReadVector2(box.GetProperty("size"));
                    ApplyCookedColliderState(collider, offset, isTrigger, usedByEffector, usedByComposite);
                }
                else if (shape.TryGetProperty("Circle", out JsonElement circle))
                {
                    CircleCollider2D collider = CookedCollider<CircleCollider2D>(owner);
                    collider.radius = circle.GetProperty("radius").GetSingle();
                    ApplyCookedColliderState(collider, offset, isTrigger, usedByEffector, usedByComposite);
                }
                else if (shape.TryGetProperty("Capsule", out JsonElement capsule))
                {
                    CapsuleCollider2D collider = CookedCollider<CapsuleCollider2D>(owner);
                    collider.direction = capsule.GetProperty("direction").GetInt32();
                    collider.size = ReadVector2(capsule.GetProperty("size"));
                    ApplyCookedColliderState(collider, offset, isTrigger, usedByEffector, usedByComposite);
                }
                else if (shape.TryGetProperty("Polygon", out JsonElement polygon))
                {
                    PolygonCollider2D collider = CookedCollider<PolygonCollider2D>(owner);
                    collider.points = ReadVector2Array(polygon.GetProperty("vertices"));
                    ApplyCookedColliderState(collider, offset, isTrigger, usedByEffector, usedByComposite);
                }
                else if (shape.TryGetProperty("Edge", out JsonElement edge))
                {
                    EdgeCollider2D collider = CookedCollider<EdgeCollider2D>(owner);
                    collider.points = ReadVector2Array(edge.GetProperty("points"));
                    ApplyCookedColliderState(collider, offset, isTrigger, usedByEffector, usedByComposite);
                }
                else if (shape.TryGetProperty("Composite", out JsonElement composite))
                {
                    CompositeCollider2D collider = CookedCollider<CompositeCollider2D>(owner);
                    collider.geometryType = (CompositeCollider2D.GeometryType)composite.GetProperty("geometry_type").GetInt32();
                    collider.generationType = (CompositeCollider2D.GenerationType)composite.GetProperty("generation_type").GetInt32();
                    ApplyCookedColliderState(collider, offset, isTrigger, usedByEffector, false);
                }
            }
        }

        /// <summary>
        /// Reads the 2D effectors of a cooked payload. The section is optional, so a
        /// payload cooked before the 2D effectors existed still loads. The payload
        /// brings the native effectors, so the bridge only mirrors them into managed
        /// components.
        /// </summary>
        private void MaterializeCookedEffectors2D(JsonElement root)
        {
            if (!root.TryGetProperty("effectors_2d", out JsonElement records) || records.ValueKind != JsonValueKind.Array)
            {
                return;
            }

            foreach (JsonElement record in records.EnumerateArray())
            {
                if (!record.GetProperty("enabled").GetBoolean())
                {
                    continue;
                }

                ulong entity = CookedEntity(record.GetProperty("entity"));
                JsonElement kind = record.GetProperty("kind");
                GameObject owner = EnsureSceneGameObject(entity);
                WireSceneParent(entity, owner);
                if (kind.TryGetProperty("Platform", out JsonElement platform))
                {
                    PlatformEffector2D effector = owner.GetComponent<PlatformEffector2D>() ?? owner.AddComponent<PlatformEffector2D>();
                    effector.useOneWay = platform.GetProperty("use_one_way").GetBoolean();
                    effector.surfaceArc = platform.GetProperty("surface_arc").GetSingle();
                    effector.rotationalOffset = platform.GetProperty("rotational_offset").GetSingle();
                    effector.sideArc = platform.GetProperty("side_arc").GetSingle();
                    effector.useSideFriction = platform.GetProperty("use_side_friction").GetBoolean();
                    effector.useSideBounce = platform.GetProperty("use_side_bounce").GetBoolean();
                }
                else if (kind.TryGetProperty("Surface", out JsonElement surface))
                {
                    SurfaceEffector2D effector = owner.GetComponent<SurfaceEffector2D>() ?? owner.AddComponent<SurfaceEffector2D>();
                    effector.speed = surface.GetProperty("speed").GetSingle();
                    effector.forceScale = surface.GetProperty("force_scale").GetSingle();
                    effector.useFriction = surface.GetProperty("use_friction").GetBoolean();
                    effector.useBounce = surface.GetProperty("use_bounce").GetBoolean();
                }
            }
        }

        /// <summary>
        /// Keeps the layer a cooked object carries, so the managed object and the
        /// native collider of a 2D object report the layer the scene names.
        /// </summary>
        private void ApplyCookedSceneLayer(ulong entity, int layer)
        {
            if (layer != 0 && !_sceneObjectLayers.ContainsKey(entity))
            {
                _sceneObjectLayers[entity] = layer;
            }
        }

        /// <summary>The managed collider of a cooked object.</summary>
        private static T CookedCollider<T>(GameObject owner) where T : Component, new()
        {
            T? existing = owner.GetComponent<T>();
            return existing ?? owner.AddComponent<T>();
        }

        /// <summary>
        /// Applies the state a cooked collider carries to its managed component.
        /// </summary>
        private static void ApplyCookedColliderState(
            Collider2D collider,
            Vector2 offset,
            bool isTrigger,
            bool usedByEffector,
            bool usedByComposite)
        {
            collider.offset = offset;
            collider.isTrigger = isTrigger;
            collider.usedByEffector = usedByEffector;
            if (usedByComposite)
            {
                collider.usedByComposite = true;
            }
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

                MaterializeCookedWheelRecords(entity, record);
            }

            MaterializeCookedWheelComponents();
        }

        /// <summary>The authored parameters of one cooked wheel.</summary>
        private struct CookedWheelRecord
        {
            public ulong Entity;
            public float Radius;
            public float Mass;
            public float Damping;
            public float SuspensionDistance;
            public float Spring;
            public float Damper;
            public float TargetPosition;
            public float MotorTorque;
            public float BrakeTorque;
            public float SteerAngle;
            public WheelFrictionCurve ForwardFriction;
            public WheelFrictionCurve SidewaysFriction;
            public Vector3 Center;
        }

        private readonly List<CookedWheelRecord> _cookedWheelRecords = new List<CookedWheelRecord>();

        private void MaterializeCookedWheelRecords(ulong entity, JsonElement record)
        {
            if (!record.TryGetProperty("wheels", out JsonElement wheels) || wheels.ValueKind != JsonValueKind.Array)
            {
                return;
            }

            foreach (JsonElement wheel in wheels.EnumerateArray())
            {
                CookedWheelRecord parsed = new CookedWheelRecord
                {
                    Entity = entity,
                    Radius = (float)wheel.GetProperty("radius").GetDouble(),
                    Mass = (float)wheel.GetProperty("mass").GetDouble(),
                    Damping = (float)wheel.GetProperty("damping").GetDouble(),
                    SuspensionDistance = (float)wheel.GetProperty("suspension_distance").GetDouble(),
                    Spring = (float)wheel.GetProperty("spring").GetDouble(),
                    Damper = (float)wheel.GetProperty("damper").GetDouble(),
                    TargetPosition = (float)wheel.GetProperty("target_position").GetDouble(),
                    MotorTorque = (float)wheel.GetProperty("motor_torque").GetDouble(),
                    BrakeTorque = (float)wheel.GetProperty("brake_torque").GetDouble(),
                    SteerAngle = (float)wheel.GetProperty("steer_angle").GetDouble(),
                    ForwardFriction = ReadCookedFriction(wheel, "forward_friction"),
                    SidewaysFriction = ReadCookedFriction(wheel, "sideways_friction"),
                    Center = ReadVector3(wheel.GetProperty("center")),
                };
                if (!IsUsableCookedWheel(parsed))
                {
                    continue;
                }

                _cookedWheelRecords.Add(parsed);
            }
        }

        /// <summary>
        /// Keeps the wheels the native wheel vehicle accepts. The native drops a wheel
        /// whose description is invalid, so the managed side drops the same wheels to
        /// keep the wheel indices aligned.
        /// </summary>
        private static bool IsUsableCookedWheel(CookedWheelRecord wheel)
        {
            return wheel.Radius > 0f
                && wheel.Mass > 0f
                && wheel.SuspensionDistance > 0f
                && wheel.Spring >= 0f
                && wheel.Damper >= 0f
                && wheel.TargetPosition >= 0f
                && wheel.TargetPosition <= 1f
                && wheel.BrakeTorque >= 0f;
        }

        /// <summary>
        /// Creates the managed wheel components of the cooked scene. The native
        /// builds the wheel vehicle of the nearest rigidbody ancestor and appends
        /// the wheel of every binding to it in the order the cooked bodies name
        /// them, so the Nth wheel of a vehicle is the Nth native wheel of that
        /// vehicle. The binding is ordinal: a wheel is addressed by its place in
        /// the vehicle, never by the position it stands at.
        /// </summary>
        private void MaterializeCookedWheelComponents()
        {
            List<CookedWheelRecord> records = new List<CookedWheelRecord>(_cookedWheelRecords);
            _cookedWheelRecords.Clear();
            if (records.Count == 0)
            {
                return;
            }

            Dictionary<ulong, List<CookedWheelRecord>> vehicleWheels = new Dictionary<ulong, List<CookedWheelRecord>>();
            foreach (CookedWheelRecord record in records)
            {
                ulong vehicleEntity = ResolveCookedVehicleEntity(record.Entity);
                if (vehicleEntity == 0)
                {
                    continue;
                }

                if (!vehicleWheels.TryGetValue(vehicleEntity, out List<CookedWheelRecord>? slots))
                {
                    slots = new List<CookedWheelRecord>();
                    vehicleWheels[vehicleEntity] = slots;
                }

                slots.Add(record);
            }

            foreach (KeyValuePair<ulong, List<CookedWheelRecord>> pair in vehicleWheels)
            {
                GameObject root = EnsureSceneGameObject(pair.Key);
                WireSceneParent(pair.Key, root);
                List<CookedWheelRecord> slots = pair.Value;

                for (int index = 0; index < slots.Count; index++)
                {
                    CookedWheelRecord record = slots[index];
                    GameObject owner = EnsureSceneGameObject(record.Entity);
                    WireSceneParent(record.Entity, owner);
                    WheelCollider wheel = new WheelCollider();
                    wheel.ApplySpec(new WheelSpec
                    {
                        radius = record.Radius,
                        mass = record.Mass,
                        damping = record.Damping,
                        suspensionDistance = record.SuspensionDistance,
                        spring = record.Spring,
                        damper = record.Damper,
                        targetPosition = record.TargetPosition,
                        motorTorque = record.MotorTorque,
                        brakeTorque = record.BrakeTorque,
                        steerAngle = record.SteerAngle,
                        forwardFriction = record.ForwardFriction,
                        sidewaysFriction = record.SidewaysFriction,
                        center = record.Center,
                    });
                    owner.AttachComponent(wheel, typeof(WheelCollider));
                    wheel.BindWheel(pair.Key, index);
                }
            }
        }

        /// <summary>The vehicle a wheel belongs to: the nearest ancestor with a rigidbody.</summary>
        private ulong ResolveCookedVehicleEntity(ulong entity)
        {
            ulong current = entity;
            while (true)
            {
                if (_sceneRigidbodies.ContainsKey(current))
                {
                    return current;
                }

                if (!_sceneParentEntities.TryGetValue(current, out ulong parent))
                {
                    return 0;
                }

                current = parent;
            }
        }

        private static Vector3 WheelLocalPosition(GameObject owner, GameObject root, Vector3 center)
        {
            Vector3 position = center;
            Transform? current = owner.transform;
            while (current != null && !ReferenceEquals(current.gameObject, root))
            {
                position += current.localPosition;
                current = current.parent;
            }

            return position;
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

        private static Vector2[] ReadVector2Array(JsonElement value)
        {
            List<Vector2> points = new List<Vector2>();
            foreach (JsonElement point in value.EnumerateArray())
            {
                points.Add(ReadVector2(point));
            }

            return points.ToArray();
        }

        /// <summary>The friction curve a cooked wheel authored.</summary>
        private static WheelFrictionCurve ReadCookedFriction(JsonElement wheel, string name)
        {
            if (!wheel.TryGetProperty(name, out JsonElement friction) || friction.ValueKind != JsonValueKind.Object)
            {
                return DefaultWheelFriction;
            }

            return new WheelFrictionCurve
            {
                extremumSlip = ReadCookedFloat(friction, "extremum_slip", DefaultWheelFriction.extremumSlip),
                extremumValue = ReadCookedFloat(friction, "extremum_value", DefaultWheelFriction.extremumValue),
                asymptoteSlip = ReadCookedFloat(friction, "asymptote_slip", DefaultWheelFriction.asymptoteSlip),
                asymptoteValue = ReadCookedFloat(friction, "asymptote_value", DefaultWheelFriction.asymptoteValue),
                stiffness = ReadCookedFloat(friction, "stiffness", DefaultWheelFriction.stiffness),
            };
        }

        /// <summary>The value a cooked document authored, or the fallback.</summary>
        private static float ReadCookedFloat(JsonElement element, string name, float fallback)
        {
            if (!element.TryGetProperty(name, out JsonElement value) || value.ValueKind != JsonValueKind.Number)
            {
                return fallback;
            }

            double parsed = value.GetDouble();
            return double.IsNaN(parsed) || double.IsInfinity(parsed) ? fallback : (float)parsed;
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
