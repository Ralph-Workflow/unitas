namespace Unitas.Bridge
{
    internal sealed partial class RuntimeUiProvider
    {
        public int SetGridLayoutGroup(
            ulong objectId,
            float cellWidth,
            float cellHeight,
            float spacingX,
            float spacingY,
            uint constraint,
            uint constraintCount,
            bool enabled)
        {
            return RuntimeInterop.unitas_runtime_ui_grid_layout_group_set(
                _runtimeHandle,
                objectId,
                cellWidth,
                cellHeight,
                spacingX,
                spacingY,
                constraint,
                constraintCount,
                enabled ? 1U : 0U);
        }
    }
}
