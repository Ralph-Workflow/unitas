namespace UnityEngine.UI
{
    public class CanvasGroup : MonoBehaviour
    {
        private float _alpha = 1f;
        private bool _interactable = true;
        private bool _blocksRaycasts = true;
        private bool _ignoreParentGroups;

        public float alpha
        {
            get => _alpha;
            set
            {
                _alpha = value;
                ApplyGroup();
            }
        }

        public bool interactable
        {
            get => _interactable;
            set
            {
                _interactable = value;
                ApplyGroup();
            }
        }

        public bool blocksRaycasts
        {
            get => _blocksRaycasts;
            set
            {
                _blocksRaycasts = value;
                ApplyGroup();
            }
        }

        public bool ignoreParentGroups
        {
            get => _ignoreParentGroups;
            set
            {
                _ignoreParentGroups = value;
                ApplyGroup();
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

        public override void OnEnable()
        {
            ApplyGroup();
        }

        public override void OnDisable()
        {
            ApplyGroup();
        }

        private void ApplyGroup()
        {
            IUiProvider? provider = Ui.Provider;
            ulong objectId = NativeObjectId;
            if (provider == null || objectId == 0UL)
            {
                return;
            }

            provider.SetCanvasGroup(
                objectId,
                _alpha,
                _interactable,
                _blocksRaycasts,
                _ignoreParentGroups,
                isActiveAndEnabled);
        }
    }
}
