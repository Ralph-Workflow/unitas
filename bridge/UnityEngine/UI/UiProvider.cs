using System;
using System.Collections.Generic;

namespace UnityEngine.UI
{
    public readonly struct UiInputFieldValueChangedEvent
    {
        public UiInputFieldValueChangedEvent(ulong objectId, string text)
        {
            ObjectId = objectId;
            Text = text ?? string.Empty;
        }

        public ulong ObjectId { get; }

        public string Text { get; }
    }

    public readonly struct UiInputFieldEndEditEvent
    {
        public UiInputFieldEndEditEvent(ulong objectId, string text, bool canceled)
        {
            ObjectId = objectId;
            Text = text ?? string.Empty;
            Canceled = canceled;
        }

        public ulong ObjectId { get; }

        public string Text { get; }

        public bool Canceled { get; }
    }

    public readonly struct UiSliderValueChangedEvent
    {
        public UiSliderValueChangedEvent(ulong objectId, float value)
        {
            ObjectId = objectId;
            Value = value;
        }

        public ulong ObjectId { get; }

        public float Value { get; }
    }

    public readonly struct UiToggleValueChangedEvent
    {
        public UiToggleValueChangedEvent(ulong objectId, bool isOn)
        {
            ObjectId = objectId;
            IsOn = isOn;
        }

        public ulong ObjectId { get; }

        public bool IsOn { get; }
    }

    public interface IUiProvider
    {
        int SetActiveEnabled(ulong objectId, bool enabled) => 0;

        int SetText(ulong objectId, string text);

        int SetTextStyle(ulong objectId, float fontSize, Color color);

        int SetTextLayout(
            ulong objectId,
            TextAnchor alignment,
            HorizontalWrapMode horizontalOverflow,
            VerticalWrapMode verticalOverflow,
            float lineSpacing);

        int SetTextFont(ulong objectId, string family) => 0;

        int RegisterFont(string family, byte[] data) => 0;

        int SetLayoutGroup(
            ulong objectId,
            uint axis,
            ulong paddingPacked,
            float spacing,
            TextAnchor childAlignment,
            uint flags) => 0;

        int SetContentSizeFitter(
            ulong objectId,
            ContentSizeFitter.FitMode horizontalFit,
            ContentSizeFitter.FitMode verticalFit,
            bool enabled) => 0;

        int CreateInputField(
            ulong objectId,
            bool interactable,
            int characterLimit,
            float fontSize) => 0;

        int SetInputFieldText(
            ulong objectId,
            string text,
            bool notify) => 0;

        bool TryGetInputFieldText(
            ulong objectId,
            out string text)
        {
            text = string.Empty;
            return false;
        }

        int SetInputFieldPlaceholder(
            ulong objectId,
            string placeholder) => 0;

        int SetInputFieldInteractable(
            ulong objectId,
            bool interactable) => 0;

        int SetInputFieldCharacterLimit(
            ulong objectId,
            int characterLimit) => 0;

        int GetInputFieldCaretPosition(ulong objectId) => -1;

        int SetInputFieldCaretPosition(
            ulong objectId,
            int caretPosition) => 0;

        int FocusInputField(
            ulong objectId,
            bool focused) => 0;

        bool IsInputFieldFocused(ulong objectId) => false;

        bool WasInputFieldCanceled(ulong objectId) => false;

        int InjectCharEvent(char character) => 0;

        int PollInputFieldValueChanged(List<UiInputFieldValueChangedEvent> events) => 0;

        int PollInputFieldEndEdit(List<UiInputFieldEndEditEvent> events) => 0;

        int SetCanvasGroup(
            ulong objectId,
            float alpha,
            bool interactable,
            bool blocksRaycasts,
            bool ignoreParentGroups,
            bool enabled) => 0;

        int SetCanvasScaler(
            ulong objectId,
            CanvasScaler.ScaleMode scaleMode,
            float scaleFactor,
            Vector2 referenceResolution,
            CanvasScaler.ScreenMatchMode matchMode,
            float matchWidthOrHeight,
            uint physicalUnit,
            float fallbackDpi) => 0;

        int CreateSlider(
            ulong objectId,
            float minValue,
            float maxValue,
            float value,
            bool wholeNumbers,
            Slider.Direction direction,
            bool interactable,
            ulong fillId,
            ulong handleId) => 0;

        int SetSliderValue(
            ulong objectId,
            float value,
            bool notify) => 0;

        bool TryGetSliderValue(
            ulong objectId,
            out float value)
        {
            value = 0f;
            return false;
        }

        int PollSliderValueChanged(List<UiSliderValueChangedEvent> events) => 0;

        int CreateToggle(
            ulong objectId,
            bool isOn,
            bool interactable,
            ulong graphicId,
            ulong groupId) => 0;

        int SetToggleValue(
            ulong objectId,
            bool isOn,
            bool notify) => 0;

        bool TryGetToggleIsOn(
            ulong objectId,
            out bool isOn)
        {
            isOn = false;
            return false;
        }

