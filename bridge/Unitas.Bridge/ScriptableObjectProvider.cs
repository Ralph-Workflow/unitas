using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine;

namespace Unitas.Bridge
{
    /// <summary>
    /// Creates and destroys the ScriptableObject instances the native runtime
    /// world holds, marshalling the instance name through the runtime's own
    /// scriptable-object name buffer, and loads the ScriptableObject assets a
    /// project holds.
    /// </summary>
    public sealed class ScriptableObjectProvider : IScriptableObjectProvider
    {
        private static readonly HashSet<string> UnityFieldKeys = new HashSet<string>(StringComparer.Ordinal)
        {
            "m_ObjectHideFlags",
            "m_CorrespondingSourceObject",
            "m_PrefabInstance",
            "m_PrefabAsset",
            "m_GameObject",
            "m_Enabled",
            "m_EditorHideFlags",
            "m_Script",
            "m_Name",
            "m_EditorClassIdentifier",
            "m_AssetBundleName",
            "m_AssetBundleVariant",
        };

        private readonly ulong _runtimeHandle;
        private readonly Dictionary<string, Type> _scriptTypes = new Dictionary<string, Type>(StringComparer.OrdinalIgnoreCase);

        public ScriptableObjectProvider(ulong runtimeHandle)
        {
            _runtimeHandle = runtimeHandle;
        }

        public ulong CreateInstance(string name)
        {
            ArgumentNullException.ThrowIfNull(name);

            if (_runtimeHandle == 0UL)
            {
                return 0UL;
            }

            byte[] utf8 = Encoding.UTF8.GetBytes(name);
            IntPtr buffer = RuntimeInterop.unitas_runtime_scriptable_object_name_buffer(
                _runtimeHandle,
                (ulong)utf8.Length);
            if (buffer == IntPtr.Zero)
            {
                return 0UL;
            }

            Marshal.Copy(utf8, 0, buffer, utf8.Length);
            return RuntimeInterop.unitas_runtime_scriptable_object_create(
                _runtimeHandle,
                (ulong)buffer.ToInt64(),
                (ulong)utf8.Length);
        }

        public void DestroyInstance(ulong instance)
        {
            if (_runtimeHandle == 0UL || instance == 0UL)
            {
                return;
            }

            RuntimeInterop.unitas_runtime_scriptable_object_destroy(_runtimeHandle, instance);
        }

        public bool IsAlive(ulong instance)
        {
            if (_runtimeHandle == 0UL || instance == 0UL)
            {
                return false;
            }

            return RuntimeInterop.unitas_runtime_scriptable_object_is_alive(_runtimeHandle, instance) == 1;
        }

        /// <summary>
        /// Binds the guid of a script to the ScriptableObject type the script
        /// defines, so an asset that names the script loads as an instance of
        /// that type.
        /// </summary>
        public void RegisterScriptType(string scriptGuidHex, Type scriptType)
        {
            ArgumentNullException.ThrowIfNull(scriptGuidHex);
            ArgumentNullException.ThrowIfNull(scriptType);

            if (scriptGuidHex.Length == 0)
            {
                throw new ArgumentException("The script guid must name a script.", nameof(scriptGuidHex));
            }

            if (!typeof(ScriptableObject).IsAssignableFrom(scriptType) || scriptType.IsAbstract)
            {
                throw new ArgumentException(
                    "The script type must derive from UnityEngine.ScriptableObject.",
                    nameof(scriptType));
            }

            _scriptTypes[scriptGuidHex] = scriptType;
        }

