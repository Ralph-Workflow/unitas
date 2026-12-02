using System;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_audio_analysis_output(
            uint channel,
            ulong outSamples,
            uint count);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_audio_analysis_spectrum(
            ulong samples,
            uint sampleCount,
            ulong outBins,
            uint binCount);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_audio_analysis_config_version();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern uint unitas_runtime_audio_analysis_spectrum_bins();
        // END GENERATED: tools/emit_bindings.py
    }
}