        int PollToggleValueChanged(List<UiToggleValueChangedEvent> events) => 0;

        int CreateScrollRect(
            ulong objectId,
            ulong contentId,
            ulong viewportId,
            bool horizontal,
            bool vertical,
            float scrollSensitivity) => 0;

        int SetScrollRectNormalizedPosition(
            ulong objectId,
            float x,
            float y) => 0;

        bool TryGetScrollRectNormalizedPosition(
            ulong objectId,
            out Vector2 position)
        {
            position = default;
            return false;
        }

        bool IsPointerOver();

        int PollClicks(ulong[] clicks);
    }

    public static class Ui
    {
        private const int ClickBufferSize = 64;

        private static readonly ulong[] ClickBuffer = new ulong[ClickBufferSize];
        private static readonly List<UiInputFieldValueChangedEvent> ValueChangedBuffer =
            new List<UiInputFieldValueChangedEvent>();
        private static readonly List<UiInputFieldEndEditEvent> EndEditBuffer =
            new List<UiInputFieldEndEditEvent>();
        private static readonly List<UiSliderValueChangedEvent> SliderValueChangedBuffer =
            new List<UiSliderValueChangedEvent>();
        private static readonly List<UiToggleValueChangedEvent> ToggleValueChangedBuffer =
            new List<UiToggleValueChangedEvent>();

        public static IUiProvider? Provider { get; set; }

        public static int PumpClicks()
        {
            IUiProvider? provider = Provider;
            if (provider == null)
            {
                return 0;
            }

            PumpInputFields(provider);
            PumpSliders(provider);
            PumpToggles(provider);
            PumpScrollRects(provider);

            int count = provider.PollClicks(ClickBuffer);
            if (count <= 0)
            {
                return 0;
            }

            if (count > ClickBuffer.Length)
            {
                count = ClickBuffer.Length;
            }

            for (int index = 0; index < count; index++)
            {
                DispatchClick(ClickBuffer[index]);
            }

            return count;
        }

        public static int PumpInputFields()
        {
            IUiProvider? provider = Provider;
            return provider != null ? PumpInputFields(provider) : 0;
        }

        private static int PumpInputFields(IUiProvider provider)
        {
            UiInputFields.SyncAll(provider);

            ValueChangedBuffer.Clear();
            int valueChangedCount = provider.PollInputFieldValueChanged(ValueChangedBuffer);
            for (int index = 0; index < ValueChangedBuffer.Count; index++)
            {
                UiInputFieldValueChangedEvent ev = ValueChangedBuffer[index];
                InputField? field = UiInputFields.Find(ev.ObjectId);
                field?.HandleNativeValueChanged(ev.Text);
            }

            EndEditBuffer.Clear();
            int endEditCount = provider.PollInputFieldEndEdit(EndEditBuffer);
            for (int index = 0; index < EndEditBuffer.Count; index++)
            {
                UiInputFieldEndEditEvent ev = EndEditBuffer[index];
                InputField? field = UiInputFields.Find(ev.ObjectId);
                field?.HandleNativeEndEdit(ev.Text, ev.Canceled);
            }

            return Math.Max(0, valueChangedCount) + Math.Max(0, endEditCount);
        }

        private static int PumpSliders(IUiProvider provider)
        {
            UiSliders.SyncAll(provider);

            SliderValueChangedBuffer.Clear();
            int count = provider.PollSliderValueChanged(SliderValueChangedBuffer);
            for (int index = 0; index < SliderValueChangedBuffer.Count; index++)
            {
                UiSliderValueChangedEvent ev = SliderValueChangedBuffer[index];
                Slider? slider = UiSliders.Find(ev.ObjectId);
                slider?.HandleNativeValueChanged(ev.Value);
            }

            return Math.Max(0, count);
        }

        private static int PumpToggles(IUiProvider provider)
        {
            UiToggles.SyncAll(provider);

            ToggleValueChangedBuffer.Clear();
            int count = provider.PollToggleValueChanged(ToggleValueChangedBuffer);
            for (int index = 0; index < ToggleValueChangedBuffer.Count; index++)
            {
                UiToggleValueChangedEvent ev = ToggleValueChangedBuffer[index];
                Toggle? toggle = UiToggles.Find(ev.ObjectId);
                toggle?.HandleNativeValueChanged(ev.IsOn);
            }

            return Math.Max(0, count);
        }

        private static int PumpScrollRects(IUiProvider provider)
        {
            UiScrollRects.SyncAll(provider);
            return UiScrollRects.SyncNativePositions(provider);
        }

        private static void DispatchClick(ulong objectId)
        {
            Button? button = UiButtons.Find(objectId);
            if (button == null)
            {
                return;
            }

            GameObject? owner = button.Owner;
            if (owner == null || owner.IsDestroyed)
            {
                return;
            }

            owner.SendMessage("OnClick", SendMessageOptions.DontRequireReceiver);
        }
    }
}
