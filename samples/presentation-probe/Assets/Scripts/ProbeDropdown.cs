using System.Collections.Generic;
using UnityEngine;
using UnityEngine.UI;

namespace Unitas.Samples.PresentationProbe
{
    public class ProbeDropdown : MonoBehaviour
    {
        private Dropdown? _dropdown;
        private int _frames;
        private bool _selected;

        private new void Start()
        {
            _dropdown = GetComponent<Dropdown>();
            if (_dropdown == null)
            {
                _dropdown = gameObject.AddComponent<Dropdown>();
            }

            if (_dropdown.options.Count == 0)
            {
                _dropdown.options = new List<Dropdown.OptionData>
                {
                    new Dropdown.OptionData("Alpha"),
                    new Dropdown.OptionData("Beta"),
                    new Dropdown.OptionData("Gamma"),
                };
            }

            _dropdown.onValueChanged.AddListener(OnValueChanged);
            Debug.Log("[probe] dropdown ready " + _dropdown.options.Count);
        }

        private new void Update()
        {
            _frames++;
            if (_selected || _dropdown == null || _frames < 9)
            {
                return;
            }

            _selected = true;
            _dropdown.value = 1;
        }

        private void OnValueChanged(int value)
        {
            Debug.Log("[probe] dropdown value changed " + value);
        }
    }
}
