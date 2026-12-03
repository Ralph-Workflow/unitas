using System;
using UnityEngine;
using System.Collections.Generic;
using UnityEngine.Events;

namespace UnityEngine.UI
{
    public class Dropdown : MonoBehaviour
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

        public DropdownEvent onValueChanged { get; set; } = new DropdownEvent();

        public List<OptionData> options
        {
            get => _options;
            set => _options = value ?? new List<OptionData>();
        }

        public int value
        {
            get => _value;
            set => SetValue(value, true);
        }

        public void SetValueWithoutNotify(int input)
        {
            SetValue(input, false);
        }

        private void SetValue(int value, bool sendCallback)
        {
            int clamped = _options.Count > 0
                ? Math.Clamp(value, 0, _options.Count - 1)
                : 0;
            if (_value == clamped)
            {
                return;
            }
            _value = clamped;
            if (sendCallback)
            {
                onValueChanged.Invoke(_value);
            }
        }

        public void AddOptions(List<OptionData> options)
        {
            if (options != null)
            {
                _options.AddRange(options);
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
        }

        public void ClearOptions()
        {
            _options.Clear();
            _value = 0;
        }
    }
}