        /// <summary>
        /// Loads a ScriptableObject asset file into an instance of the script
        /// type the asset names. The instance holds the values the asset
        /// authors, and its OnValidate, Awake and OnEnable callbacks have run.
        /// </summary>
        public bool TryLoadAsset(string assetPath, out ScriptableObject? asset, out string? error)
        {
            asset = null;
            error = null;

            if (string.IsNullOrEmpty(assetPath))
            {
                error = "the asset path is empty";
                return false;
            }

            if (!File.Exists(assetPath))
            {
                error = "the asset '" + assetPath + "' does not exist";
                return false;
            }

            string[] lines;
            try
            {
                lines = File.ReadAllLines(assetPath);
            }
            catch (IOException exception)
            {
                error = "the asset '" + assetPath + "' cannot be read: " + exception.Message;
                return false;
            }

            AssetDocument document = AssetDocument.Parse(lines);
            string guid = ReadAssetGuid(assetPath);
            string label = "'" + assetPath + "'";
            if (guid.Length > 0)
            {
                label += " (guid " + guid + ")";
            }

            if (document.ScriptGuid.Length == 0)
            {
                error = "the asset " + label + " names no script, so no script type can be matched";
                return false;
            }

            if (!_scriptTypes.TryGetValue(document.ScriptGuid, out Type? scriptType))
            {
                error = "the asset " + label + " names the script " + document.ScriptGuid
                    + ", which no script type is bound to";
                return false;
            }

            List<string> failures = new List<string>();
            ScriptableObject instance = ScriptableObject.CreateInstance(scriptType, loaded =>
            {
                if (document.Name.Length > 0)
                {
                    loaded.name = document.Name;
                }

                foreach (AssetField field in document.Fields)
                {
                    if (!TryApplyField(loaded, field, out string? failure))
                    {
                        failures.Add(failure ?? ("the field '" + field.Name + "' cannot be applied"));
                    }
                }
            });

            if (failures.Count > 0)
            {
                ScriptableObject.Destroy(instance);
                error = "the asset " + label + " names a field the script type cannot take: "
                    + string.Join("; ", failures);
                return false;
            }

            asset = instance;
            return true;
        }

        /// <summary>
        /// Applies one field of the asset to the instance. A field the script
        /// type does not declare is left alone, the way Unity leaves it.
        /// </summary>
        private static bool TryApplyField(ScriptableObject instance, AssetField field, out string? failure)
        {
            failure = null;

            FieldInfo? target = instance.GetType().GetField(
                field.Name,
                BindingFlags.Public | BindingFlags.Instance);
            if (target == null)
            {
                return true;
            }

            if (field.IsNested)
            {
                failure = "the field '" + field.Name + "' holds a nested value the loader does not know";
                return false;
            }

            if (!TryConvert(field.Value, target.FieldType, out object? converted, out string? detail))
            {
                failure = "the field '" + field.Name + "' holds a value the script type cannot take: " + detail;
                return false;
            }

            target.SetValue(instance, converted);
            return true;
        }

        /// <summary>
        /// Reads one value of the asset as the type of the field it fills.
        /// </summary>
        private static bool TryConvert(AssetValue value, Type target, out object? converted, out string? detail)
        {
            converted = null;
            detail = null;

            if (target == typeof(string))
            {
                if (value is not AssetScalar scalar)
                {
                    detail = "the value is not a text";
                    return false;
                }

                converted = scalar.Text;
                return true;
            }

            if (target.IsEnum)
            {
                if (value is not AssetScalar entry
                    || !int.TryParse(entry.Text, NumberStyles.Integer, CultureInfo.InvariantCulture, out int number))
                {
                    detail = "the value is not the number of an enum entry";
                    return false;
                }

                converted = Enum.ToObject(target, number);
                return true;
            }

            if (target == typeof(int) || target == typeof(uint) || target == typeof(long)
                || target == typeof(ulong) || target == typeof(short) || target == typeof(ushort)
                || target == typeof(byte) || target == typeof(sbyte))
            {
                if (value is not AssetScalar whole
                    || !long.TryParse(whole.Text, NumberStyles.Integer, CultureInfo.InvariantCulture, out long number))
                {
                    detail = "the value is not a whole number";
                    return false;
                }

                converted = Convert.ChangeType(number, target, CultureInfo.InvariantCulture);
                return true;
            }

            if (target == typeof(float) || target == typeof(double) || target == typeof(decimal))
            {
                if (value is not AssetScalar real
                    || !double.TryParse(real.Text, NumberStyles.Float, CultureInfo.InvariantCulture, out double number))
                {
                    detail = "the value is not a number";
                    return false;
                }

                converted = Convert.ChangeType(number, target, CultureInfo.InvariantCulture);
                return true;
            }

            if (target == typeof(bool))
            {
                if (value is not AssetScalar flag)
                {
                    detail = "the value is not a flag";
                    return false;
                }

                switch (flag.Text)
                {
                    case "1":
                    case "true":
                    case "True":
                    case "TRUE":
                        converted = true;
                        return true;
                    case "0":
                    case "false":
                    case "False":
                    case "FALSE":
                        converted = false;
                        return true;
                    default:
                        detail = "the value is not a flag";
                        return false;
                }
            }

            if (target == typeof(Vector2))
            {
                if (!TryReadMember(value, "x", out double x, out detail))
                {
                    return false;
                }

                if (!TryReadMember(value, "y", out double y, out detail))
                {
                    return false;
                }

                converted = new Vector2((float)x, (float)y);
                return true;
            }

            if (target == typeof(Vector3))
            {
                if (!TryReadMember(value, "x", out double x, out detail))
                {
                    return false;
                }

                if (!TryReadMember(value, "y", out double y, out detail))
                {
                    return false;
                }

                if (!TryReadMember(value, "z", out double z, out detail))
                {
                    return false;
                }

                converted = new Vector3((float)x, (float)y, (float)z);
                return true;
            }

            if (target == typeof(Color))
            {
                if (!TryReadMember(value, "r", out double r, out detail))
                {
                    return false;
                }

                if (!TryReadMember(value, "g", out double g, out detail))
                {
                    return false;
                }

                if (!TryReadMember(value, "b", out double b, out detail))
                {
                    return false;
                }

                if (!TryReadMember(value, "a", out double a, out detail))
                {
                    return false;
                }

                converted = new Color((float)r, (float)g, (float)b, (float)a);
                return true;
            }

            if (target.IsGenericType && target.GetGenericTypeDefinition() == typeof(List<>))
            {
                if (value is not AssetSequence sequence)
                {
                    detail = "the value is not a list";
                    return false;
                }

                Type elementType = target.GetGenericArguments()[0];
                object list = Activator.CreateInstance(target)!;
                MethodInfo addMethod = target.GetMethod("Add", new[] { elementType })!;
                foreach (AssetValue item in sequence.Items)
                {
                    if (!TryConvert(item, elementType, out object? element, out detail))
                    {
                        return false;
                    }

                    addMethod.Invoke(list, new[] { element });
                }

                converted = list;
                return true;
            }

            detail = "the script type takes no value of this shape";
            return false;
        }

