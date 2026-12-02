using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;

namespace Unitas.Samples.PresentationProbe
{
    public class ProbeUi : MonoBehaviour, IPointerEnterHandler, IPointerExitHandler, IPointerDownHandler, IPointerUpHandler, IPointerClickHandler
    {
        private Button? _button;

        private new void Start()
        {
            _button = GetComponent<Button>();
            if (_button != null)
            {
                _button.onClick.AddListener(OnButtonClicked);
            }

            Debug.Log("[probe] ui ready " + gameObject.name);
        }

        public void OnPointerEnter(UnityEngine.EventSystems.PointerEventData eventData)
        {
            Debug.Log("[probe] enter " + gameObject.name);
        }

        public void OnPointerExit(UnityEngine.EventSystems.PointerEventData eventData)
        {
            Debug.Log("[probe] exit " + gameObject.name);
        }

        public void OnPointerDown(UnityEngine.EventSystems.PointerEventData eventData)
        {
            Debug.Log("[probe] down " + gameObject.name);
        }

        public void OnPointerUp(UnityEngine.EventSystems.PointerEventData eventData)
        {
            Debug.Log("[probe] up " + gameObject.name);
        }

        public void OnPointerClick(UnityEngine.EventSystems.PointerEventData eventData)
        {
            Debug.Log("[probe] click " + gameObject.name);
        }

        private void OnButtonClicked()
        {
            Debug.Log("[probe] onClick " + gameObject.name);
        }
    }
}
