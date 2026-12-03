namespace UnityEngine.UI
{
    public class AspectRatioFitter : MonoBehaviour
    {
        public enum AspectMode
        {
            None = 0,
            WidthControlsHeight = 1,
            HeightControlsWidth = 2,
            FitInParent = 3,
            EnvelopeParent = 4,
        }

        private AspectMode _aspectMode = AspectMode.None;
        private float _aspectRatio = 1.0f;

        public AspectMode aspectMode
        {
            get => _aspectMode;
            set => _aspectMode = value;
        }

        public float aspectRatio
        {
            get => _aspectRatio;
            set => _aspectRatio = value;
        }

        public virtual void SetLayoutHorizontal() { }

        public virtual void SetLayoutVertical() { }
    }
}