        /// <summary>
        /// Reads one member of an inline value, such as the x of a vector.
        /// </summary>
        private static bool TryReadMember(AssetValue value, string name, out double number, out string? detail)
        {
            number = 0;
            detail = null;

            if (value is not AssetMapping mapping || !mapping.Members.TryGetValue(name, out string? text))
            {
                detail = "the value holds no '" + name + "'";
                return false;
            }

            if (!double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out number))
            {
                detail = "the '" + name + "' of the value is not a number";
                return false;
            }

            return true;
        }

        /// <summary>
        /// Reads the guid of the asset file from the meta file that sits next
        /// to it.
        /// </summary>
        private static string ReadAssetGuid(string assetPath)
        {
            string metaPath = assetPath + ".meta";
            if (!File.Exists(metaPath))
            {
                return string.Empty;
            }

            try
            {
                foreach (string line in File.ReadAllLines(metaPath))
                {
                    string trimmed = line.Trim();
                    if (trimmed.StartsWith("guid:", StringComparison.Ordinal))
                    {
                        return trimmed.Substring(5).Trim();
                    }
                }
            }
            catch (IOException)
            {
            }

            return string.Empty;
        }

        /// <summary>
        /// The number of leading blanks a line of the asset carries.
        /// </summary>
        private static int MeasureIndent(string rawLine)
        {
            int indent = 0;
            while (indent < rawLine.Length && (rawLine[indent] == ' ' || rawLine[indent] == '\t'))
            {
                indent++;
            }

            return indent;
        }

        /// <summary>
        /// One value of the asset.
        /// </summary>
        private abstract class AssetValue
        {
        }

        /// <summary>
        /// A value the asset writes as text.
        /// </summary>
        private sealed class AssetScalar : AssetValue
        {
            public string Text { get; set; } = string.Empty;
        }

        /// <summary>
        /// A value the asset writes as an inline mapping, such as a vector.
        /// </summary>
        private sealed class AssetMapping : AssetValue
        {
            public Dictionary<string, string> Members { get; } = new Dictionary<string, string>(StringComparer.Ordinal);
        }

        /// <summary>
        /// A value the asset writes as a list.
        /// </summary>
        private sealed class AssetSequence : AssetValue
        {
            public List<AssetValue> Items { get; } = new List<AssetValue>();
        }

        /// <summary>
        /// One field the asset authors.
        /// </summary>
        private sealed class AssetField
        {
            public string Name { get; set; } = string.Empty;

            public AssetValue Value { get; set; } = new AssetScalar();

            public bool IsNested { get; set; }

            public bool IsEmpty { get; set; }
        }

        /// <summary>
        /// The ScriptableObject asset the file holds.
        /// </summary>
        private sealed class AssetDocument
        {
            public string ScriptGuid { get; set; } = string.Empty;

            public string Name { get; set; } = string.Empty;

            public List<AssetField> Fields { get; } = new List<AssetField>();

