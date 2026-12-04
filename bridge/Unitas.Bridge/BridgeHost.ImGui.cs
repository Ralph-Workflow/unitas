using System;
using System.Collections.Generic;
using System.Reflection;
using UnityEngine;

namespace Unitas.Bridge
{
    public sealed partial class BridgeHost
    {
        /// The OnGUI method a script type declares, if it declares one. The
        /// script type belongs to the project assembly, so the lookup is
        /// reflective.
        private static readonly Dictionary<Type, MethodInfo?> ImguiMethods = new Dictionary<Type, MethodInfo?>();

        private RuntimeImguiProvider? _imguiProvider;
        private int _imguiFrame = -1;

        /// The provider the immediate-mode GUI draws through.
        private RuntimeImguiProvider ImguiProvider => _imguiProvider ??= new RuntimeImguiProvider(_runtimeHandle);

        /// Runs the immediate-mode GUI of the frame: the OnGUI code of the
        /// scripts that declare it. The call runs once per frame, before the
        /// scripts read the input, so a control that takes the event keeps
        /// the input system from seeing it.
        internal void DispatchImgui()
        {
            if (_isDisposed || _runtimeHandle == 0)
            {
                return;
            }

            int frame = UnityEngine.Time.frameCount;
            if (frame == _imguiFrame)
            {
                return;
            }
            _imguiFrame = frame;

            List<MonoBehaviour> scripts = CollectImguiScripts();
            if (scripts.Count == 0)
            {
                return;
            }

            UnityEngine.Imgui.RunFrame(runScript =>
            {
                for (int index = 0; index < scripts.Count; index++)
                {
                    MonoBehaviour script = scripts[index];
                    runScript(() => InvokeOnGui(script));
                }
            });
        }

        /// The scripts that run their OnGUI code this frame.
        private List<MonoBehaviour> CollectImguiScripts()
        {
            List<MonoBehaviour> scripts = new List<MonoBehaviour>();
            List<ulong> handles = new List<ulong>(_scripts.Keys);
            handles.Sort();
            for (int index = 0; index < handles.Count; index++)
            {
                if (_scripts.TryGetValue(handles[index], out MonoBehaviour? script)
                    && IsEligible(script)
                    && FindOnGuiMethod(script.GetType()) != null)
                {
                    scripts.Add(script!);
                }
            }
            return scripts;
        }

        /// The OnGUI method the script declares, if it declares one.
        private static MethodInfo? FindOnGuiMethod(Type scriptType)
        {
            if (ImguiMethods.TryGetValue(scriptType, out MethodInfo? cached))
            {
                return cached;
            }

            MethodInfo? method = scriptType.GetMethod(
                "OnGUI",
                BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic,
                null,
                Type.EmptyTypes,
                null);
            ImguiMethods[scriptType] = method;
            return method;
        }

        /// Runs the OnGUI code of one script.
        private void InvokeOnGui(MonoBehaviour script)
        {
            MethodInfo? method = FindOnGuiMethod(script.GetType());
            if (method == null)
            {
                return;
            }

            GUIUtility.CurrentScriptName = script.GetType().Name;
            InvokeWithOrigin(script, () =>
            {
                method.Invoke(script, null);
            });
        }
    }
}
