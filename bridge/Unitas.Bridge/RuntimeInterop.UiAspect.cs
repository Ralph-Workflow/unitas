namespace Unitas.Bridge
{
    internal sealed partial class RuntimeUiProvider
    {
        public int SetAspectRatioFitter(
            ulong objectId,
            int mode,
            float aspectRatio,
            bool enabled)
        {
            // The native export takes the aspect ratio before the mode.
            return RuntimeInterop.unitas_runtime_ui_aspect_ratio_fitter_set(
                _runtimeHandle,
                objectId,
                aspectRatio,
                (uint)mode,
                enabled ? 1U : 0U);
        }
    }
}
