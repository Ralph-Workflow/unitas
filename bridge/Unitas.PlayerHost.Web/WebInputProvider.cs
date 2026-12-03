using System;
using System.Runtime.InteropServices;
using System.Text;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.PlayerHost.Web
{
    public sealed class WebInputProvider : IInputProvider
    {
        private const uint InputStateDown = 1;
        private const uint InputStatePressed = 2;
        private const uint InputStateReleased = 4;

        private readonly ulong _runtimeHandle;

        public WebInputProvider(ulong runtimeHandle)
        {
            _runtimeHandle = runtimeHandle;
        }

        public bool GetKey(KeyCode key)
        {
            return (RuntimeInterop.unitas_runtime_input_key_state(_runtimeHandle, (uint)key) & InputStateDown) != 0;
        }

        public bool GetKeyDown(KeyCode key)
        {
            return (RuntimeInterop.unitas_runtime_input_key_state(_runtimeHandle, (uint)key) & InputStatePressed) != 0;
        }

        public bool GetKeyUp(KeyCode key)
        {
            return (RuntimeInterop.unitas_runtime_input_key_state(_runtimeHandle, (uint)key) & InputStateReleased) != 0;
        }

        public bool GetMouseButton(int button)
        {
            return button >= 0 && (RuntimeInterop.unitas_runtime_input_mouse_state(_runtimeHandle, (uint)button) & InputStateDown) != 0;
        }

        public bool GetMouseButtonDown(int button)
        {
            return button >= 0 && (RuntimeInterop.unitas_runtime_input_mouse_state(_runtimeHandle, (uint)button) & InputStatePressed) != 0;
        }

        public bool GetMouseButtonUp(int button)
        {
            return button >= 0 && (RuntimeInterop.unitas_runtime_input_mouse_state(_runtimeHandle, (uint)button) & InputStateReleased) != 0;
        }

        public Vector3 GetMousePosition()
        {
            return ReadPointerVector(0, 8);
        }

        public Vector3 GetMousePositionDelta()
        {
            return ReadPointerVector(16, 24);
        }

        public Vector3 GetMouseScrollDelta()
        {
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 16);
            if (buffer == IntPtr.Zero || RuntimeInterop.unitas_runtime_input_scroll_state(_runtimeHandle, buffer) != 0)
            {
                return Vector3.zero;
            }

            byte[] bytes = new byte[16];
            Marshal.Copy(buffer, bytes, 0, 16);
            float sx = (float)BitConverter.ToDouble(bytes, 0);
            float sy = (float)BitConverter.ToDouble(bytes, 8);
            return new Vector3(sx, sy, 0f);
        }

        public bool TryGetAxis(string axisName, out float value)
        {
            return TryReadAxis(axisName, RuntimeInterop.unitas_runtime_input_axis, out value);
        }

        public bool TryGetAxisRaw(string axisName, out float value)
        {
            return TryReadAxis(axisName, RuntimeInterop.unitas_runtime_input_axis_raw, out value);
        }

        public bool TryGetInjectedAxis(string axisName, out float value)
        {
            return TryReadAxis(axisName, RuntimeInterop.unitas_runtime_input_injected_axis, out value);
        }

        public bool TryGetButton(string buttonName, out bool value)
        {
            return TryQueryButtonState(buttonName, InputStateDown, out value);
        }

        public bool TryGetButtonDown(string buttonName, out bool value)
        {
            return TryQueryButtonState(buttonName, InputStatePressed, out value);
        }

        public bool TryGetButtonUp(string buttonName, out bool value)
        {
            return TryQueryButtonState(buttonName, InputStateReleased, out value);
        }

        public bool IsGamepadConnected()
        {
            return unitas_runtime_input_gamepad_connected(_runtimeHandle) != 0;
        }

        public bool GetGamepadButton(uint button)
        {
            return (unitas_runtime_input_gamepad_button_state(_runtimeHandle, button) & InputStateDown) != 0;
        }

        public bool GetGamepadButtonDown(uint button)
        {
            return (unitas_runtime_input_gamepad_button_state(_runtimeHandle, button) & InputStatePressed) != 0;
        }

        public bool GetGamepadButtonUp(uint button)
        {
            return (unitas_runtime_input_gamepad_button_state(_runtimeHandle, button) & InputStateReleased) != 0;
        }

        public float GetGamepadAxis(uint axis)
        {
            return (float)unitas_runtime_input_gamepad_axis(_runtimeHandle, axis);
        }

        // The gamepad exports are internal to Unitas.Bridge, so the web host declares its own P/Invokes.
        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern uint unitas_runtime_input_gamepad_connected(ulong handle);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern uint unitas_runtime_input_gamepad_button_state(ulong handle, uint button);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern double unitas_runtime_input_gamepad_axis(ulong handle, uint axis);

        private Vector3 ReadPointerVector(int xOffset, int yOffset)
        {
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 32);
            if (buffer == IntPtr.Zero || RuntimeInterop.unitas_runtime_input_pointer(_runtimeHandle, buffer) != 0)
            {
                return Vector3.zero;
            }

            byte[] bytes = new byte[32];
            Marshal.Copy(buffer, bytes, 0, 32);
            float x = (float)BitConverter.ToDouble(bytes, xOffset);
            float y = (float)BitConverter.ToDouble(bytes, yOffset);
            return new Vector3(x, y, 0f);
        }

        private bool TryReadAxis(string axisName, Func<ulong, IntPtr, ulong, double> reader, out float value)
        {
            value = 0f;
            if (!TryWriteStringToPathBuffer(axisName, out IntPtr buffer, out ulong length))
            {
                return false;
            }

            double result = reader(_runtimeHandle, buffer, length);
            if (RuntimeInterop.unitas_runtime_error_message(_runtimeHandle) != IntPtr.Zero)
            {
                return false;
            }

            value = (float)result;
            return true;
        }

        private bool TryQueryButtonState(string buttonName, uint stateMask, out bool value)
        {
            value = false;
            if (!TryWriteStringToPathBuffer(buttonName, out IntPtr buffer, out ulong length))
            {
                return false;
            }

            int mask = RuntimeInterop.unitas_runtime_input_button_state(_runtimeHandle, buffer, length);
            if (mask < 0)
            {
                return false;
            }

            value = ((uint)mask & stateMask) != 0;
            return true;
        }

        private bool TryWriteStringToPathBuffer(string text, out IntPtr buffer, out ulong length)
        {
            buffer = IntPtr.Zero;
            length = 0;
            if (string.IsNullOrEmpty(text))
            {
                return false;
            }

            byte[] utf8Bytes = Encoding.UTF8.GetBytes(text);
            buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, (ulong)utf8Bytes.Length);
            if (buffer == IntPtr.Zero)
            {
                return false;
            }

            Marshal.Copy(utf8Bytes, 0, buffer, utf8Bytes.Length);
            length = (ulong)utf8Bytes.Length;
            return true;
        }
    }
}
