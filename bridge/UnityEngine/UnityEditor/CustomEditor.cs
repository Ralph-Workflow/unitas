using System;
using System.Collections.Generic;
using UnityEngine;

namespace UnityEditor
{
    /// <summary>
    /// Marks the editor that draws the inspector of a type. The editor that
    /// carries the attribute overrides <see cref="Editor.OnInspectorGUI"/>.
    /// </summary>
    [AttributeUsage(AttributeTargets.Class, Inherited = false)]
    public sealed class CustomEditor : Attribute
    {
        public CustomEditor(Type inspectedType)
        {
            if (inspectedType == null)
            {
                throw new ArgumentNullException(nameof(inspectedType));
            }

            this.inspectedType = inspectedType;
        }

        /// <summary>The type the editor draws the inspector of.</summary>
        public Type inspectedType { get; }
    }

    /// <summary>
    /// The editor that draws the inspector of an object. The editor the shell
    /// draws is the one registered for the type of the object.
    /// </summary>
    public class Editor
    {
        private static readonly object s_gate = new object();
        private static readonly List<EditorRegistration> s_registrations = new List<EditorRegistration>();

        public Editor(UnityEngine.Object target)
        {
            this.target = target;
        }

        /// <summary>The object the editor draws.</summary>
        public UnityEngine.Object target { get; }

        /// <summary>The types the editor has an inspector for.</summary>
        public static IReadOnlyList<Type> InspectedTypes
        {
            get
            {
                lock (s_gate)
                {
                    List<Type> types = new List<Type>();
                    for (int index = 0; index < s_registrations.Count; index++)
                    {
                        types.Add(s_registrations[index].InspectedType);
                    }

                    return types;
                }
            }
        }

        /// <summary>
        /// Registers the editor that draws the inspector of the inspected type.
        /// The factory builds the editor for the object it draws.
        /// </summary>
        public static void RegisterCustomEditor(Type inspectedType, Func<UnityEngine.Object, Editor> factory)
        {
            if (inspectedType == null)
            {
                throw new ArgumentNullException(nameof(inspectedType));
            }

            if (factory == null)
            {
                throw new ArgumentNullException(nameof(factory));
            }

            lock (s_gate)
            {
                s_registrations.Add(new EditorRegistration(inspectedType, factory));
            }
        }

        /// <summary>
        /// Creates the editor that draws the inspector of the target, or null
        /// when no editor is registered for the type of the target.
        /// </summary>
        public static Editor? CreateEditor(UnityEngine.Object target)
        {
            if (target == null)
            {
                return null;
            }

            lock (s_gate)
            {
                for (int index = 0; index < s_registrations.Count; index++)
                {
                    EditorRegistration registration = s_registrations[index];
                    if (registration.InspectedType.IsInstanceOfType(target))
                    {
                        return registration.Factory(target);
                    }
                }
            }

            return null;
        }

        /// <summary>Draws the content of the inspector.</summary>
        public virtual void OnInspectorGUI()
        {
        }

        private sealed class EditorRegistration
        {
            public EditorRegistration(Type inspectedType, Func<UnityEngine.Object, Editor> factory)
            {
                InspectedType = inspectedType;
                Factory = factory;
            }

            public Type InspectedType { get; }

            public Func<UnityEngine.Object, Editor> Factory { get; }
        }
    }
}
