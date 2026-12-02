using System;
using System.Collections.Generic;
using System.Globalization;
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
        private const uint ProfilerCaptureFlagTruncated = 1;

        private static readonly ProfilerHostImpl ProfilerHostInstance = new ProfilerHostImpl();
        private static bool _profilerRecording;

        public static void InstallProfilerHost()
        {
            Profiler.ProfilerHost = ProfilerHostInstance;
        }

        // BEGIN GENERATED: tools/emit_bindings.py profiler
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
        // END GENERATED: tools/emit_bindings.py profiler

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

        /// Decodes the capture bytes the runtime profiler wrote. The layout is
        /// the runtime's own: a magic, a version, the number of markers the
        /// capture retains, the retention flags, the measured time the
        /// retained tree no longer holds, the root duration and name, and
        /// then the markers in the order they were written, each carrying its
        /// depth in the tree. A capture of another version is refused with an
        /// error, so a reader never mistakes it for an empty capture.
        internal static ProfilerCapture DeserializeProfilerCapture(byte[] bytes)
        {
            using (MemoryStream stream = new MemoryStream(bytes))
            using (BinaryReader reader = new BinaryReader(stream))
            {
                uint magic = reader.ReadUInt32();
                if (magic != ProfilerCaptureMagic)
                {
                    throw new InvalidDataException(
                        "the capture carries the unknown magic 0x"
                        + magic.ToString("x8", CultureInfo.InvariantCulture));
                }

                uint version = reader.ReadUInt32();
                if (version != ProfilerCaptureVersion)
                {
                    throw new InvalidDataException(
                        "the capture carries the unsupported version "
                        + version.ToString(CultureInfo.InvariantCulture));
                }

                uint retainedNodes = reader.ReadUInt32();
                uint flags = reader.ReadUInt32();
                ulong droppedNanoseconds = reader.ReadUInt64();
                ulong rootDurationNanoseconds = reader.ReadUInt64();
                string rootName = ReadCaptureString(reader);

                List<CaptureMarker> markers = new List<CaptureMarker>();
                while (stream.Position < stream.Length)
                {
                    int depth = (int)reader.ReadUInt32();
                    ulong durationNanoseconds = reader.ReadUInt64();
                    string name = ReadCaptureString(reader);
                    markers.Add(new CaptureMarker(name, durationNanoseconds, depth));
                }

                // The first marker is the capture root when the runtime wrote
                // one; the frames hang below it.
                int index = markers.Count > 0 && markers[0].Depth == 0 ? 1 : 0;
                ProfilerMarkerNode root = new ProfilerMarkerNode(rootName, rootDurationNanoseconds, 0);
                List<ProfilerMarkerNode> allNodes = new List<ProfilerMarkerNode> { root };
                CollectCaptureChildren(markers, ref index, 1, root, allNodes);

                return new ProfilerCapture(
                    root,
                    allNodes,
                    (flags & ProfilerCaptureFlagTruncated) != 0,
                    retainedNodes,
                    droppedNanoseconds);
            }
        }

        /// Reads a name the capture wrote: its length and then its bytes.
        private static string ReadCaptureString(BinaryReader reader)
        {
            uint length = reader.ReadUInt32();
            if (length > reader.BaseStream.Length - reader.BaseStream.Position)
            {
                throw new InvalidDataException(
                    "the capture marker name runs past the end of the capture");
            }

            byte[] nameBytes = reader.ReadBytes((int)length);
            return Encoding.UTF8.GetString(nameBytes);
        }

        /// Collects the markers at one depth and the markers nested below
        /// them, the way the capture wrote them.
        private static void CollectCaptureChildren(
            List<CaptureMarker> markers,
            ref int index,
            int depth,
            ProfilerMarkerNode parent,
            List<ProfilerMarkerNode> allNodes)
        {
            while (index < markers.Count && markers[index].Depth == depth)
            {
                CaptureMarker marker = markers[index];
                index++;
                ProfilerMarkerNode node = new ProfilerMarkerNode(
                    marker.Name, marker.DurationNanoseconds, marker.Depth);
                allNodes.Add(node);
                CollectCaptureChildren(markers, ref index, depth + 1, node, allNodes);
                parent.AddChild(node);
            }
        }

        /// One marker of a capture, in the order the runtime wrote it.
        private sealed class CaptureMarker
        {
            public CaptureMarker(string name, ulong durationNanoseconds, int depth)
            {
                Name = name;
                DurationNanoseconds = durationNanoseconds;
                Depth = depth;
            }

            public string Name { get; }

            public ulong DurationNanoseconds { get; }

            public int Depth { get; }
        }
    }
}
