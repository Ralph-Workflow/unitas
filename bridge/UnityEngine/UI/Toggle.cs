using System.Collections.Generic;
using UnityEngine.Events;

namespace UnityEngine.UI
{
    public class Toggle : MonoBehaviour
    {
        public sealed class ToggleEvent : UnityEvent<bool>
        {
            public ToggleEvent() : base("Toggle", "m_OnValueChanged")
            {
            }
        }

        private ToggleEvent? _onValueChanged;
        private bool _isOn;
        private bool _interactable = true;
        private ToggleGroup? _group;
        private Component? _graphic;
        private IUiProvider? _syncedProvider;
        private ulong _syncedObjectId;

        public Toggle()
        {
            UiToggles.Register(this);
        }

        public ToggleEvent onValueChanged
        {
            get => _onValueChanged ??= new ToggleEvent();
            set => _onValueChanged = value;
        }

        public bool isOn
        {
            get
            {
                PullNativeIsOn();
                return _isOn;
            }
            set => SetIsOn(value, sendCallback: true);
        }

        public bool interactable
        {
            get => _interactable;
            set
            {
                _interactable = value;
                PushNativeConfig();
            }
        }

        public ToggleGroup? group
        {
            get => _group;
            set
            {
                _group?.Unregister(this);
                _group = value;
                _group?.Register(this);
                PushNativeConfig();
            }
        }

        public Component? graphic
        {
            get => _graphic;
            set
            {
                _graphic = value;
                PushNativeConfig();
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

        public void SetIsOnWithoutNotify(bool value)
        {
            SetIsOn(value, sendCallback: false);
        }

        public bool HandleNativeValueChanged(bool value)
        {
            _isOn = value;
            if (_isOn && _group != null && _group.ToggleAllowedExclusive(this))
            {
                _group.NotifyToggleOn(this);
            }

            onValueChanged.Invoke(_isOn);
            return true;
        }

        internal void EnsureNativeSynced(IUiProvider provider)
        {
            ulong objectId = NativeObjectId;
            if (objectId == 0UL)
            {
                return;
            }

            if (_syncedProvider == provider && _syncedObjectId == objectId)
            {
                return;
            }

            _syncedProvider = provider;
            _syncedObjectId = objectId;
            provider.CreateToggle(
                objectId,
                _isOn,
                _interactable && isActiveAndEnabled,
                ResolveRelatedId(_graphic),
                _group != null ? _group.NativeObjectId : 0UL);
        }

        private void PullNativeIsOn()
        {
            if (!TryEnsureNativeSync(out IUiProvider provider, out ulong objectId))
            {
                return;
            }

            if (provider.TryGetToggleIsOn(objectId, out bool nativeIsOn))
            {
                _isOn = nativeIsOn;
            }
        }

        private void SetIsOn(bool value, bool sendCallback, bool pushNative = true)
        {
            if (_isOn == value)
            {
                if (pushNative && TryEnsureNativeSync(out IUiProvider existingProvider, out ulong existingObjectId))
                {
                    existingProvider.SetToggleValue(existingObjectId, _isOn, notify: false);
                }
                return;
            }
            _isOn = value;
            if (_isOn && _group != null && _group.ToggleAllowedExclusive(this))
            {
                _group.NotifyToggleOn(this);
            }
            if (pushNative && TryEnsureNativeSync(out IUiProvider provider, out ulong objectId))
            {
                provider.SetToggleValue(objectId, _isOn, notify: false);
            }
            if (sendCallback)
            {
                onValueChanged.Invoke(_isOn);
            }
        }

        private void PushNativeConfig()
        {
            if (!TryEnsureNativeSync(out IUiProvider provider, out ulong objectId))
            {
                return;
            }

            _syncedProvider = null;
            _syncedObjectId = 0UL;
            EnsureNativeSynced(provider);
            provider.SetToggleValue(objectId, _isOn, notify: false);
        }

        private bool TryEnsureNativeSync(out IUiProvider provider, out ulong objectId)
        {
            IUiProvider? currentProvider = Ui.Provider;
            objectId = NativeObjectId;
            if (currentProvider == null || objectId == 0UL)
            {
                provider = null!;
                return false;
            }

            provider = currentProvider;
            EnsureNativeSynced(provider);
            return true;
        }

        private static ulong ResolveRelatedId(Component? component)
        {
            if (component == null || component.IsDestroyed)
            {
                return 0UL;
            }

            GameObject? owner = component.gameObject;
            return owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
        }
    }

    public class ToggleGroup : MonoBehaviour
    {
        private readonly List<Toggle> _toggles = new List<Toggle>();
        private bool _allowSwitchOff;

        public bool allowSwitchOff
        {
            get => _allowSwitchOff;
            set => _allowSwitchOff = value;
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

        internal void Register(Toggle toggle)
        {
            if (!_toggles.Contains(toggle))
            {
                _toggles.Add(toggle);
            }
        }

        internal void Unregister(Toggle toggle)
        {
            _toggles.Remove(toggle);
        }

        internal bool ToggleAllowedExclusive(Toggle active)
        {
            for (int index = 0; index < _toggles.Count; index++)
            {
                Toggle toggle = _toggles[index];
                if (toggle != active && toggle.isOn && !toggle.interactable)
                {
                    return false;
                }
            }
            return true;
        }

        internal void NotifyToggleOn(Toggle active)
        {
            for (int index = 0; index < _toggles.Count; index++)
            {
                Toggle toggle = _toggles[index];
                if (toggle != active)
                {
                    toggle.SetIsOnWithoutNotify(false);
                }
            }
        }
    }

    internal static class UiToggles
    {
        private static readonly List<Toggle> Toggles = new List<Toggle>();

        internal static void Register(Toggle toggle)
        {
            Toggles.Add(toggle);
        }

        internal static void SyncAll(IUiProvider provider)
        {
            for (int index = Toggles.Count - 1; index >= 0; index--)
            {
                Toggle toggle = Toggles[index];
                if (toggle == null || toggle.IsDestroyed)
                {
                    Toggles.RemoveAt(index);
                    continue;
                }

                if (toggle.NativeObjectId != 0UL)
                {
                    toggle.EnsureNativeSynced(provider);
                }
            }
        }

        internal static Toggle? Find(ulong objectId)
        {
            if (objectId == 0UL)
            {
                return null;
            }
            for (int index = Toggles.Count - 1; index >= 0; index--)
            {
                Toggle toggle = Toggles[index];
                if (toggle == null || toggle.IsDestroyed)
                {
                    Toggles.RemoveAt(index);
                    continue;
                }
                if (toggle.NativeObjectId == objectId)
                {
                    return toggle;
                }
            }
            return null;
        }
    }
}
