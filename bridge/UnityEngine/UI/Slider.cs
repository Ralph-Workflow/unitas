using System.Collections.Generic;
using UnityEngine.Events;

namespace UnityEngine.UI
{
    public class Slider : MonoBehaviour
    {
        public enum Direction
        {
            LeftToRight = 0,
            RightToLeft = 1,
            BottomToTop = 2,
            TopToBottom = 3,
        }

        public sealed class SliderEvent : UnityEvent<float>
        {
            public SliderEvent() : base("Slider", "m_OnValueChanged")
            {
            }
        }

        private SliderEvent? _onValueChanged;
        private float _minValue;
        private float _maxValue = 1f;
        private float _value;
        private bool _wholeNumbers;
        private bool _interactable = true;
        private Direction _direction = Direction.LeftToRight;
        private Component? _fillRect;
        private Component? _handleRect;
        private IUiProvider? _syncedProvider;
        private ulong _syncedObjectId;

        public Slider()
        {
            UiSliders.Register(this);
        }

        public SliderEvent onValueChanged
        {
            get => _onValueChanged ??= new SliderEvent();
            set => _onValueChanged = value;
        }

        public float minValue
        {
            get => _minValue;
            set
            {
                _minValue = value;
                SetValue(_value, sendCallback: false);
                PushNativeConfig();
            }
        }

        public float maxValue
        {
            get => _maxValue;
            set
            {
                _maxValue = value;
                SetValue(_value, sendCallback: false);
                PushNativeConfig();
            }
        }

        public bool wholeNumbers
        {
            get => _wholeNumbers;
            set
            {
                _wholeNumbers = value;
                SetValue(_value, sendCallback: false);
                PushNativeConfig();
            }
        }

        public float value
        {
            get
            {
                PullNativeValue();
                return _value;
            }
            set => SetValue(value, sendCallback: true);
        }

        public float normalizedValue
        {
            get
            {
                float current = value;
                float span = _maxValue - _minValue;
                return span > 0f ? Mathf.Clamp01((current - _minValue) / span) : 0f;
            }
            set => SetValue(_minValue + Mathf.Clamp01(value) * (_maxValue - _minValue), true);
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

        public Direction direction
        {
            get => _direction;
            set
            {
                _direction = value;
                PushNativeConfig();
            }
        }

        public Component? fillRect
        {
            get => _fillRect;
            set
            {
                _fillRect = value;
                PushNativeConfig();
            }
        }

        public Component? handleRect
        {
            get => _handleRect;
            set
            {
                _handleRect = value;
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

        public void SetValueWithoutNotify(float value)
        {
            SetValue(value, sendCallback: false);
        }

        public bool HandleNativeValueChanged(float nativeValue)
        {
            float clamped = Mathf.Clamp(nativeValue, Mathf.Min(_minValue, _maxValue), Mathf.Max(_minValue, _maxValue));
            if (_wholeNumbers)
            {
                clamped = Mathf.Round(clamped);
            }

            _value = clamped;
            onValueChanged.Invoke(_value);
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
            provider.CreateSlider(
                objectId,
                _minValue,
                _maxValue,
                _value,
                _wholeNumbers,
                _direction,
                _interactable && isActiveAndEnabled,
                ResolveRelatedId(_fillRect),
                ResolveRelatedId(_handleRect));
        }

        private void PullNativeValue()
        {
            if (!TryEnsureNativeSync(out IUiProvider provider, out ulong objectId))
            {
                return;
            }

            if (provider.TryGetSliderValue(objectId, out float nativeValue))
            {
                _value = nativeValue;
            }
        }

        private void SetValue(float value, bool sendCallback, bool pushNative = true)
        {
            float clamped = Mathf.Clamp(value, Mathf.Min(_minValue, _maxValue), Mathf.Max(_minValue, _maxValue));
            if (_wholeNumbers)
            {
                clamped = Mathf.Round(clamped);
            }
            if (_value == clamped)
            {
                if (pushNative && TryEnsureNativeSync(out IUiProvider existingProvider, out ulong existingObjectId))
                {
                    existingProvider.SetSliderValue(existingObjectId, _value, notify: false);
                }
                return;
            }
            _value = clamped;
            if (pushNative && TryEnsureNativeSync(out IUiProvider provider, out ulong objectId))
            {
                provider.SetSliderValue(objectId, _value, notify: false);
            }
            if (sendCallback)
            {
                onValueChanged.Invoke(_value);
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
            provider.SetSliderValue(objectId, _value, notify: false);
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

    internal static class UiSliders
    {
        private static readonly List<Slider> Sliders = new List<Slider>();

        internal static void Register(Slider slider)
        {
            Sliders.Add(slider);
        }

        internal static void SyncAll(IUiProvider provider)
        {
            for (int index = Sliders.Count - 1; index >= 0; index--)
            {
                Slider slider = Sliders[index];
                if (slider == null || slider.IsDestroyed)
                {
                    Sliders.RemoveAt(index);
                    continue;
                }

                if (slider.NativeObjectId != 0UL)
                {
                    slider.EnsureNativeSynced(provider);
                }
            }
        }

        internal static Slider? Find(ulong objectId)
        {
            if (objectId == 0UL)
            {
                return null;
            }
            for (int index = Sliders.Count - 1; index >= 0; index--)
            {
                Slider slider = Sliders[index];
                if (slider == null || slider.IsDestroyed)
                {
                    Sliders.RemoveAt(index);
                    continue;
                }
                if (slider.NativeObjectId == objectId)
                {
                    return slider;
                }
            }
            return null;
        }
    }
}