            /// <summary>
            /// Reads the fields of the asset out of the lines of the file.
            /// </summary>
            public static AssetDocument Parse(string[] lines)
            {
                AssetDocument document = new AssetDocument();
                bool inBody = false;
                int bodyIndent = -1;
                AssetField? current = null;

                foreach (string raw in lines)
                {
                    string trimmed = raw.Trim();
                    if (trimmed.Length == 0)
                    {
                        continue;
                    }

                    if (trimmed.StartsWith("---", StringComparison.Ordinal))
                    {
                        inBody = false;
                        bodyIndent = -1;
                        current = null;
                        continue;
                    }

                    if (!inBody)
                    {
                        if (trimmed == "MonoBehaviour:" || trimmed == "ScriptableObject:")
                        {
                            inBody = true;
                        }

                        continue;
                    }

                    int indent = MeasureIndent(raw);
                    if (bodyIndent < 0)
                    {
                        if (indent <= 0)
                        {
                            inBody = false;
                            continue;
                        }

                        bodyIndent = indent;
                    }
                    else if (indent < bodyIndent)
                    {
                        inBody = false;
                        current = null;
                        continue;
                    }
                    else if (indent > bodyIndent)
                    {
                        if (current != null)
                        {
                            current.IsNested = true;
                        }

                        continue;
                    }

                    if (trimmed.StartsWith("- ", StringComparison.Ordinal) || trimmed == "-")
                    {
                        if (current != null)
                        {
                            if (current.IsEmpty)
                            {
                                current.Value = new AssetSequence();
                                current.IsEmpty = false;
                            }

                            if (current.Value is AssetSequence sequence)
                            {
                                sequence.Items.Add(ParseValue(Unquote(trimmed.Substring(1).Trim())));
                            }
                        }

                        continue;
                    }

                    int colon = trimmed.IndexOf(':', StringComparison.Ordinal);
                    if (colon <= 0)
                    {
                        continue;
                    }

                    string key = trimmed.Substring(0, colon).Trim();
                    string rest = trimmed.Substring(colon + 1).Trim();
                    if (key == "m_Script")
                    {
                        document.ScriptGuid = ReadGuid(rest);
                        continue;
                    }

                    if (key == "m_Name")
                    {
                        document.Name = Unquote(rest);
                        continue;
                    }

                    if (UnityFieldKeys.Contains(key))
                    {
                        continue;
                    }

                    AssetField field = new AssetField
                    {
                        Name = key,
                        Value = ParseValue(rest),
                        IsEmpty = rest.Length == 0,
                    };
                    document.Fields.Add(field);
                    current = field;
                }

                return document;
            }

            /// <summary>
            /// Reads one value the asset writes.
            /// </summary>
            private static AssetValue ParseValue(string text)
            {
                if (text.StartsWith('{') && text.EndsWith('}'))
                {
                    AssetMapping mapping = new AssetMapping();
                    string inner = text.Substring(1, text.Length - 2);
                    foreach (string part in inner.Split(','))
                    {
                        int colon = part.IndexOf(':', StringComparison.Ordinal);
                        if (colon <= 0)
                        {
                            continue;
                        }

                        string key = part.Substring(0, colon).Trim();
                        string value = Unquote(part.Substring(colon + 1).Trim());
                        if (key.Length > 0)
                        {
                            mapping.Members[key] = value;
                        }
                    }

                    return mapping;
                }

                if (text.StartsWith('[') && text.EndsWith(']'))
                {
                    AssetSequence sequence = new AssetSequence();
                    string inner = text.Substring(1, text.Length - 2).Trim();
                    if (inner.Length > 0)
                    {
                        foreach (string part in inner.Split(','))
                        {
                            sequence.Items.Add(new AssetScalar { Text = Unquote(part.Trim()) });
                        }
                    }

                    return sequence;
                }

                return new AssetScalar { Text = Unquote(text) };
            }

            /// <summary>
            /// Reads the guid a script reference names.
            /// </summary>
            private static string ReadGuid(string text)
            {
                int index = text.IndexOf("guid:", StringComparison.Ordinal);
                if (index < 0)
                {
                    return string.Empty;
                }

                string rest = text.Substring(index + 5).Trim();
                int end = rest.IndexOfAny(new[] { ',', '}', ' ' });
                if (end < 0)
                {
                    end = rest.Length;
                }

                return rest.Substring(0, end).Trim();
            }

            /// <summary>
            /// Reads the text of a value the asset quotes.
            /// </summary>
            private static string Unquote(string text)
            {
                if (text.Length >= 2 && (text[0] == '"' || text[0] == '\'') && text[text.Length - 1] == text[0])
                {
                    return text.Substring(1, text.Length - 2);
                }

                return text;
            }
        }
    }
}
