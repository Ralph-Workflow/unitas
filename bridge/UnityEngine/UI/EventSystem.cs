using System.Collections.Generic;

namespace UnityEngine.EventSystems
{
    /// <summary>The pointer event kinds the native side reports.</summary>
    public enum PointerEventKind
    {
        None = 0,
        Enter = 1,
        Exit = 2,
        Down = 3,
        Up = 4,
        Click = 5,
    }

    /// <summary>The payload a pointer handler receives.</summary>
    public class PointerEventData
    {
        public PointerEventData(ulong objectId, float x, float y)
        {
            ObjectId = objectId;
            position = new Vector2(x, y);
        }

        /// <summary>The native scene object the event happened to.</summary>
        public ulong ObjectId { get; }

        /// <summary>Where the pointer stood when the event happened.</summary>
        public Vector2 position { get; }

        /// <summary>The game object the event is dispatched to.</summary>
        public GameObject? pointerCurrentRaycast { get; internal set; }
    }

    public interface IPointerEnterHandler
    {
        void OnPointerEnter(PointerEventData eventData);
    }

    public interface IPointerExitHandler
    {
        void OnPointerExit(PointerEventData eventData);
    }

    public interface IPointerDownHandler
    {
        void OnPointerDown(PointerEventData eventData);
    }

    public interface IPointerUpHandler
    {
        void OnPointerUp(PointerEventData eventData);
    }

    public interface IPointerClickHandler
    {
        void OnPointerClick(PointerEventData eventData);
    }

    /// <summary>
    /// Dispatches the native pointer events to the components that implement
    /// the Unity pointer handler interfaces.
    /// </summary>
    public static class EventSystem
    {
        /// <summary>
        /// Delivers one pointer event to the components of the object it
        /// happened to.
        /// </summary>
        public static bool Execute(ulong objectId, PointerEventKind kind, PointerEventData data)
        {
            GameObject? target = ResolveTarget(objectId);
            if (target == null || target.IsDestroyed)
            {
                return false;
            }

            data.pointerCurrentRaycast = target;
            List<MonoBehaviour> components = new List<MonoBehaviour>();
            target.GetComponents(components);
            bool handled = false;
            for (int index = 0; index < components.Count; index++)
            {
                MonoBehaviour component = components[index];
                if (component == null || component.IsDestroyed)
                {
                    continue;
                }

                switch (kind)
                {
                    case PointerEventKind.Enter:
                        if (component is IPointerEnterHandler enter)
                        {
                            enter.OnPointerEnter(data);
                            handled = true;
                        }

                        break;
                    case PointerEventKind.Exit:
                        if (component is IPointerExitHandler exit)
                        {
                            exit.OnPointerExit(data);
                            handled = true;
                        }

                        break;
                    case PointerEventKind.Down:
                        if (component is IPointerDownHandler down)
                        {
                            down.OnPointerDown(data);
                            handled = true;
                        }

                        break;
                    case PointerEventKind.Up:
                        if (component is IPointerUpHandler up)
                        {
                            up.OnPointerUp(data);
                            handled = true;
                        }

                        break;
                    case PointerEventKind.Click:
                        if (component is IPointerClickHandler click)
                        {
                            click.OnPointerClick(data);
                            handled = true;
                        }

                        break;
                }
            }

            return handled;
        }

        private static GameObject? ResolveTarget(ulong objectId)
        {
            if (objectId == 0UL)
            {
                return null;
            }

            UnityEngine.UI.Button? button = UnityEngine.UI.UiButtons.Find(objectId);
            if (button != null)
            {
                return button.Owner;
            }

            UnityEngine.UI.Dropdown? dropdown = UnityEngine.UI.UiDropdowns.Find(objectId);
            if (dropdown != null && !dropdown.IsDestroyed)
            {
                return dropdown.Owner;
            }

            UnityEngine.UI.InputField? field = UnityEngine.UI.UiInputFields.Find(objectId);
            if (field != null && !field.IsDestroyed)
            {
                return field.gameObject;
            }

            return null;
        }
    }
}
