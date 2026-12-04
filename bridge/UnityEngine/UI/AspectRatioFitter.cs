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
        private bool _pushingNative;
        private bool _synced;
        private IUiProvider? _syncedProvider;
        private ulong _syncedObjectId;
        private AspectMode _syncedMode;
        private float _syncedRatio;
        private bool _syncedEnabled;

        public AspectMode aspectMode
        {
            get => _aspectMode;
            set
            {
                _aspectMode = value;
                PushNativeState();
            }
        }

        public float aspectRatio
        {
            get => _aspectRatio;
            set
            {
                _aspectRatio = value;
                PushNativeState();
            }
        }

        public ulong NativeObjectId
        {
            get
            {
                GameObject? owner = Owner;
                return owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
            }
        }

        internal GameObject? Owner => OwnerOrNull;

        public virtual void SetLayoutHorizontal() { }

        public virtual void SetLayoutVertical() { }

        internal override void OnEnabledChanged(bool isEnabled)
        {
            base.OnEnabledChanged(isEnabled);
            PushNativeState();
        }

        /// Pushes the managed fitter state to the native side exactly once:
        /// the mode, the aspect ratio and the enabled flag travel together.
        private void PushNativeState()
        {
            if (_pushingNative)
            {
                return;
            }

            _pushingNative = true;
            try
            {
                IUiProvider? currentProvider = Ui.Provider;
                ulong objectId = NativeObjectId;
                if (currentProvider == null || objectId == 0UL)
                {
                    return;
                }

                bool isEnabled = enabled;
                bool targetChanged = !_synced
                    || _syncedProvider != currentProvider
                    || _syncedObjectId != objectId;
                bool stateChanged = !_synced
                    || _syncedMode != _aspectMode
                    || _syncedRatio != _aspectRatio
                    || _syncedEnabled != isEnabled;
                if (!targetChanged && !stateChanged)
                {
                    return;
                }

                _synced = true;
                _syncedProvider = currentProvider;
                _syncedObjectId = objectId;
                _syncedMode = _aspectMode;
                _syncedRatio = _aspectRatio;
                _syncedEnabled = isEnabled;
                currentProvider.SetAspectRatioFitter(
                    objectId,
                    (int)_aspectMode,
                    _aspectRatio,
                    isEnabled);
            }
            finally
            {
                _pushingNative = false;
            }
        }
    }
}
