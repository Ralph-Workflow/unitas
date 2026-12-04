using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text.Json;
using System.Text.Json.Nodes;
using Unitas.Bridge.Playtest;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public sealed class PlaytestBallScript : MonoBehaviour
    {
        private static readonly Vector3 SettledPosition = new Vector3(1f, 0.5f, 0f);

        public PlaytestBallScript()
        {
            name = "Ball";
        }

        public override void Awake()
        {
            transform.position = Vector3.zero;
        }

        public override void Start()
        {
            transform.position = SettledPosition;
        }

        public override void Update()
        {
            transform.position = SettledPosition;
        }
    }

    public sealed class PlaytestRecorderScript : MonoBehaviour
    {
        private bool _logged;

        public PlaytestRecorderScript()
        {
            name = "Recorder";
        }

        public override void Update()
        {
            if (_logged)
            {
                return;
            }

            _logged = true;
            Debug.Log("recorder started");
        }
    }

    public sealed class PlaytestInputProbeScript : MonoBehaviour
    {
        private readonly List<bool> _keyStates = new List<bool>();

        public KeyCode WatchedKey { get; set; } = KeyCode.W;

        public IReadOnlyList<bool> KeyStates => _keyStates;

        public override void Update()
        {
            _keyStates.Add(Input.GetKey(WatchedKey));
        }
    }

    public sealed class PlaytestCameraScript : MonoBehaviour
    {
        public PlaytestCameraScript()
        {
            name = "Main Camera";
        }

        public override void Awake()
        {
            Camera camera = gameObject.AddComponent<Camera>();
            camera.orthographic = false;
            camera.fieldOfView = 60f;
            camera.nearClipPlane = 0.3f;
            camera.farClipPlane = 1000f;
            camera.backgroundColor = new Color(0f, 0f, 0f, 1f);
            camera.pixelWidth = 64;
            camera.pixelHeight = 64;

            Light light = gameObject.AddComponent<Light>();
            light.direction = new Vector3(0f, 0f, -1f);
            light.color = new Color(1f, 1f, 1f, 1f);
            light.intensity = 1f;
        }
    }

    public sealed class PlaytestQuadScript : MonoBehaviour
    {
        private static readonly int[] QuadTriangles = { 0, 1, 2, 0, 2, 3 };

        public PlaytestQuadScript()
        {
            name = "Quad";
        }

        public override void Awake()
        {
            Vector3 centre = new Vector3(0f, 0f, 5f);
            Vector3 right = new Vector3(-1f, 0f, 0f);
            Vector3 up = new Vector3(0f, 1f, 0f);
            Vector3 normal = new Vector3(0f, 0f, -1f);
            const float halfSize = 20f;

            Mesh mesh = new Mesh();
            mesh.SetVertices(new Vector3[]
            {
                centre + (right * -halfSize) + (up * -halfSize),
                centre + (right * halfSize) + (up * -halfSize),
                centre + (right * halfSize) + (up * halfSize),
                centre + (right * -halfSize) + (up * halfSize),
            });
            mesh.SetNormals(new Vector3[] { normal, normal, normal, normal });
            mesh.SetTriangles(QuadTriangles);

            Material material = new Material();
            material.SetColor(new Color(1f, 1f, 1f, 1f));

            MeshFilter filter = gameObject.AddComponent<MeshFilter>();
            filter.sharedMesh = mesh;
            MeshRenderer renderer = gameObject.AddComponent<MeshRenderer>();
            renderer.sharedMaterial = material;
        }
    }

    public static class PlaytestTests
    {
        private const string FixtureDirectory = "bridge/Unitas.Bridge.Tests/Fixtures/playtest/";
        private const string SceneFileName = "Assets/Scenes/playtest_scene.unity";
        private const string ProbeScenePath = "crates/unitas-runtime/tests/fixtures/scene_with_script.unity";
        private const string BallGuid = "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";
        private const string RecorderGuid = "b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2";
        private const string CameraGuid = "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3";
        private const string QuadGuid = "d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4";

        private static readonly string[] ExpectedStepKinds =
        {
            "load_scene",
            "tick",
            "inject_key",
            "inject_mouse_button",
            "inject_pointer",
            "inject_scroll",
            "set_time_scale",
        };

        public static void Run()
        {
            ScriptGlueRegistry.Clear();
            ScriptGlueRegistry.Register(BallGuid, () => new PlaytestBallScript());
            ScriptGlueRegistry.Register(RecorderGuid, () => new PlaytestRecorderScript());
            ScriptGlueRegistry.Register(CameraGuid, () => new PlaytestCameraScript());
            ScriptGlueRegistry.Register(QuadGuid, () => new PlaytestQuadScript());
            try
            {
                FullPassScenario();
                FailingCheckpointScenario();
                UnevaluableCheckpointScenario();
                SetupFailureScenario();
                RepeatabilityScenario();
                PerfAssertDocumentParsesThresholds();
                PerfAssertCheckpointFailsWhenAFrameExceedsTheCeiling();
                PerfAssertCheckpointPassesWithAGenerousCeiling();
                PerfAssertAverageOverTheWindowFailsWhenTheAverageExceedsTheCeiling();
                PerfAssertDocumentRejectsMalformedCheckpoints();
                PerfReportCarriesPerStepFrameMilliseconds();
                RepeatabilityComparesPerfCheckpointsByStatusOnly();
                OpTimeDocumentParsesThresholds();
                OpTimeCheckpointFailsWhenTheMeasuredOpExceedsTheCeiling();
                OpTimeCheckpointPassesWithAGenerousCeiling();
                OpTimeCheckpointOnlyConsidersTheSelectedOperation();
                OpTimeCheckpointWithoutAMatchingOpIsUnevaluable();
                OpTimeDocumentRejectsMalformedCheckpoints();
                RepeatabilityComparesOpTimeCheckpointsByStatusOnly();
                ReloadedSceneKeepsCameraRenderable();
                RecordInputReportsTheRecordedStream();
                ReplayInputInjectsTheStreamEventsAtTheirFrames();
                ReplayInputReportsAnUnknownEventKindAsAStepError();
                ReplayInputReportsAnUnreadableStreamAsAStepError();
                ReplayInputReportsAGameStateDivergenceAsACheckpointFailure();
                SetQualityStepParsesRequestedLevel();
                SetFixedTimestepStepSetsTheRuntimeFixedStep();
                VisualReferenceTests.Run();
            }
            finally
            {
                ScriptGlueRegistry.Clear();
            }
        }

        private static void FullPassScenario()
        {
            ScenarioDocument document = ScenarioDocument.Parse(LoadScenarioJson("full_pass.json"));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            Check.Equal("Full pass reports the scenario name", "full-pass", GetString(report, "scenario"));
            Check.Equal("Full pass status is passed", "passed", GetString(report, "status"));
            Check.Equal("Full pass setup succeeded", true, GetBool(GetNode(report, "setup"), "ok"));

            JsonArray steps = GetArray(report, "steps");
            Check.Equal("Full pass reports one entry per executed step", ExpectedStepKinds.Length, steps.Count);
            for (int index = 0; index < ExpectedStepKinds.Length && index < steps.Count; index++)
            {
                Check.Equal(
                    "Full pass step " + index.ToString(CultureInfo.InvariantCulture) + " kind is " + ExpectedStepKinds[index],
                    ExpectedStepKinds[index],
                    GetString(steps[index]!, "kind"));
            }

            JsonArray checkpoints = GetArray(report, "checkpoints");
            Check.Equal("Full pass reports four checkpoints", 4, checkpoints.Count);
            for (int index = 0; index < checkpoints.Count; index++)
            {
                JsonNode checkpoint = checkpoints[index]!;
                string id = GetString(checkpoint, "id");
                string status = GetString(checkpoint, "status");
                string reason = GetString(checkpoint, "reason");
                Check.Equal(
                    "Full pass checkpoint " + id + " passed"
                        + (status == "passed" || reason.Length == 0 ? string.Empty : " (" + reason + ")"),
                    "passed",
                    status);
            }

            Check.That("Full pass collected log messages", GetArray(report, "messages").Count > 0);
            Check.That("Full pass reports no recorded input", report["recorded_input"] == null);

            JsonArray captures = GetArray(report, "captures");
            Check.Equal("Full pass captured one frame", 1, captures.Count);
            if (captures.Count == 1)
            {
                string capturePath = GetText(captures[0]!);
                Check.That("Full pass capture file exists on disk", File.Exists(capturePath));
            }
        }

        private static void ReloadedSceneKeepsCameraRenderable()
        {
            ScenarioDocument document = ScenarioDocument.Parse(ResolveScenePaths(ReloadedSceneScenarioJson()));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            Check.Equal("Reloaded scene scenario status is passed", "passed", GetString(report, "status"));
            JsonArray checkpoints = GetArray(report, "checkpoints");
            Check.Equal("Reloaded scene reports one checkpoint", 1, checkpoints.Count);
            if (checkpoints.Count == 1)
            {
                JsonNode checkpoint = checkpoints[0]!;
                string status = GetString(checkpoint, "status");
                string reason = GetString(checkpoint, "reason");
                Check.Equal(
                    "Reloaded scene checkpoint shot passed"
                        + (status == "passed" || reason.Length == 0 ? string.Empty : " (" + reason + ")"),
                    "passed",
                    status);
            }

            Check.Equal("Reloaded scene captured one frame", 1, GetArray(report, "captures").Count);
        }

        private static string ReloadedSceneScenarioJson()
        {
            string scene = "\"" + FixtureDirectory + SceneFileName + "\"";
            return "{"
                + "\"name\": \"reloaded-scene\","
                + "\"scene\": " + scene + ","
                + "\"steps\": ["
                + "{ \"load_scene\": { \"path\": " + scene + ", \"mode\": \"single\" } },"
                + "{ \"load_scene\": { \"path\": " + scene + ", \"mode\": \"single\" } },"
                + "{ \"tick\": { \"frames\": 30, \"delta_seconds\": 0.02 } }"
                + "],"
                + "\"checkpoints\": ["
                + "{ \"id\": \"shot\", \"after_step\": 3, \"kind\": \"render_capture\", \"camera\": \"Main Camera\","
                // The fixture's camera stands exactly on its quad's plane, so the
                // quad is edge-on and the capture is half quad, half background:
                // 2080 of the 4096 pixels differ from the camera's declared
                // background. The old 4096 required every pixel to differ from
                // it, which the renderer used to satisfy by drawing the quad's
                // far half as well.
                + " \"width\": 64, \"height\": 64, \"expected_non_background_pixels\": 2080 }"
                + "]"
                + "}";
        }

        private static void RecordInputReportsTheRecordedStream()
        {
            string scene = "\"" + ResolveFixture(FixtureDirectory + SceneFileName) + "\"";
            ScenarioDocument document = ScenarioDocument.Parse(
                "{"
                + "\"name\": \"record-input\","
                + "\"scene\": " + scene + ","
                + "\"steps\": ["
                + "{ \"record_input\": { \"enabled\": true } },"
                + "{ \"tick\": { \"frames\": 2, \"delta_seconds\": 0.02 } },"
                + "{ \"inject_key\": { \"key\": \"W\", \"pressed\": true } },"
                + "{ \"tick\": { \"frames\": 1, \"delta_seconds\": 0.02 } },"
                + "{ \"inject_key\": { \"key\": \"W\", \"pressed\": false } },"
                + "{ \"record_input\": { \"enabled\": false } }"
                + "]"
                + "}");
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            JsonNode recorded = GetNode(report, "recorded_input");
            Check.Equal("Recorded stream carries the schema version", 1, GetInt(recorded, "version"));
            Check.Equal("Recorded stream carries the tick delta", 0.02, GetDouble(recorded, "delta_seconds"));
            Check.Equal("Recorded stream counts the frames ticked while recording", 3, GetInt(recorded, "duration_frames"));

            JsonArray events = GetArray(recorded, "events");
            Check.Equal("Recorded stream holds both injections", 2, events.Count);
            if (events.Count == 2)
            {
                JsonNode first = events[0]!;
                Check.Equal("First recorded event sits after the two ticked frames", 2, GetInt(first, "frame"));
                Check.Equal("First recorded event is a key", "key", GetString(first, "kind"));
                Check.Equal("First recorded event carries the key", "W", GetString(first, "key"));
                Check.That("First recorded event carries the pressed state", first["pressed"] != null && GetBool(first, "pressed"));

                JsonNode second = events[1]!;
                Check.Equal("Second recorded event sits after the three ticked frames", 3, GetInt(second, "frame"));
                Check.Equal("Second recorded event is a key", "key", GetString(second, "kind"));
                Check.Equal("Second recorded event carries the key", "W", GetString(second, "key"));
                Check.That("Second recorded event carries the released state", second["pressed"] != null && !GetBool(second, "pressed"));
            }
        }

        private static void ReplayInputInjectsTheStreamEventsAtTheirFrames()
        {
            string directory = WriteInputStream(
                "replay-frames",
                "{"
                + "\"version\": 1, \"delta_seconds\": 0.02, \"duration_frames\": 8,"
                + "\"events\": ["
                + "{ \"frame\": 0, \"kind\": \"key\", \"key\": \"W\", \"pressed\": true },"
                + "{ \"frame\": 4, \"kind\": \"key\", \"key\": \"W\", \"pressed\": false }"
                + "]"
                + "}");
            try
            {
                PlaytestInputProbeScript probe = new PlaytestInputProbeScript { WatchedKey = KeyCode.W };
                ScriptGlueRegistry.Register(0UL, 1UL, () => probe);
                ScenarioDocument document = ScenarioDocument.Parse(
                    "{"
                    + "\"name\": \"replay-input\","
                    + "\"steps\": ["
                    + "{ \"load_scene\": { \"path\": \"" + ResolveFixture(ProbeScenePath) + "\" } },"
                    // The runtime's first tick only initializes the scene's
                    // scripts, so the warm-up tick keeps the probe's frame
                    // index aligned with the stream's frame offsets.
                    + "{ \"tick\": { \"frames\": 1, \"delta_seconds\": 0.02 } },"
                    + "{ \"replay_input\": { \"file\": \"stream.json\" } }"
                    + "]"
                    + "}",
                    directory);
                ScenarioResult result = new ScenarioRunner().Run(document);
                JsonNode report = ParseReport(result);

                Check.Equal("Replay scenario status is passed", "passed", GetString(report, "status"));
                JsonArray steps = GetArray(report, "steps");
                Check.Equal("Replay scenario reports every step", 3, steps.Count);
                if (steps.Count == 3)
                {
                    Check.Equal("Replay step reports the stream's frame count", 8, GetInt(steps[2]!, "frames"));
                }

                Check.Equal("The probe observed one frame per stream frame", 8, probe.KeyStates.Count);
                if (probe.KeyStates.Count == 8)
                {
                    Check.Equal("The probe sees the key held on the frame it is pressed", true, probe.KeyStates[0]);
                    Check.Equal("The probe sees the key held before the release frame", true, probe.KeyStates[3]);
                    Check.Equal("The probe sees the key released on the release frame", false, probe.KeyStates[4]);
                    Check.Equal("The probe sees the key released after the release frame", false, probe.KeyStates[7]);
                }
            }
            finally
            {
                Directory.Delete(directory, true);
            }
        }

        private static void ReplayInputReportsAnUnknownEventKindAsAStepError()
        {
            string directory = WriteInputStream(
                "replay-mismatch",
                "{"
                + "\"version\": 1, \"duration_frames\": 2,"
                + "\"events\": [ { \"frame\": 0, \"kind\": \"joystick\", \"x\": 1.0 } ]"
                + "}");
            try
            {
                string scene = "\"" + ResolveFixture(FixtureDirectory + SceneFileName) + "\"";
                ScenarioDocument document = ScenarioDocument.Parse(
                    "{"
                    + "\"name\": \"replay-mismatch\","
                    + "\"steps\": ["
                    + "{ \"load_scene\": { \"path\": " + scene + " } },"
                    + "{ \"replay_input\": { \"file\": \"stream.json\" } }"
                    + "],"
                    + "\"checkpoints\": ["
                    + "{ \"id\": \"loaded\", \"after_step\": 1, \"kind\": \"frame_count\", \"expected\": 1 }"
                    + "]"
                    + "}",
                    directory);
                ScenarioResult result = new ScenarioRunner().Run(document);
                JsonNode report = ParseReport(result);

                Check.Equal("Replay mismatch scenario status is failed", "failed", GetString(report, "status"));
                string error = ReplayErrorMessage(report);
                Check.That("The input mismatch is reported as a replay_input step error", error.Length > 0);
                Check.That("The input mismatch names the stream file", error.Contains(Path.Combine(directory, "stream.json"), StringComparison.Ordinal));
                Check.That("The input mismatch names the event index", error.Contains("events[0]", StringComparison.Ordinal));

                JsonArray checkpoints = GetArray(report, "checkpoints");
                Check.Equal("The input mismatch keeps the reached checkpoint", 1, checkpoints.Count);
                if (checkpoints.Count == 1)
                {
                    Check.Equal("The input mismatch is not a checkpoint failure", "passed", GetString(checkpoints[0]!, "status"));
                }
            }
            finally
            {
                Directory.Delete(directory, true);
            }
        }

        private static void ReplayInputReportsAnUnreadableStreamAsAStepError()
        {
            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-playtest-stream-" + Environment.ProcessId.ToString(CultureInfo.InvariantCulture) + "-replay-missing");
            Directory.CreateDirectory(directory);
            try
            {
                string scene = "\"" + ResolveFixture(FixtureDirectory + SceneFileName) + "\"";
                ScenarioDocument document = ScenarioDocument.Parse(
                    "{"
                    + "\"name\": \"replay-missing\","
                    + "\"steps\": ["
                    + "{ \"load_scene\": { \"path\": " + scene + " } },"
                    + "{ \"replay_input\": { \"file\": \"absent.json\" } }"
                    + "],"
                    + "\"checkpoints\": ["
                    + "{ \"id\": \"loaded\", \"after_step\": 1, \"kind\": \"frame_count\", \"expected\": 1 }"
                    + "]"
                    + "}",
                    directory);
                ScenarioResult result = new ScenarioRunner().Run(document);
                JsonNode report = ParseReport(result);

                Check.Equal("Unreadable stream scenario status is failed", "failed", GetString(report, "status"));
                string error = ReplayErrorMessage(report);
                Check.That("The unreadable stream is reported as a replay_input step error", error.Length > 0);
                Check.That("The unreadable stream names the stream file", error.Contains(Path.Combine(directory, "absent.json"), StringComparison.Ordinal));

                JsonArray checkpoints = GetArray(report, "checkpoints");
                Check.Equal("The unreadable stream keeps the reached checkpoint", 1, checkpoints.Count);
                if (checkpoints.Count == 1)
                {
                    Check.Equal("The unreadable stream is not a checkpoint failure", "passed", GetString(checkpoints[0]!, "status"));
                }
            }
            finally
            {
                Directory.Delete(directory, true);
            }
        }

        private static void ReplayInputReportsAGameStateDivergenceAsACheckpointFailure()
        {
            string directory = WriteInputStream(
                "replay-divergence",
                "{"
                + "\"version\": 1, \"duration_frames\": 4,"
                + "\"events\": ["
                + "{ \"frame\": 0, \"kind\": \"key\", \"key\": \"W\", \"pressed\": true },"
                + "{ \"frame\": 4, \"kind\": \"key\", \"key\": \"W\", \"pressed\": false }"
                + "]"
                + "}");
            try
            {
                string scene = "\"" + ResolveFixture(FixtureDirectory + SceneFileName) + "\"";
                ScenarioDocument document = ScenarioDocument.Parse(
                    "{"
                    + "\"name\": \"replay-divergence\","
                    + "\"steps\": ["
                    + "{ \"load_scene\": { \"path\": " + scene + " } },"
                    + "{ \"replay_input\": { \"file\": \"stream.json\" } }"
                    + "],"
                    + "\"checkpoints\": ["
                    + "{ \"id\": \"ball\", \"after_step\": 2, \"kind\": \"transform_position\","
                    + " \"object\": \"Ball\", \"expected\": [9.0, 9.0, 9.0], \"tolerance\": 0.05 }"
                    + "]"
                    + "}",
                    directory);
                ScenarioResult result = new ScenarioRunner().Run(document);
                JsonNode report = ParseReport(result);

                Check.Equal("Replay divergence scenario status is failed", "failed", GetString(report, "status"));
                JsonNode checkpoint = FindCheckpoint(report, "ball");
                Check.Equal("The diverged checkpoint is reported as failed", "failed", GetString(checkpoint, "status"));
                string expected = GetString(checkpoint, "expected");
                string observed = GetString(checkpoint, "observed");
                Check.That("The diverged checkpoint reports the expected value", expected.Length > 0);
                Check.That("The diverged checkpoint reports the observed value", observed.Length > 0);
                Check.That("The diverged checkpoint expected and observed differ", expected != observed);
                Check.That("The game state divergence is not reported as a replay_input step error", ReplayErrorMessage(report).Length == 0);
            }
            finally
            {
                Directory.Delete(directory, true);
            }
        }

        private static string WriteInputStream(string name, string streamJson)
        {
            string directory = Path.Combine(
                Path.GetTempPath(),
                "unitas-playtest-stream-" + Environment.ProcessId.ToString(CultureInfo.InvariantCulture) + "-" + name);
            Directory.CreateDirectory(directory);
            File.WriteAllText(Path.Combine(directory, "stream.json"), streamJson);
            return directory;
        }

        private static string ReplayErrorMessage(JsonNode report)
        {
            JsonArray messages = GetArray(report, "messages");
            foreach (JsonNode? message in messages)
            {
                if (message == null)
                {
                    continue;
                }

                string text = GetString(message, "message");
                if (text.StartsWith("replay_input:", StringComparison.Ordinal))
                {
                    return text;
                }
            }

            return string.Empty;
        }

        private static void SetQualityStepParsesRequestedLevel()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                "{"
                + "\"name\": \"quality-step\","
                + "\"scene\": \"Assets/Scenes/playtest_scene.unity\","
                + "\"steps\": [ { \"set_quality\": { \"level\": 2 } } ]"
                + "}");
            Check.Equal("Set quality scenario parses one step", 1, document.Steps.Count);

            SetQualityStep? step = document.Steps[0] as SetQualityStep;
            Check.That("Set quality step parses as a SetQualityStep", step != null);
            Check.Equal("Set quality step carries the requested level", 2, step?.Level ?? -1);
            Check.That("Set quality step kind is set_quality", document.Steps[0].Kind == ScenarioStepKind.SetQuality);
        }

        private static void SetFixedTimestepStepSetsTheRuntimeFixedStep()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                "{"
                + "\"name\": \"fixed-timestep-step\","
                + "\"scene\": \"bridge/Unitas.Bridge.Tests/Fixtures/playtest/Assets/Scenes/playtest_scene.unity\","
                + "\"steps\": [ { \"set_fixed_timestep\": { \"value\": 0.01 } } ]"
                + "}");
            Check.Equal("Set fixed timestep scenario parses one step", 1, document.Steps.Count);

            SetFixedTimestepStep? step = document.Steps[0] as SetFixedTimestepStep;
            Check.That("Set fixed timestep step parses as a SetFixedTimestepStep", step != null);
            Check.Equal("Set fixed timestep step carries the requested value", 0.01, step?.Value ?? -1.0);
            Check.That("Set fixed timestep step kind is set_fixed_timestep", document.Steps[0].Kind == ScenarioStepKind.SetFixedTimestep);

            BridgeHost? host = null;
            ScenarioResult result = new ScenarioRunner().Run(document, () => host = new BridgeHost(), false);
            JsonNode report = ParseReport(result);
            Check.Equal("Set fixed timestep scenario status is passed", "passed", GetString(report, "status"));
            Check.Equal(
                "Set fixed timestep scenario reports the step kind",
                "set_fixed_timestep",
                GetString(GetArray(report, "steps")[0]!, "kind"));
            Check.Equal(
                "Set fixed timestep scenario set the runtime fixed step",
                0.01,
                RuntimeInterop.unitas_runtime_fixed_timestep(host!.Handle));
            Check.Equal(
                "Set fixed timestep scenario synced the managed fixed step",
                0.01f,
                Time.fixedDeltaTime);
            host!.Dispose();
            Time.Reset();
        }

        private static void FailingCheckpointScenario()
        {
            ScenarioDocument document = ScenarioDocument.Parse(LoadScenarioJson("failing_checkpoint.json"));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            Check.Equal("Failing checkpoint scenario status is failed", "failed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "moved");
            Check.Equal("Failing checkpoint is reported as failed", "failed", GetString(checkpoint, "status"));
            string expected = GetString(checkpoint, "expected");
            string observed = GetString(checkpoint, "observed");
            Check.That("Failing checkpoint records the expected value", expected.Length > 0);
            Check.That("Failing checkpoint records the observed value", observed.Length > 0);
            Check.That("Failing checkpoint expected and observed differ", expected != observed);
        }

        private static void UnevaluableCheckpointScenario()
        {
            ScenarioDocument document = ScenarioDocument.Parse(LoadScenarioJson("unevaluable_checkpoint.json"));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            Check.Equal("Unevaluable checkpoint scenario status is failed", "failed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "missing");
            Check.Equal("Unevaluable checkpoint is reported as unevaluable", "unevaluable", GetString(checkpoint, "status"));
            Check.That("Unevaluable checkpoint records a reason", GetString(checkpoint, "reason").Length > 0);
        }

        private static void SetupFailureScenario()
        {
            ScenarioDocument document = ScenarioDocument.Parse(LoadScenarioJson("setup_failure.json"));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            Check.Equal("Setup failure status is failed_setup", "failed_setup", GetString(report, "status"));
            JsonNode setup = GetNode(report, "setup");
            Check.Equal("Setup failure reports setup as not ok", false, GetBool(setup, "ok"));
            Check.That("Setup failure reports an error", GetString(setup, "error").Length > 0);
        }

        private static void RepeatabilityScenario()
        {
            ScenarioDocument document = ScenarioDocument.Parse(LoadScenarioJson("repeatability.json"));
            ScenarioRunner runner = new ScenarioRunner();
            ScenarioResult first = runner.Run(document, () => new BridgeHost());
            ScenarioResult second = runner.Run(document, () => new BridgeHost());

            bool repeatable = ScenarioRunner.CompareForRepeatability(first, second, out string? difference);
            Check.That("Repeatability comparison reports the runs as repeatable", repeatable);
            Check.That("Repeatability comparison reports no difference", difference == null);

            second.Repeatable = true;
            JsonNode report = ParseReport(second);
            Check.Equal("Repeatability report marks the run repeatable", true, GetBool(report, "repeatable"));
        }

        private static void PerfAssertDocumentParsesThresholds()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(PerfScenarioJson("perf-parse", ", \"max_frame_ms\": 16, \"avg_frame_ms_over\": 30, \"avg_frame_ms\": 12")));

            Check.Equal("Perf document parses one checkpoint", 1, document.Checkpoints.Count);
            ScenarioCheckpoint checkpoint = document.Checkpoints[0];
            Check.That("Perf checkpoint parses as a perf_assert", checkpoint.Kind == CheckpointKind.PerfAssert);
            Check.Equal("Perf checkpoint carries the max frame ceiling", 16.0, checkpoint.MaxFrameMs ?? -1.0);
            Check.Equal("Perf checkpoint carries the average window", 30, checkpoint.AvgFrameMsOver ?? -1);
            Check.Equal("Perf checkpoint carries the average ceiling", 12.0, checkpoint.AvgFrameMs ?? -1.0);
        }

        private static void PerfAssertCheckpointFailsWhenAFrameExceedsTheCeiling()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(PerfScenarioJson("perf-fail", ", \"max_frame_ms\": 0.0001")));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            Check.Equal("Perf failure scenario status is failed", "failed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "frame_budget");
            Check.Equal("Perf failure checkpoint is reported as failed", "failed", GetString(checkpoint, "status"));
            string expected = GetString(checkpoint, "expected");
            string observed = GetString(checkpoint, "observed");
            string reason = GetString(checkpoint, "reason");
            Check.That("Perf failure checkpoint states the expected ceiling", expected.Contains("max_frame_ms", StringComparison.Ordinal));
            Check.That("Perf failure checkpoint states the observed wall time", observed.Contains("ms", StringComparison.Ordinal));
            Check.That("Perf failure checkpoint states the reason", reason.Contains("max_frame_ms", StringComparison.Ordinal));
            Check.That("Perf failure checkpoint expected and observed differ", expected != observed);
        }

        private static void PerfAssertCheckpointPassesWithAGenerousCeiling()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(PerfScenarioJson("perf-pass", ", \"max_frame_ms\": 100000")));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            Check.Equal("Perf pass scenario status is passed", "passed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "frame_budget");
            Check.Equal("Perf pass checkpoint is reported as passed", "passed", GetString(checkpoint, "status"));
            Check.That("Perf pass checkpoint states the expected ceiling", GetString(checkpoint, "expected").Contains("max_frame_ms", StringComparison.Ordinal));
            Check.That("Perf pass checkpoint states the observed wall time", GetString(checkpoint, "observed").Contains("ms", StringComparison.Ordinal));
        }

        private static void PerfAssertAverageOverTheWindowFailsWhenTheAverageExceedsTheCeiling()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(PerfScenarioJson("perf-average", ", \"max_frame_ms\": 100000, \"avg_frame_ms_over\": 4, \"avg_frame_ms\": 0.0001")));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            Check.Equal("Perf average scenario status is failed", "failed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "frame_budget");
            Check.Equal("Perf average checkpoint is reported as failed", "failed", GetString(checkpoint, "status"));
            Check.That("Perf average checkpoint states the average window", GetString(checkpoint, "expected").Contains("avg_frame_ms", StringComparison.Ordinal));
            Check.That("Perf average checkpoint states the reason", GetString(checkpoint, "reason").Contains("avg_frame_ms", StringComparison.Ordinal));
        }

        private static void PerfAssertDocumentRejectsMalformedCheckpoints()
        {
            Check.That("Perf checkpoint without max_frame_ms is rejected", ParseFails(PerfScenarioJson("perf-no-max", "")));
            Check.That("Perf checkpoint with an unknown property is rejected", ParseFails(PerfScenarioJson("perf-unknown", ", \"max_frame_ms\": 16, \"max_frames_ms\": 16")));
            Check.That("Perf checkpoint with a non-numeric ceiling is rejected", ParseFails(PerfScenarioJson("perf-text", ", \"max_frame_ms\": \"fast\"")));
            Check.That("Perf checkpoint with a zero ceiling is rejected", ParseFails(PerfScenarioJson("perf-zero", ", \"max_frame_ms\": 0")));
            Check.That("Perf checkpoint with an average ceiling but no window is rejected", ParseFails(PerfScenarioJson("perf-no-window", ", \"max_frame_ms\": 16, \"avg_frame_ms\": 12")));
            Check.That("Perf checkpoint with a window but no average ceiling is rejected", ParseFails(PerfScenarioJson("perf-no-average", ", \"max_frame_ms\": 16, \"avg_frame_ms_over\": 30")));
            Check.That("Perf checkpoint with an empty window is rejected", ParseFails(PerfScenarioJson("perf-empty-window", ", \"max_frame_ms\": 16, \"avg_frame_ms_over\": 0, \"avg_frame_ms\": 12")));
        }

        private static void PerfReportCarriesPerStepFrameMilliseconds()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(PerfScenarioJson("perf-report", ", \"max_frame_ms\": 100000")));
            ScenarioResult result = new ScenarioRunner().Run(document);
            JsonNode report = ParseReport(result);

            JsonArray steps = GetArray(report, "steps");
            Check.Equal("Perf report lists one step", 1, steps.Count);
            if (steps.Count != 1)
            {
                return;
            }

            JsonNode step = steps[0]!;
            Check.That("Perf report step carries frame_ms", step["frame_ms"] != null);
            double frameMs = step["frame_ms"]?.GetValue<double>() ?? -1.0;
            Check.That("Perf report step frame_ms is not negative", frameMs >= 0.0);
            Check.That("Perf report step frame_ms is finite", !double.IsNaN(frameMs) && !double.IsInfinity(frameMs));
        }

        private static void RepeatabilityComparesPerfCheckpointsByStatusOnly()
        {
            ScenarioResult perfFirst = ResultWithCheckpoint(CheckpointStatus.Passed, "max 1.0000 ms", CheckpointKind.PerfAssert);
            ScenarioResult perfSecond = ResultWithCheckpoint(CheckpointStatus.Passed, "max 2.0000 ms", CheckpointKind.PerfAssert);
            bool repeatable = ScenarioRunner.CompareForRepeatability(perfFirst, perfSecond, out string? difference);
            Check.That("Repeatability ignores differing perf timings", repeatable);
            Check.That("Repeatability reports no difference for differing perf timings", difference == null);

            ScenarioResult observedFirst = ResultWithCheckpoint(CheckpointStatus.Passed, "observed-a", CheckpointKind.FrameCount);
            ScenarioResult observedSecond = ResultWithCheckpoint(CheckpointStatus.Passed, "observed-b", CheckpointKind.FrameCount);
            bool observedRepeatable = ScenarioRunner.CompareForRepeatability(observedFirst, observedSecond, out string? observedDifference);
            Check.That("Repeatability still compares non-perf observations", !observedRepeatable);
            Check.That("Repeatability names the differing observation", observedDifference != null);
        }

        private static string PerfScenarioJson(string name, string checkpointFields)
        {
            string scene = "\"" + FixtureDirectory + SceneFileName + "\"";
            return "{"
                + "\"name\": \"" + name + "\","
                + "\"scene\": " + scene + ","
                + "\"steps\": [ { \"tick\": { \"frames\": 4, \"delta_seconds\": 0.02 } } ],"
                + "\"checkpoints\": [ { \"id\": \"frame_budget\", \"after_step\": 1, \"kind\": \"perf_assert\"" + checkpointFields + " } ]"
                + "}";
        }

        private static void OpTimeDocumentParsesThresholds()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(OpTimeScenarioJson("op-parse", ", \"max_op_ms\": 12, \"op\": \"load_scene\"")));

            Check.Equal("Op time document parses one checkpoint", 1, document.Checkpoints.Count);
            ScenarioCheckpoint checkpoint = document.Checkpoints[0];
            Check.That("Op time checkpoint parses as an op_time_assert", checkpoint.Kind == CheckpointKind.OpTimeAssert);
            Check.Equal("Op time checkpoint carries the ceiling", 12.0, checkpoint.MaxOpMs ?? -1.0);
            Check.Equal("Op time checkpoint carries the op selector", "load_scene", checkpoint.Op ?? string.Empty);
        }

        private static void OpTimeCheckpointFailsWhenTheMeasuredOpExceedsTheCeiling()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(OpTimeScenarioJson("op-fail", ", \"max_op_ms\": 5, \"op\": \"load_scene\"")));
            ScenarioResult result = new ScenarioRunner().Run(
                document,
                editorOps: new List<EditorOpTiming> { new EditorOpTiming("load_scene", 12.5, true) });
            JsonNode report = ParseReport(result);

            Check.Equal("Op time failure scenario status is failed", "failed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "op_budget");
            Check.Equal("Op time failure checkpoint is reported as failed", "failed", GetString(checkpoint, "status"));
            string expected = GetString(checkpoint, "expected");
            string observed = GetString(checkpoint, "observed");
            Check.That("Op time failure checkpoint states the editor op ceiling", expected.StartsWith("max editor op ms <= ", StringComparison.Ordinal));
            Check.That("Op time failure checkpoint states the observed milliseconds", observed.Contains(" ms (", StringComparison.Ordinal));
            Check.That("Op time failure checkpoint states the measured time", observed.Contains("12.5", StringComparison.Ordinal));
            Check.That("Op time failure checkpoint names the operation", observed.Contains("load_scene", StringComparison.Ordinal));
            Check.That("Op time failure checkpoint expected and observed differ", expected != observed);
        }

        private static void OpTimeCheckpointPassesWithAGenerousCeiling()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(OpTimeScenarioJson("op-pass", ", \"max_op_ms\": 1000")));
            ScenarioResult result = new ScenarioRunner().Run(
                document,
                editorOps: new List<EditorOpTiming> { new EditorOpTiming("load_scene", 12.5, true) });
            JsonNode report = ParseReport(result);

            Check.Equal("Op time pass scenario status is passed", "passed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "op_budget");
            Check.Equal("Op time pass checkpoint is reported as passed", "passed", GetString(checkpoint, "status"));
            string expected = GetString(checkpoint, "expected");
            string observed = GetString(checkpoint, "observed");
            Check.That("Op time pass checkpoint states the editor op ceiling", expected.StartsWith("max editor op ms <= ", StringComparison.Ordinal));
            Check.That("Op time pass checkpoint states the observed milliseconds", observed.Contains(" ms (", StringComparison.Ordinal));
            Check.That("Op time pass checkpoint names the operation", observed.Contains("load_scene", StringComparison.Ordinal));
        }

        private static void OpTimeCheckpointOnlyConsidersTheSelectedOperation()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(OpTimeScenarioJson("op-selector", ", \"max_op_ms\": 100, \"op\": \"load_scene\"")));
            ScenarioResult result = new ScenarioRunner().Run(
                document,
                editorOps: new List<EditorOpTiming>
                {
                    new EditorOpTiming("load_scene", 12.5, true),
                    new EditorOpTiming("save_scene", 5000.0, true),
                });
            JsonNode report = ParseReport(result);

            Check.Equal("Op time selector scenario status is passed", "passed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "op_budget");
            Check.Equal("Op time selector checkpoint is reported as passed", "passed", GetString(checkpoint, "status"));
            string observed = GetString(checkpoint, "observed");
            Check.That("Op time selector checkpoint names the selected operation", observed.Contains("load_scene", StringComparison.Ordinal));
            Check.That("Op time selector checkpoint ignores the other operation", !observed.Contains("save_scene", StringComparison.Ordinal));
            Check.That("Op time selector checkpoint states the selected operation time", observed.Contains("12.5", StringComparison.Ordinal));
        }

        private static void OpTimeCheckpointWithoutAMatchingOpIsUnevaluable()
        {
            ScenarioDocument document = ScenarioDocument.Parse(
                ResolveScenePaths(OpTimeScenarioJson("op-missing", ", \"max_op_ms\": 100, \"op\": \"save_scene\"")));
            ScenarioResult result = new ScenarioRunner().Run(
                document,
                editorOps: new List<EditorOpTiming> { new EditorOpTiming("load_scene", 12.5, true) });
            JsonNode report = ParseReport(result);

            Check.Equal("Op time missing scenario status is failed", "failed", GetString(report, "status"));
            JsonNode checkpoint = FindCheckpoint(report, "op_budget");
            Check.Equal("Op time missing checkpoint is reported as unevaluable", "unevaluable", GetString(checkpoint, "status"));
            Check.That("Op time missing checkpoint names the missing operation", GetString(checkpoint, "reason").Contains("save_scene", StringComparison.Ordinal));
        }

        private static void OpTimeDocumentRejectsMalformedCheckpoints()
        {
            Check.That("Op time checkpoint without max_op_ms is rejected", ParseFails(OpTimeScenarioJson("op-no-max", "")));
            Check.That("Op time checkpoint with a zero ceiling is rejected", ParseFails(OpTimeScenarioJson("op-zero", ", \"max_op_ms\": 0")));
            Check.That("Op time checkpoint with a negative ceiling is rejected", ParseFails(OpTimeScenarioJson("op-negative", ", \"max_op_ms\": -1")));
            Check.That("Op time checkpoint with an unknown property is rejected", ParseFails(OpTimeScenarioJson("op-unknown", ", \"max_op_ms\": 16, \"max_ops_ms\": 16")));
            Check.That("Op time checkpoint with an empty op is rejected", ParseFails(OpTimeScenarioJson("op-empty-op", ", \"max_op_ms\": 16, \"op\": \"\"")));
        }

        private static void RepeatabilityComparesOpTimeCheckpointsByStatusOnly()
        {
            ScenarioResult opFirst = ResultWithCheckpoint(CheckpointStatus.Passed, "12.5000 ms (load_scene)", CheckpointKind.OpTimeAssert);
            ScenarioResult opSecond = ResultWithCheckpoint(CheckpointStatus.Passed, "42.0000 ms (load_scene)", CheckpointKind.OpTimeAssert);
            bool repeatable = ScenarioRunner.CompareForRepeatability(opFirst, opSecond, out string? difference);
            Check.That("Repeatability ignores differing op timings", repeatable);
            Check.That("Repeatability reports no difference for differing op timings", difference == null);
        }

        private static string OpTimeScenarioJson(string name, string checkpointFields)
        {
            string scene = "\"" + FixtureDirectory + SceneFileName + "\"";
            return "{"
                + "\"name\": \"" + name + "\","
                + "\"scene\": " + scene + ","
                + "\"checkpoints\": [ { \"id\": \"op_budget\", \"kind\": \"op_time_assert\"" + checkpointFields + " } ]"
                + "}";
        }

        private static bool ParseFails(string json)
        {
            try
            {
                ScenarioDocument.Parse(ResolveScenePaths(json));
            }
            catch (ScenarioFormatException)
            {
                return true;
            }

            return false;
        }

        private static ScenarioResult ResultWithCheckpoint(CheckpointStatus status, string observed, CheckpointKind kind)
        {
            CheckpointResult checkpoint = new CheckpointResult("frame_budget", status, "expected", observed, null)
            {
                Kind = kind,
            };
            return new ScenarioResult(
                "perf",
                ScenarioStatus.Passed,
                true,
                "scene",
                null,
                new List<ScenarioStepRecord>(),
                new List<CheckpointResult> { checkpoint },
                new List<ScenarioMessage>(),
                new List<string>(),
                null);
        }

        private static string LoadScenarioJson(string fileName)
        {
            return ResolveScenePaths(File.ReadAllText(ResolveFixture(FixtureDirectory + fileName)));
        }

        private static string ResolveScenePaths(string text)
        {
            string marker = "\"" + FixtureDirectory + SceneFileName + "\"";
            if (text.Contains(marker, StringComparison.Ordinal))
            {
                text = text.Replace(marker, JsonSerializer.Serialize(ResolveFixture(FixtureDirectory + SceneFileName)), StringComparison.Ordinal);
            }

            return text;
        }

        private static JsonNode ParseReport(ScenarioResult result)
        {
            JsonNode? report = JsonNode.Parse(result.ToReportJson());
            return report ?? throw new InvalidOperationException("Scenario report JSON did not parse.");
        }

        private static JsonNode FindCheckpoint(JsonNode report, string id)
        {
            JsonArray checkpoints = GetArray(report, "checkpoints");
            for (int index = 0; index < checkpoints.Count; index++)
            {
                JsonNode? checkpoint = checkpoints[index];
                if (checkpoint != null && GetString(checkpoint, "id") == id)
                {
                    return checkpoint;
                }
            }

            throw new InvalidOperationException("Scenario report has no checkpoint '" + id + "'.");
        }

        private static JsonNode GetNode(JsonNode parent, string property)
        {
            JsonNode? value = parent[property];
            return value ?? throw new InvalidOperationException("Scenario report property '" + property + "' is missing.");
        }

        private static JsonArray GetArray(JsonNode parent, string property)
        {
            JsonNode? value = parent[property];
            return value as JsonArray
                ?? throw new InvalidOperationException("Scenario report property '" + property + "' is not an array.");
        }

        private static string GetString(JsonNode parent, string property)
        {
            JsonNode? value = parent[property];
            return value == null ? string.Empty : GetText(value);
        }

        private static string GetText(JsonNode node)
        {
            return node.GetValue<string>();
        }

        private static bool GetBool(JsonNode parent, string property)
        {
            JsonNode? value = parent[property];
            return value != null && value.GetValue<bool>();
        }

        private static int GetInt(JsonNode parent, string property)
        {
            JsonNode? value = parent[property];
            return value == null ? -1 : value.GetValue<int>();
        }

        private static double GetDouble(JsonNode parent, string property)
        {
            JsonNode? value = parent[property];
            return value == null ? -1.0 : value.GetValue<double>();
        }

        private static string ResolveFixture(string relativePath)
        {
            return File.Exists(relativePath)
                ? Path.GetFullPath(relativePath)
                : Path.GetFullPath("../../../../../" + relativePath);
        }
    }
}
