using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine.Profiling;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        private const uint ProfilerCaptureMagic = 0x50524643;
        private const uint ProfilerCaptureVersion = 2;

        private static readonly ProfilerHostImpl ProfilerHostInstance = new ProfilerHostImpl();
        private static bool _profilerRecording;

        public static void InstallProfilerHost()
        {
            Profiler.ProfilerHost = ProfilerHostInstance;
        }

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_profiler_start_capture();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_profiler_stop_capture();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_profiler_capture_size();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr unitas_runtime_profiler_capture_buffer(ulong capacity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr unitas_runtime_profiler_scratch_buffer(ulong capacity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_profiler_begin_sample(ulong address, ulong length);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_profiler_end_sample();

        private sealed class ProfilerHostImpl : IProfilerHost
        {
            public bool IsRecording => _profilerRecording;

            public void StartCapture()
            {
                _profilerRecording = true;
                unitas_runtime_profiler_start_capture();
            }

            public void StopCapture()
            {
                _profilerRecording = false;
                unitas_runtime_profiler_stop_capture();
            }

            public void BeginSample(string name)
            {
                if (!_profilerRecording || string.IsNullOrEmpty(name))
                {
                    return;
                }

                byte[] bytes = Encoding.UTF8.GetBytes(name);
                IntPtr buffer = unitas_runtime_profiler_scratch_buffer((ulong)Math.Max(bytes.Length, 1));
                if (buffer == IntPtr.Zero)
                {
                    return;
                }

                Marshal.Copy(bytes, 0, buffer, bytes.Length);
                unitas_runtime_profiler_begin_sample((ulong)buffer.ToInt64(), (ulong)bytes.Length);
            }

            public void EndSample()
            {
                if (!_profilerRecording)
                {
                    return;
                }

                unitas_runtime_profiler_end_sample();
            }

            public ProfilerCapture GetCapture()
            {
                ulong size = unitas_runtime_profiler_capture_size();
                if (size == 0)
                {
                    return ProfilerCapture.Empty;
                }

                IntPtr buffer = unitas_runtime_profiler_capture_buffer(size);
                if (buffer == IntPtr.Zero)
                {
                    return ProfilerCapture.Empty;
                }

                byte[] bytes = new byte[(int)size];
                Marshal.Copy(buffer, bytes, 0, (int)size);
                return DeserializeProfilerCapture(bytes);
            }
        }

        private static ProfilerCapture DeserializeProfilerCapture(byte[] bytes)
        {
            using (MemoryStream stream = new MemoryStream(bytes))
            using (BinaryReader reader = new BinaryReader(stream))
            {
                try
                {
                    return ReadProfilerCapture(reader);
                }
                catch (EndOfStreamException)
                {
                    return ProfilerCapture.Empty;
                }
            }
        }

        private static ProfilerCapture ReadProfilerCapture(BinaryReader reader)
        {
            if (reader.ReadUInt32() != ProfilerCaptureMagic)
            {
                return ProfilerCapture.Empty;
            }

            if (reader.ReadUInt32() != ProfilerCaptureVersion)
            {
                return ProfilerCapture.Empty;
            }

            _ = reader.ReadUInt32();
            _ = reader.ReadUInt32();
            _ = reader.ReadUInt64();
            ulong rootDurationNs = reader.ReadUInt64();
            string? rootName = ReadProfilerName(reader);
            if (rootName == null)
            {
                return ProfilerCapture.Empty;
            }

            ProfilerMarkerNode root = new ProfilerMarkerNode(rootName, rootDurationNs, 0);
            List<ProfilerMarkerNode> allNodes = new List<ProfilerMarkerNode> { root };
            List<ProfilerMarkerNode> ancestors = new List<ProfilerMarkerNode> { root };

            while (reader.BaseStream.Position < reader.BaseStream.Length)
            {
                int depth = (int)reader.ReadUInt32();
                ulong durationNs = reader.ReadUInt64();
                string? name = ReadProfilerName(reader);
                if (name == null)
                {
                    return ProfilerCapture.Empty;
                }

                ProfilerMarkerNode node = new ProfilerMarkerNode(name, durationNs, depth);
                allNodes.Add(node);

                while (ancestors.Count > depth)
                {
                    ancestors.RemoveAt(ancestors.Count - 1);
                }

                if (ancestors.Count > 0 && ancestors.Count == depth)
                {
                    ancestors[ancestors.Count - 1].AddChild(node);
                }

                ancestors.Add(node);
            }

            return new ProfilerCapture(root, allNodes);
        }

        private static string? ReadProfilerName(BinaryReader reader)
        {
            uint length = reader.ReadUInt32();
            if (length > (uint)(reader.BaseStream.Length - reader.BaseStream.Position))
            {
                return null;
            }

            return Encoding.UTF8.GetString(reader.ReadBytes((int)length));
        }
    }
}
