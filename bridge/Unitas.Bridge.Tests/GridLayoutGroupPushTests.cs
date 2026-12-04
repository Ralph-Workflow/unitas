using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The managed grid layout group pushes its cell size, its spacing, its
    /// constraint and its enabled flag to the native canvas.
    /// </summary>
    public static class GridLayoutGroupPushTests
    {
        private const ulong GridObjectId = 90910UL;

        public static void Run()
        {
            TheGridPushesItsCellRules();
        }

        private static void TheGridPushesItsCellRules()
        {
            IUiProvider? previous = Ui.Provider;
            RecordingProvider provider = new RecordingProvider();
            GameObject owner = new GameObject("GridPanel");
            try
            {
                Ui.Provider = provider;
                owner.AssignNativeEntityId(GridObjectId);
                GridLayoutGroup? grid = owner.AddComponent<GridLayoutGroup>();
                Check.That("The grid component attaches to its game object", grid != null);
                if (grid == null)
                {
                    return;
                }

                Check.Equal("The grid binds to the native scene object", (int)GridObjectId, (int)grid.NativeObjectId);
                Check.Equal("The grid pushes nothing before a change", 0, provider.PushCount);

                grid.cellSize = new Vector2(64f, 48f);
                Check.Equal("The grid pushes the cell width", 64f, provider.LastCellWidth);
                Check.Equal("The grid pushes the cell height", 48f, provider.LastCellHeight);
                Check.Equal("The grid pushes the object id", (int)GridObjectId, (int)provider.LastObjectId);
                Check.That("The grid pushes the enabled flag", provider.LastEnabled);
                Check.Equal("The grid starts flexible", 0, provider.LastConstraint);
                Check.Equal("The grid starts with two cells per row", 2, provider.LastConstraintCount);

                grid.spacing = new Vector2(8f, 4f);
                Check.Equal("The grid pushes the horizontal spacing", 8f, provider.LastSpacingX);
                Check.Equal("The grid pushes the vertical spacing", 4f, provider.LastSpacingY);
                Check.Equal("The grid keeps the pushed cell size", 64f, provider.LastCellWidth);

                grid.constraint = GridLayoutGroup.Constraint.FixedColumnCount;
                Check.Equal("The grid pushes the column constraint", 1, provider.LastConstraint);

                grid.constraintCount = 3;
                Check.Equal("The grid pushes the constraint count", 3, provider.LastConstraintCount);
                Check.Equal("The grid keeps the pushed constraint", 1, provider.LastConstraint);

                grid.constraintCount = 0;
                Check.Equal("The grid clamps the constraint count", 1, provider.LastConstraintCount);
                Check.Equal("The grid keeps the clamped count", 1, grid.constraintCount);

                grid.constraint = GridLayoutGroup.Constraint.FixedRowCount;
                Check.Equal("The grid pushes the row constraint", 2, provider.LastConstraint);

                grid.enabled = false;
                Check.That("The grid pushes the disabled flag", !provider.LastEnabled);

                grid.enabled = true;
                Check.That("The grid pushes the enabled flag", provider.LastEnabled);

                Check.Equal("The grid pushes its state once per change", 8, provider.PushCount);
            }
            finally
            {
                Ui.Provider = previous;
                UnityEngine.Object.DestroyImmediate(owner);
            }
        }

        /// <summary>
        /// Records what the managed grid pushes.
        /// </summary>
        private sealed class RecordingProvider : IUiProvider
        {
            internal int PushCount;
            internal ulong LastObjectId;
            internal float LastCellWidth;
            internal float LastCellHeight;
            internal float LastSpacingX;
            internal float LastSpacingY;
            internal uint LastConstraint;
            internal uint LastConstraintCount;
            internal bool LastEnabled;

            public int SetText(ulong objectId, string text) => 0;

            public int SetTextStyle(ulong objectId, float fontSize, Color color) => 0;

            public int SetTextLayout(
                ulong objectId,
                TextAnchor alignment,
                HorizontalWrapMode horizontalOverflow,
                VerticalWrapMode verticalOverflow,
                float lineSpacing) => 0;

            public bool IsPointerOver() => false;

            public int PollPointerEvents(ulong[] events) => 0;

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
                PushCount++;
                LastObjectId = objectId;
                LastCellWidth = cellWidth;
                LastCellHeight = cellHeight;
                LastSpacingX = spacingX;
                LastSpacingY = spacingY;
                LastConstraint = constraint;
                LastConstraintCount = constraintCount;
                LastEnabled = enabled;
                return 0;
            }
        }
    }
}
