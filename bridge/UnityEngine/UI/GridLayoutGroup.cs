namespace UnityEngine.UI
{
    public class GridLayoutGroup : LayoutGroup
    {
        public enum Constraint
        {
            Flexible = 0,
            FixedColumnCount = 1,
            FixedRowCount = 2,
        }

        private Vector2 _cellSize = new Vector2(100f, 100f);
        private Vector2 _spacing = Vector2.zero;
        private Constraint _constraint = Constraint.Flexible;
        private int _constraintCount = 2;

        public Vector2 cellSize
        {
            get => _cellSize;
            set
            {
                _cellSize = value;
                ApplyLayoutGroup();
            }
        }

        public Vector2 spacing
        {
            get => _spacing;
            set
            {
                _spacing = value;
                ApplyLayoutGroup();
            }
        }

        public Constraint constraint
        {
            get => _constraint;
            set
            {
                _constraint = value;
                ApplyLayoutGroup();
            }
        }

        /// <summary>
        /// Pushes the grid rules to the native canvas: the cell size, the
        /// spacing, the constraint and the enabled flag travel together.
        /// </summary>
        protected override void ApplyLayoutGroup()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetGridLayoutGroup(
                objectId,
                _cellSize.x,
                _cellSize.y,
                _spacing.x,
                _spacing.y,
                (uint)_constraint,
                (uint)_constraintCount,
                isActiveAndEnabled);
        }

        public int constraintCount
        {
            get => _constraintCount;
            set
            {
                _constraintCount = value < 1 ? 1 : value;
                ApplyLayoutGroup();
            }
        }

        internal override void OnEnabledChanged(bool isEnabled)
        {
            base.OnEnabledChanged(isEnabled);
            ApplyLayoutGroup();
        }

        public override void CalculateLayoutInputHorizontal() { }

        public override void CalculateLayoutInputVertical() { }

        public override void SetLayoutHorizontal() { }

        public override void SetLayoutVertical() { }
    }
}
