using System;
using System.Collections.Generic;
using System.IO;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class AudioStreamingTests
    {
        private const int SampleRate = 44100;
        private const int LoopFrames = 100;
        private const double ToneHz = 441.0;
        private const double ToneAmplitude = 0.5;

        public static void Run()
        {
            TestStreamedSceneClipBindsThroughTheMusicAbi();
            TestStreamedSceneClipExposesTrackMetadata();
            TestBakedSceneClipKeepsTheResidentDiagnostic();
        }

        /// <summary>
        /// A clip whose meta declares `loadType: 2` binds through the music
        /// ABI: the source's resident clip is released, the stream owns the
        /// sound, and the mix stays audible and loop-continuous.
        /// </summary>
        private static void TestStreamedSceneClipBindsThroughTheMusicAbi()
        {
            string tempDir = CreateTempDir("unitas_bridge_audio_streaming");
            try
            {
                string scenePath = WriteFixture(
                    tempDir,
                    "StreamLoop.wav",
                    "a1100000000000000000000000000a11",
                    2,
                    "StreamSpeaker");

                LogRecorder.Clear();
                using (BridgeHost host = new BridgeHost())
                {
                    Check.Equal(
                        "the transport rate is the fixture rate",
                        SampleRate,
                        (int)RuntimeInterop.unitas_runtime_audio_get_device_sample_rate(host.Handle));

                    host.LoadScene(scenePath);
                    host.Tick(0.016);

                    IReadOnlyList<LogEntry> entries = LogRecorder.Search("[scene-audio] source=StreamSpeaker");
                    Check.Equal("the streamed scene source logs one [scene-audio] line", 1, entries.Count);
                    string line = entries.Count > 0 ? entries[0].Message : string.Empty;
                    Check.That("the streamed scene audio line reports load=streaming", line.Contains("load=streaming", StringComparison.Ordinal));
                    Check.That("the streamed scene audio line reports native_stream_id", line.Contains("native_stream_id=", StringComparison.Ordinal));
                    Check.That("the streamed scene audio line does not report native_clip_id", !line.Contains("native_clip_id=", StringComparison.Ordinal));

                    GameObject? speaker = GameObject.Find("StreamSpeaker");
                    Check.That("the streamed scene speaker exists", speaker != null);
                    AudioSource? source = speaker?.GetComponent<AudioSource>();
                    Check.That("the streamed scene speaker carries an AudioSource", source != null);
                    ulong entityId = speaker?.NativeEntityId ?? 0UL;
                    Check.That("the streamed scene speaker has a native entity", entityId != 0UL);

                    bool hasConfig = host.TryGetAudioSourceConfig(entityId, out AudioSourceConfig config);
                    Check.That("the streamed scene source reports a runtime config", hasConfig);
                    Check.That("the streamed scene source released its resident clip", hasConfig && config.ClipId == 0UL);
                    Check.That("the streamed scene source loops", hasConfig && config.Looping);

                    float[] mixed = host.MixAudio(LoopFrames * 3);
                    Check.Equal(
                        "MixAudio returns three loops of interleaved stereo frames",
                        LoopFrames * 3 * 2,
                        mixed.Length);

                    float peak = 0f;
                    float maxDelta = 0f;
                    for (int index = 0; index < mixed.Length; index++)
                    {
                        float magnitude = Math.Abs(mixed[index]);
                        if (magnitude > peak)
                        {
                            peak = magnitude;
                        }
                    }

                    for (int frame = 1; frame * 2 < mixed.Length; frame++)
                    {
                        float delta = Math.Abs(mixed[frame * 2] - mixed[(frame - 1) * 2]);
                        if (delta > maxDelta)
                        {
                            maxDelta = delta;
                        }
                    }

                    Check.That("the streamed mix is audible", peak > 0.05f);
                    Check.That("the streamed mix has no discontinuity spike", maxDelta < 0.15f);

                    float maxLoopError = 0f;
                    for (int frame = 0; frame + LoopFrames < LoopFrames * 3; frame++)
                    {
                        float here = Math.Abs(mixed[frame * 2]);
                        if (here < 0.01f)
                        {
                            continue;
                        }

                        float error = Math.Abs(mixed[frame * 2] - mixed[(frame + LoopFrames) * 2]);
                        if (error > maxLoopError)
                        {
                            maxLoopError = error;
                        }
                    }

                    Check.That("the streamed mix repeats across the loop seam", maxLoopError < 0.05f);

                    if (speaker != null)
                    {
                        UnityEngine.Object.DestroyImmediate(speaker);
                    }
                }
            }
            finally
            {
                DeleteTempDir(tempDir);
            }
        }

        /// <summary>
        /// A stream-bound source exposes the streamed track's metadata as a
        /// non-null clip, and playing that source keeps the music binding and
        /// its playback position: the clip is a placeholder, not a resident
        /// clip the runtime would rebind.
        /// </summary>
        private static void TestStreamedSceneClipExposesTrackMetadata()
        {
            string tempDir = CreateTempDir("unitas_bridge_audio_stream_metadata");
            try
            {
                string scenePath = WriteFixture(
                    tempDir,
                    "StreamLoop.wav",
                    "c3300000000000000000000000000c33",
                    2,
                    "MetadataSpeaker");

                LogRecorder.Clear();
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.016);

                    GameObject? speaker = GameObject.Find("MetadataSpeaker");
                    Check.That("the streamed scene speaker exists", speaker != null);
                    AudioSource? source = speaker?.GetComponent<AudioSource>();
                    Check.That("the streamed scene speaker carries an AudioSource", source != null);
                    Check.That("the stream-bound source exposes a clip", source?.clip != null);

                    AudioClip? clip = source?.clip;
                    Check.Equal("the stream-bound clip carries the track name", "StreamLoop", clip?.name ?? string.Empty);
                    Check.Equal("the stream-bound clip carries the track channel count", 1, clip?.channels ?? 0);
                    Check.Equal("the stream-bound clip carries the track sample rate", SampleRate, clip?.frequency ?? 0);
                    Check.That(
                        "the stream-bound clip carries the track duration",
                        Math.Abs((clip?.length ?? 0f) - (LoopFrames / (float)SampleRate)) < 1e-6f);
                    Check.That("the stream-bound clip is not a resident clip", clip != null && clip.NativeClipId == 0UL);

                    host.MixAudio(LoopFrames);
                    float before = source?.time ?? 0f;
                    Check.That("the streamed source advances its playback position", before > 0f);

                    source?.Play();
                    float after = source?.time ?? 0f;
                    Check.That("playing the stream-bound source keeps its playback position", after >= before);

                    float[] mixed = host.MixAudio(LoopFrames * 2);
                    float peak = 0f;
                    for (int index = 0; index < mixed.Length; index++)
                    {
                        float magnitude = Math.Abs(mixed[index]);
                        if (magnitude > peak)
                        {
                            peak = magnitude;
                        }
                    }

                    Check.That("the stream-bound source keeps playing after it is played", peak > 0.05f);

                    if (speaker != null)
                    {
                        UnityEngine.Object.DestroyImmediate(speaker);
                    }
                }
            }
            finally
            {
                DeleteTempDir(tempDir);
            }
        }

        /// <summary>
        /// A clip whose meta declares `loadType: 0` keeps the resident-clip
        /// route and the diagnostic it logs today.
        /// </summary>
        private static void TestBakedSceneClipKeepsTheResidentDiagnostic()
        {
            string tempDir = CreateTempDir("unitas_bridge_audio_baked");
            try
            {
                string scenePath = WriteFixture(
                    tempDir,
                    "BakedLoop.wav",
                    "b2200000000000000000000000000b22",
                    0,
                    "BakedSpeaker");

                LogRecorder.Clear();
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.016);

                    IReadOnlyList<LogEntry> entries = LogRecorder.Search("[scene-audio] source=BakedSpeaker");
                    Check.Equal("the baked scene source logs one [scene-audio] line", 1, entries.Count);
                    string line = entries.Count > 0 ? entries[0].Message : string.Empty;
                    Check.That("the baked scene audio line keeps the resident clip binding", line.Contains("binding=scene native_clip_id=", StringComparison.Ordinal));
                    Check.That("the baked scene audio line does not report load=streaming", !line.Contains("load=streaming", StringComparison.Ordinal));
                    Check.That("the baked scene audio line does not report native_stream_id", !line.Contains("native_stream_id=", StringComparison.Ordinal));
                    Check.That("the baked scene audio line does not carry a load field", !line.Contains(" load=", StringComparison.Ordinal));

                    GameObject? speaker = GameObject.Find("BakedSpeaker");
                    Check.That("the baked scene speaker exists", speaker != null);
                    AudioSource? source = speaker?.GetComponent<AudioSource>();
                    Check.That("the baked scene speaker carries an AudioSource", source != null);
                    Check.That(
                        "the baked scene source exposes its resident clip",
                        source?.clip != null && source.clip.NativeClipId != 0UL);
                    ulong entityId = speaker?.NativeEntityId ?? 0UL;
                    bool hasConfig = host.TryGetAudioSourceConfig(entityId, out AudioSourceConfig config);
                    Check.That("the baked scene source reports a runtime config", hasConfig);
                    Check.That("the baked scene source keeps its resident clip", hasConfig && config.ClipId != 0UL);

                    if (speaker != null)
                    {
                        UnityEngine.Object.DestroyImmediate(speaker);
                    }
                }
            }
            finally
            {
                DeleteTempDir(tempDir);
            }
        }

        private static string CreateTempDir(string prefix)
        {
            string dir = Path.Combine(Path.GetTempPath(), prefix + "_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(dir);
            return dir;
        }

        private static void DeleteTempDir(string dir)
        {
            try
            {
                if (Directory.Exists(dir))
                {
                    Directory.Delete(dir, true);
                }
            }
            catch (IOException)
            {
            }
            catch (UnauthorizedAccessException)
            {
            }
        }

        /// <summary>
        /// Writes a project whose scene references one audio clip: the clip's
        /// meta declares the load type under test.
        /// </summary>
        private static string WriteFixture(string root, string clipName, string guid, int loadType, string sourceName)
        {
            string assets = Path.Combine(root, "Assets");
            string audioDir = Path.Combine(assets, "Audio");
            string sceneDir = Path.Combine(assets, "Scenes");
            Directory.CreateDirectory(Path.Combine(root, "ProjectSettings"));
            Directory.CreateDirectory(audioDir);
            Directory.CreateDirectory(sceneDir);

            string clipPath = Path.Combine(audioDir, clipName);
            File.WriteAllBytes(clipPath, BuildToneWav(SampleRate, LoopFrames, ToneHz, ToneAmplitude));
            File.WriteAllText(
                clipPath + ".meta",
                "fileFormatVersion: 2\n"
                + $"guid: {guid}\n"
                + "AudioImporter:\n"
                + "  externalObjects: {}\n"
                + "  serializedVersion: 2\n"
                + "  defaultSettings:\n"
                + "    serializedVersion: 2\n"
                + $"    loadType: {loadType}\n"
                + "    sampleRateSetting: 0\n"
                + "    compressionFormat: 0\n"
                + "    quality: 1\n"
                + "  userData:\n"
                + "  assetBundleName:\n"
                + "  assetBundleVariant:\n");

            string scenePath = Path.Combine(sceneDir, Path.GetFileNameWithoutExtension(clipName) + ".unity");
            File.WriteAllText(scenePath, BuildSceneYaml(sourceName, guid));
            return scenePath;
        }

        private static string BuildSceneYaml(string sourceName, string guid)
        {
            return "%YAML 1.1\n"
                + "%TAG !u! tag:unity3d.com,2011:\n"
                + "--- !u!1 &100\n"
                + "GameObject:\n"
                + $"  m_Name: {sourceName}\n"
                + "  m_Layer: 0\n"
                + "--- !u!4 &101\n"
                + "Transform:\n"
                + "  m_GameObject: {fileID: 100}\n"
                + "  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n"
                + "  m_LocalPosition: {x: 0, y: 0, z: 0}\n"
                + "  m_LocalScale: {x: 1, y: 1, z: 1}\n"
                + "  m_Children: []\n"
                + "  m_Father: {fileID: 0}\n"
                + "--- !u!82 &102\n"
                + "AudioSource:\n"
                + "  m_GameObject: {fileID: 100}\n"
                + "  m_Enabled: 1\n"
                + $"  m_audioClip: {{fileID: 8300000, guid: {guid}, type: 3}}\n"
                + "  m_PlayOnAwake: 1\n"
                + "  m_Volume: 1\n"
                + "  m_Pitch: 1\n"
                + "  Loop: 1\n"
                + "  Mute: 0\n"
                + "  Priority: 64\n"
                + "  m_SpatialBlend: 0\n"
                + "  MinDistance: 1\n"
                + "  MaxDistance: 500\n";
        }

        private static byte[] BuildToneWav(int sampleRate, int frameCount, double frequency, double amplitude)
        {
            int dataBytes = frameCount * 2;
            byte[] buffer = new byte[44 + dataBytes];

            buffer[0] = (byte)'R';
            buffer[1] = (byte)'I';
            buffer[2] = (byte)'F';
            buffer[3] = (byte)'F';
            BitConverter.GetBytes(36 + dataBytes).CopyTo(buffer, 4);
            buffer[8] = (byte)'W';
            buffer[9] = (byte)'A';
            buffer[10] = (byte)'V';
            buffer[11] = (byte)'E';
            buffer[12] = (byte)'f';
            buffer[13] = (byte)'m';
            buffer[14] = (byte)'t';
            buffer[15] = (byte)' ';
            BitConverter.GetBytes(16).CopyTo(buffer, 16);
            BitConverter.GetBytes((short)1).CopyTo(buffer, 20);
            BitConverter.GetBytes((short)1).CopyTo(buffer, 22);
            BitConverter.GetBytes(sampleRate).CopyTo(buffer, 24);
            BitConverter.GetBytes(sampleRate * 2).CopyTo(buffer, 28);
            BitConverter.GetBytes((short)2).CopyTo(buffer, 32);
            BitConverter.GetBytes((short)16).CopyTo(buffer, 34);
            buffer[36] = (byte)'d';
            buffer[37] = (byte)'a';
            buffer[38] = (byte)'t';
            buffer[39] = (byte)'a';
            BitConverter.GetBytes(dataBytes).CopyTo(buffer, 40);

            for (int frame = 0; frame < frameCount; frame++)
            {
                double phase = 2.0 * Math.PI * frequency * frame / sampleRate;
                short sample = (short)Math.Round(amplitude * short.MaxValue * Math.Sin(phase));
                BitConverter.GetBytes(sample).CopyTo(buffer, 44 + (frame * 2));
            }

            return buffer;
        }
    }
}
