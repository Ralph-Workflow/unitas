using System;
using System.Runtime.InteropServices;
using System.Text;
using Unitas.Bridge;
using Unitas.Bridge.Scripting;
using UnityEngine;

namespace Unitas.PlayerHost.Web
{
    /// <summary>
    /// Creates the native entities, scripts and bodies a packaged script asks the engine
    /// for while it runs in the browser.
    /// </summary>
    public sealed class WebRuntimeObjectHost : IRuntimeObjectProvider
    {
        private readonly ulong _runtime;
        private MonoBehaviour? _lastCreatedScript;
        private Func<ulong, ulong, ulong, MonoBehaviour?>? _scriptCreator;

        public WebRuntimeObjectHost(ulong runtime)
        {
            _runtime = runtime;
        }

        /// <summary>
        /// The factory that creates the managed script of a native script entity.
        /// </summary>
        public void SetScriptCreator(Func<ulong, ulong, ulong, MonoBehaviour?> scriptCreator)
        {
            _scriptCreator = scriptCreator;
        }

        public ulong CreateRuntimeObject(string name)
        {
            if (_runtime == 0UL)
            {
                return 0UL;
            }
            string effectiveName = string.IsNullOrEmpty(name) ? "GameObject" : name;
            byte[] utf8Bytes = Encoding.UTF8.GetBytes(effectiveName);
            IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(_runtime, (ulong)utf8Bytes.Length);
            if (buffer == IntPtr.Zero)
            {
                return 0UL;
            }
            if (utf8Bytes.Length > 0)
            {
                Marshal.Copy(utf8Bytes, 0, buffer, utf8Bytes.Length);
            }
            return RuntimeInterop.unitas_runtime_object_create(
                _runtime,
                (ulong)buffer.ToInt64(),
                (ulong)utf8Bytes.Length);
        }

        public Component? CreateRuntimeScript(ulong entity, Type scriptType)
        {
            if (_runtime == 0UL || entity == 0UL || scriptType == null || _scriptCreator == null)
            {
                return null;
            }
            if (!ScriptGlueRegistry.TryGetOrRegisterGuidForType(scriptType, out ulong guidHi, out ulong guidLo))
            {
                return null;
            }
            _lastCreatedScript = null;
            int status = RuntimeInterop.unitas_runtime_object_attach_script(_runtime, entity, guidHi, guidLo);
            if (status != 0)
            {
                return null;
            }
            Component? created = _lastCreatedScript;
            _lastCreatedScript = null;
            return created;
        }

        public bool SetRuntimeTransform(ulong entity, Vector3 position, Quaternion rotation, Vector3 scale)
        {
            if (_runtime == 0UL || entity == 0UL)
            {
                return false;
            }
            return RuntimeInterop.unitas_runtime_object_set_transform(
                _runtime,
                entity,
                position.x, position.y, position.z,
                rotation.x, rotation.y, rotation.z, rotation.w,
                scale.x, scale.y, scale.z) == 0;
        }

        public bool SetRuntimeParent(ulong child, ulong parent)
        {
            if (_runtime == 0UL || child == 0UL)
            {
                return false;
            }
            return RuntimeInterop.unitas_runtime_object_set_parent(_runtime, child, parent) == 0;
        }

        public ulong GetRuntimeParent(ulong child)
        {
            if (_runtime == 0UL || child == 0UL)
            {
                return 0UL;
            }
            return RuntimeInterop.unitas_runtime_object_parent(_runtime, child);
        }

        public bool CreateRuntimeBody(
            ulong entity,
            RuntimeColliderShape shape,
            float radius,
            Vector3 halfExtents,
            float height,
            bool isTrigger)
        {
            if (_runtime == 0UL || entity == 0UL)
            {
                return false;
            }
            return RuntimeInterop.unitas_runtime_object_create_body(
                _runtime,
                entity,
                (uint)shape,
                radius,
                halfExtents.x, halfExtents.y, halfExtents.z,
                height,
                isTrigger ? 1U : 0U) == 0;
        }

        public bool DestroyRuntimeObject(ulong entity)
        {
            if (_runtime == 0UL || entity == 0UL)
            {
                return false;
            }
            unitas_runtime_bind_destroy_channel(_runtime);
            return unitas_runtime_mark_destroyed(_runtime, entity) == 0;
        }

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_bind_destroy_channel(ulong runtime);

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_mark_destroyed(ulong runtime, ulong entity);
    }
}
