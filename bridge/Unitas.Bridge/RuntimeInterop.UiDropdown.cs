using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine.UI;

namespace Unitas.Bridge
{
    internal sealed partial class RuntimeUiProvider
    {
        public int SetDropdownOptions(ulong objectId, string[] options)
        {
            byte[] utf8 = Encoding.UTF8.GetBytes(
                string.Join("\0", options ?? Array.Empty<string>()));
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(
                _runtimeHandle,
                (ulong)Math.Max(utf8.Length, 1));
            if (buffer == IntPtr.Zero)
            {
                return -1;
            }

            if (utf8.Length > 0)
            {
                Marshal.Copy(utf8, 0, buffer, utf8.Length);
            }

            return RuntimeInterop.unitas_runtime_ui_dropdown_set_options(
                _runtimeHandle,
                objectId,
                (ulong)buffer.ToInt64(),
                (ulong)utf8.Length);
        }

        public int SetDropdownValue(
            ulong objectId,
            int value,
            bool notify)
        {
            return RuntimeInterop.unitas_runtime_ui_dropdown_set_value(
                _runtimeHandle,
                objectId,
                value,
                notify ? 1U : 0U);
        }

        public int SetDropdownOpen(
            ulong objectId,
            bool open)
        {
            return RuntimeInterop.unitas_runtime_ui_dropdown_set_open(
                _runtimeHandle,
                objectId,
                open ? 1U : 0U);
        }

        public int PollDropdownValueChanged(List<UiDropdownValueChangedEvent> events)
        {
            if (events == null)
            {
                return 0;
            }

            int count = RuntimeInterop.unitas_runtime_ui_dropdown_take_value_changed(_runtimeHandle);
            if (count <= 0)
            {
                return 0;
            }

            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtimeHandle, 1UL);
            if (buffer == IntPtr.Zero)
            {
                return 0;
            }

            int offset = 0;
            for (int index = 0; index < count; index++)
            {
                ulong entityId = (ulong)Marshal.ReadInt64(buffer, offset);
                offset += 8;
                int value = Marshal.ReadInt32(buffer, offset);
                offset += 4;
                events.Add(new UiDropdownValueChangedEvent(entityId, value));
            }

            return count;
        }
    }
}
