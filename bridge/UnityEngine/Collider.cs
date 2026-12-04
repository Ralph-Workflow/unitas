namespace UnityEngine
{
    public abstract class Collider : Component
    {
        private bool _enabled = true;
        private bool _isTrigger;
        private LayerMask _includeLayers;
        private LayerMask _excludeLayers;
        private int _layerOverridePriority;

        public bool enabled
        {
            get => _enabled;
            set => _enabled = value;
        }

        public bool isTrigger
        {
            get => _isTrigger;
            set => _isTrigger = value;
        }

        public LayerMask includeLayers
        {
            get => _includeLayers;
            set => _includeLayers = value;
        }

        public LayerMask excludeLayers
        {
            get => _excludeLayers;
            set => _excludeLayers = value;
        }

        public int layerOverridePriority
        {
            get => _layerOverridePriority;
            set => _layerOverridePriority = value;
        }

        public Rigidbody? attachedRigidbody
        {
            get
            {
                GameObject? owner = gameObject;
                return owner == null ? null : owner.GetComponent<Rigidbody>();
            }
        }
    }
}
