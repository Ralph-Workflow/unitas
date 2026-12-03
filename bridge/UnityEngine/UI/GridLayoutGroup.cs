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
            set => _cellSize = value;
        }

        public Vector2 spacing
        {
            get => _spacing;
            set => _spacing = value;
        }

        public Constraint constraint
        {
            get => _constraint;
            set => _constraint = value;
        }

        protected override void ApplyLayoutGroup() { }

        public int constraintCount
        {
            get => _constraintCount;
            set => _constraintCount = value < 1 ? 1 : value;
        }

        public override void CalculateLayoutInputHorizontal() { }

        public override void CalculateLayoutInputVertical() { }

        public override void SetLayoutHorizontal() { }

        public override void SetLayoutVertical() { }
    }
}
