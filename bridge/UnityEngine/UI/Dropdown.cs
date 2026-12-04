using System;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Events;
using UnityEngine.EventSystems;

namespace UnityEngine.UI
{
    public class Dropdown : MonoBehaviour, IPointerClickHandler
    {
        [Serializable]
        public class OptionData
        {
            public string text { get; set; } = string.Empty;
            public object? image { get; set; }

            public OptionData() { }

            public OptionData(string text)
            {
                this.text = text;
            }

            public OptionData(object? image)
            {
                this.image = image;
            }

            public OptionData(string text, object? image)
            {
                this.text = text;
                this.image = image;
            }
        }

        [Serializable]
        public class DropdownEvent : UnityEvent<int> { }

        private int _value;
        private List<OptionData> _options = new List<OptionData>();
        private bool _interactable = true;
        private bool _open;
        private bool _pushingNative;
        private IUiProvider? _syncedProvider;
        private ulong _syncedObjectId;

        public Dropdown()
        {
            UiDropdowns.Register(this);
        }

        public DropdownEvent onValueChanged { get; set; } = new DropdownEvent();

        public List<OptionData> options
        {
            get => _options;
            set
            {
                _options = value ?? new List<OptionData>();
                PushNativeOptions();
            }
        }

        public int value
        {
            get => _value;
            set => SetValue(value, sendCallback: true);
        }

        public bool interactable
        {
            get => _interactable;
            set
            {
                _interactable = value;
                PushNativeOptions();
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

        public void SetValueWithoutNotify(int input)
        {
            SetValue(input, sendCallback: false);
        }

        /// The open state of the option list.
        public bool IsOpen() => _open;

        public void OnPointerClick(PointerEventData eventData)
        {
            if (!_interactable)
            {
                return;
            }

            SetOpen(true);
        }

        /// Reports the selection the native canvas made, so the managed
        /// dropdown reports the change the same way a local one does. The
        /// native canvas closes the list when the option is picked.
        public bool HandleNativeValueChanged(int value)
        {
            _value = value;
            _open = false;
            onValueChanged.Invoke(_value);
            return true;
        }

        public void AddOptions(List<OptionData> options)
        {
            if (options != null)
            {
                _options.AddRange(options);
                PushNativeOptions();
            }
        }

        public void AddOptions(List<string> options)
        {
            if (options == null)
            {
                return;
            }
            for (int i = 0; i < options.Count; i++)
            {
                _options.Add(new OptionData(options[i]));
            }
            PushNativeOptions();
        }

        public void ClearOptions()
        {
            _options.Clear();
            _value = 0;
            PushNativeOptions();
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
            PushNativeState(provider, objectId);
        }

        private void SetValue(int value, bool sendCallback, bool pushNative = true)
        {
            int clamped = _options.Count > 0
                ? Math.Clamp(value, 0, _options.Count - 1)
                : 0;
            bool changed = _value != clamped;
            _value = clamped;
            if (pushNative
                && TryGetNativeTarget(out IUiProvider provider, out ulong objectId, out bool targetChanged))
            {
                if (targetChanged)
                {
                    PushNativeOptionsTo(provider, objectId);
                }

                provider.SetDropdownValue(objectId, _value, notify: false);
            }
            if (changed && sendCallback)
            {
                onValueChanged.Invoke(_value);
            }
        }

        private void SetOpen(bool open)
        {
            if (_open == open)
            {
                return;
            }

            _open = open;
            if (TryGetNativeTarget(out IUiProvider provider, out ulong objectId, out bool targetChanged))
            {
                if (targetChanged)
                {
                    PushNativeState(provider, objectId);
                }

                provider.SetDropdownOpen(objectId, open);
            }
        }

        /// Pushes the managed options to the native side exactly once.
        private void PushNativeOptions()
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

                if (_syncedProvider != currentProvider || _syncedObjectId != objectId)
                {
                    // The sync push already carries the options.
                    EnsureNativeSynced(currentProvider);
                    return;
                }

                PushNativeState(currentProvider, objectId);
            }
            finally
            {
                _pushingNative = false;
            }
        }

        private void PushNativeState(IUiProvider provider, ulong objectId)
        {
            PushNativeOptionsTo(provider, objectId);
            provider.SetDropdownValue(objectId, _value, notify: false);
        }

        private void PushNativeOptionsTo(IUiProvider provider, ulong objectId)
        {
            string[] texts = new string[_options.Count];
            for (int index = 0; index < _options.Count; index++)
            {
                texts[index] = _options[index].text ?? string.Empty;
            }

            provider.SetDropdownOptions(objectId, texts);
        }

        private bool TryGetNativeTarget(
            out IUiProvider provider,
            out ulong objectId,
            out bool targetChanged)
        {
            IUiProvider? currentProvider = Ui.Provider;
            objectId = NativeObjectId;
            targetChanged = false;
            if (currentProvider == null || objectId == 0UL)
            {
                provider = null!;
                return false;
            }

            provider = currentProvider;
            targetChanged = _syncedProvider != provider || _syncedObjectId != objectId;
            _syncedProvider = provider;
            _syncedObjectId = objectId;
            return true;
        }
    }

    internal static class UiDropdowns
    {
        private static readonly List<Dropdown> Dropdowns = new List<Dropdown>();

        internal static void Register(Dropdown dropdown)
        {
            Dropdowns.Add(dropdown);
        }

        internal static void SyncAll(IUiProvider provider)
        {
            for (int index = Dropdowns.Count - 1; index >= 0; index--)
            {
                Dropdown dropdown = Dropdowns[index];
                if (dropdown == null || dropdown.IsDestroyed)
                {
                    Dropdowns.RemoveAt(index);
                    continue;
                }

                if (dropdown.NativeObjectId != 0UL)
                {
                    dropdown.EnsureNativeSynced(provider);
                }
            }
        }

        internal static Dropdown? Find(ulong objectId)
        {
            if (objectId == 0)
            {
                return null;
            }
            for (int index = Dropdowns.Count - 1; index >= 0; index--)
            {
                Dropdown dropdown = Dropdowns[index];
                if (dropdown == null || dropdown.IsDestroyed)
                {
                    Dropdowns.RemoveAt(index);
                    continue;
                }
                if (dropdown.NativeObjectId == objectId)
                {
                    return dropdown;
                }
            }
            return null;
        }
    }
}
