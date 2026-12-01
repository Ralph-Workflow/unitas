namespace UnityEngine.UI
{
    /// <summary>Managed uGUI canvas scaler: a thin wrapper over the native UI object.</summary>
    public class CanvasScaler : MonoBehaviour
    {
        /// <summary>How the canvas scales its content with the screen.</summary>
        public enum ScaleMode
        {
            ConstantPixelSize = 0,
            ScaleWithScreenSize = 1,
            ConstantPhysicalSize = 2,
        }

        /// <summary>How the canvas matches the screen width against its height.</summary>
        public enum ScreenMatchMode
        {
            MatchWidthOrHeight = 0,
            Expand = 1,
            Shrink = 2,
        }

        public enum Unit
        {
            Centimeters = 0,
            Millimeters = 1,
            Inches = 2,
            Points = 3,
            Picas = 4,
        }

        private ScaleMode _uiScaleMode = ScaleMode.ScaleWithScreenSize;
        private ScreenMatchMode _screenMatchMode = ScreenMatchMode.MatchWidthOrHeight;
        private Vector2 _referenceResolution = new Vector2(800f, 600f);
        private float _matchWidthOrHeight = 0.5f;
        private float _scaleFactor = 1f;
        private Unit _physicalUnit = Unit.Centimeters;
        private float _fallbackScreenDPI = 96f;

        /// <summary>How the canvas scales its content with the screen.</summary>
        public ScaleMode uiScaleMode
        {
            get => _uiScaleMode;
            set
            {
                _uiScaleMode = value;
                ApplyScaler();
            }
        }

        /// <summary>How the canvas matches the screen width against its height.</summary>
        public ScreenMatchMode screenMatchMode
        {
            get => _screenMatchMode;
            set
            {
                _screenMatchMode = value;
                ApplyScaler();
            }
        }

        /// <summary>The resolution the canvas is laid out against.</summary>
        public Vector2 referenceResolution
        {
            get => _referenceResolution;
            set
            {
                _referenceResolution = value;
                ApplyScaler();
            }
        }

        /// <summary>Where the match between the screen width and height sits, from zero to one.</summary>
        public float matchWidthOrHeight
        {
            get => _matchWidthOrHeight;
            set
            {
                _matchWidthOrHeight = value;
                ApplyScaler();
            }
        }

        public float scaleFactor
        {
            get => _scaleFactor;
            set
            {
                _scaleFactor = value;
                ApplyScaler();
            }
        }

        public Unit physicalUnit
        {
            get => _physicalUnit;
            set
            {
                _physicalUnit = value;
                ApplyScaler();
            }
        }

        public float fallbackScreenDPI
        {
            get => _fallbackScreenDPI;
            set
            {
                _fallbackScreenDPI = value;
                ApplyScaler();
            }
        }

        /// <summary>Native scene object id of the game object this scaler belongs to.</summary>
        public ulong NativeObjectId
        {
            get
            {
                GameObject? owner = Owner;
                return owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
            }
        }

        internal GameObject? Owner => OwnerOrNull;

        public override void OnEnable()
        {
            ApplyScaler();
        }

        public override void OnDisable()
        {
            ApplyScaler();
        }

        private void ApplyScaler()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetCanvasScaler(
                objectId,
                _uiScaleMode,
                _scaleFactor,
                _referenceResolution,
                _screenMatchMode,
                _matchWidthOrHeight,
                (uint)_physicalUnit,
                _fallbackScreenDPI);
        }
    }
}
