using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace Unitas.Scripting
{
    public sealed class ParsedDllImportCall
    {
        public ParsedDllImportCall(string libraryName, string methodName, string filePath, int line)
        {
            LibraryName = libraryName;
            MethodName = methodName;
            FilePath = filePath;
            Line = line;
        }

        public string LibraryName { get; }

        public string MethodName { get; }

        public string FilePath { get; }

        public int Line { get; }
    }

    public sealed class EditorCallableMethodBinding
    {
        public EditorCallableMethodBinding(string fullTypeName, string methodName, bool returnsVoid)
        {
            FullTypeName = fullTypeName ?? string.Empty;
            MethodName = methodName ?? string.Empty;
            ReturnsVoid = returnsVoid;
        }

        public string FullTypeName { get; }

        public string MethodName { get; }

        public bool ReturnsVoid { get; }
    }

    public static class ScriptAnalyzerAndGlueGenerator
    {
        private static readonly HashSet<string> ReservedMethodNames = new HashSet<string>(StringComparer.Ordinal)
        {
            "Main", "ToString", "Equals", "GetHashCode", "GetType", "MemberwiseClone", "Finalize"
        };

        public static List<ParsedDllImportCall> ScanDllImports(string sourceFilePath, HashSet<string> activeDefines)
        {
            List<ParsedDllImportCall> results = new List<ParsedDllImportCall>();
            if (!TryReadActiveSource(sourceFilePath, activeDefines, out string activeSource))
            {
                return results;
            }

            SourceFileModel model = SourceFileModel.Parse(activeSource, sourceFilePath);
            for (int i = 0; i < model.DllImports.Count; i++)
            {
                (string library, string method, int line) = model.DllImports[i];
                results.Add(new ParsedDllImportCall(library, method, sourceFilePath, line));
            }

            return results;
        }

        public static List<ScriptGuidBinding> DiscoverScriptBindingsForAssembly(
            string assemblyName,
            IReadOnlyList<string> sourceFiles,
            HashSet<string> activeDefines,
            Dictionary<string, string> pathToGuid)
        {
            List<ScriptGuidBinding> bindings = new List<ScriptGuidBinding>();
            Dictionary<string, SourceTypeModel> classMap =
                new Dictionary<string, SourceTypeModel>(StringComparer.Ordinal);

            for (int i = 0; i < sourceFiles.Count; i++)
            {
                string filePath = Path.GetFullPath(sourceFiles[i]);
                if (!TryReadActiveSource(filePath, activeDefines, out string activeSource))
                {
                    continue;
                }

                SourceFileModel model = SourceFileModel.Parse(activeSource, filePath);
                for (int t = 0; t < model.Types.Count; t++)
                {
                    SourceTypeModel type = model.Types[t];
                    if (type.IsAbstractOrStatic || type.IsStruct)
                    {
                        continue;
                    }

                    classMap[type.DottedName] = type;
                }
            }

            foreach (KeyValuePair<string, SourceTypeModel> kv in classMap)
            {
                SourceTypeModel type = kv.Value;
                string className = type.Name;
                string ns = type.NamespaceName;
                string filePath = type.FilePath;
                if (!InheritsFromMonoBehaviour(type.DottedName, classMap, new HashSet<string>(StringComparer.Ordinal)))
                {
                    continue;
                }

                if (!pathToGuid.TryGetValue(filePath, out string? guid) || string.IsNullOrEmpty(guid))
                {
                    guid = AssemblyDiscovery.TryReadGuidFromMetaFile(filePath + ".meta");
                }

                if (string.IsNullOrEmpty(guid) || !ProjectMetadataIndex.TrySplitGuid(guid, out ulong hi, out ulong lo))
                {
                    continue;
                }

                string expectedScriptName = Path.GetFileNameWithoutExtension(filePath);
                if (!string.Equals(expectedScriptName, className, StringComparison.Ordinal)
                    && (classMap.ContainsKey(expectedScriptName)
                        || ResolveTypeKey(expectedScriptName, classMap) != null))
                {
                    continue;
                }
                List<ScriptMethodSignature> methods = CollectHierarchyMethods(type.DottedName, classMap);
                List<ScriptSerializedField> fields = CollectHierarchyFields(type.DottedName, classMap);
                bindings.Add(new ScriptGuidBinding(
                    guid,
                    hi,
                    lo,
                    filePath,
                    className,
                    ns,
                    assemblyName,
                    methods,
                    fields,
                    type.DottedName,
                    CollectHierarchyAnimatorMethods(className, classMap)));
            }

            return bindings;
        }

        public static List<SerializableTypeBinding> DiscoverSerializableTypesForAssembly(
            string assemblyName,
            IReadOnlyList<string> sourceFiles,
            HashSet<string> activeDefines)
        {
            List<SerializableTypeBinding> results = new List<SerializableTypeBinding>();
            Dictionary<string, SourceTypeModel> classMap =
                new Dictionary<string, SourceTypeModel>(StringComparer.Ordinal);
            List<(string TypeName, string NamespaceName, bool IsValueType, SourceTypeModel Type)> candidates =
                new List<(string TypeName, string NamespaceName, bool IsValueType, SourceTypeModel Type)>();

            for (int i = 0; i < sourceFiles.Count; i++)
            {
                string filePath = Path.GetFullPath(sourceFiles[i]);
                if (!TryReadActiveSource(filePath, activeDefines, out string activeSource))
                {
                    continue;
                }

                SourceFileModel model = SourceFileModel.Parse(activeSource, filePath);
                for (int t = 0; t < model.Types.Count; t++)
                {
                    SourceTypeModel type = model.Types[t];
                    if (type.IsAbstractOrStatic
                        || string.Equals(type.Accessibility, "private", StringComparison.Ordinal)
                        || string.Equals(type.Accessibility, "protected", StringComparison.Ordinal))
                    {
                        continue;
                    }

                    if (!type.IsStruct)
                    {
                        classMap[type.DottedName] = type;
                    }

                    if (type.HasSerializableAttribute || string.Equals(type.Accessibility, "public", StringComparison.Ordinal))
                    {
                        candidates.Add((type.Name, type.NamespaceName, type.IsStruct, type));
                    }
                }
            }

            HashSet<(string DottedName, string NamespaceName)> emittedFullNames = new HashSet<(string DottedName, string NamespaceName)>();
            for (int i = 0; i < candidates.Count; i++)
            {
                (string typeName, string ns, bool isValueType, SourceTypeModel type) = candidates[i];
                if (!emittedFullNames.Add((type.DottedName, ns)))
                {
                    continue;
                }

                List<ScriptSerializedField> fields = isValueType
                    ? type.Fields
                    : CollectHierarchyFields(type.DottedName, classMap);

                results.Add(new SerializableTypeBinding(
                    typeName,
                    ns,
                    assemblyName,
                    isValueType,
                    fields,
                    type.DottedName));
            }

            return results;
        }

        public static List<RuntimeInitializeMethodBinding> DiscoverRuntimeInitializeMethodsForAssembly(
            IReadOnlyList<string> sourceFiles,
            HashSet<string> activeDefines)
        {
            List<RuntimeInitializeMethodBinding> results = new List<RuntimeInitializeMethodBinding>();
            List<(string FullTypeName, StaticAttributedMethodModel Method, AttributeSyntax Attribute)> matches =
                DiscoverAttributedMethods(sourceFiles, activeDefines, "RuntimeInitializeOnLoadMethod", requireVoidReturn: true);
            for (int i = 0; i < matches.Count; i++)
            {
                (string fullTypeName, StaticAttributedMethodModel method, AttributeSyntax attribute) = matches[i];
                if (!method.IsPublic)
                {
                    continue;
                }

                results.Add(new RuntimeInitializeMethodBinding(fullTypeName, method.Name, ExtractLoadTypeToken(attribute)));
            }

            return results;
        }

        public static List<EditorCallableMethodBinding> DiscoverEditorCallableMethodsForAssembly(
            IReadOnlyList<string> sourceFiles,
            HashSet<string> activeDefines)
        {
            List<EditorCallableMethodBinding> results = new List<EditorCallableMethodBinding>();
            List<(string FullTypeName, StaticAttributedMethodModel Method, AttributeSyntax Attribute)> matches =
                DiscoverAttributedMethods(sourceFiles, activeDefines, "EditorCallableMethod", requireVoidReturn: false);
            for (int i = 0; i < matches.Count; i++)
            {
                (string fullTypeName, StaticAttributedMethodModel method, AttributeSyntax _) = matches[i];
                if (!method.IsPublic)
                {
                    continue;
                }

                results.Add(new EditorCallableMethodBinding(fullTypeName, method.Name, method.ReturnsVoid));
            }

            return results;
        }

        private static List<(string FullTypeName, StaticAttributedMethodModel Method, AttributeSyntax Attribute)> DiscoverAttributedMethods(
            IReadOnlyList<string> sourceFiles,
            HashSet<string> activeDefines,
            string attributeSimpleName,
            bool requireVoidReturn)
        {
            List<(string FullTypeName, StaticAttributedMethodModel Method, AttributeSyntax Attribute)> results =
                new List<(string FullTypeName, StaticAttributedMethodModel Method, AttributeSyntax Attribute)>();
            for (int i = 0; i < sourceFiles.Count; i++)
            {
                string filePath = Path.GetFullPath(sourceFiles[i]);
                if (!TryReadActiveSource(filePath, activeDefines, out string activeSource))
                {
                    continue;
                }

                SourceFileModel model = SourceFileModel.Parse(activeSource, filePath);
                for (int t = 0; t < model.Types.Count; t++)
                {
                    SourceTypeModel type = model.Types[t];
                    if (!string.Equals(type.Accessibility, "public", StringComparison.Ordinal))
                    {
                        continue;
                    }

                    string fullTypeName = string.IsNullOrEmpty(type.NamespaceName)
                        ? type.DottedName
                        : string.Concat(type.NamespaceName, ".", type.DottedName);
                    for (int m = 0; m < type.StaticAttributedMethods.Count; m++)
                    {
                        StaticAttributedMethodModel method = type.StaticAttributedMethods[m];
                        if (requireVoidReturn && !method.ReturnsVoid)
                        {
                            continue;
                        }

                        AttributeSyntax? attribute = FindAttribute(method.Attributes, attributeSimpleName);
                        if (attribute == null)
                        {
                            continue;
                        }

                        results.Add((fullTypeName, method, attribute));
                    }
                }
            }

            return results;
        }

        private static string ExtractLoadTypeToken(AttributeSyntax attribute)
        {
            if (attribute.ArgumentList == null || attribute.ArgumentList.Arguments.Count == 0)
            {
                return "AfterSceneLoad";
            }

            ExpressionSyntax expression = attribute.ArgumentList.Arguments[0].Expression;
            string token = expression switch
            {
                IdentifierNameSyntax identifier => identifier.Identifier.Text,
                MemberAccessExpressionSyntax memberAccess => memberAccess.Name.Identifier.Text,
                _ => string.Empty,
            };

            return IsValidRuntimeInitializeLoadTypeToken(token) ? token : "AfterSceneLoad";
        }

        private static bool TryReadActiveSource(string sourceFilePath, HashSet<string> activeDefines, out string activeSource)
        {
            activeSource = string.Empty;
            if (!File.Exists(sourceFilePath))
            {
                return false;
            }

            string rawText;
            try
            {
                rawText = File.ReadAllText(sourceFilePath);
            }
            catch (IOException)
            {
                return false;
            }

            activeSource = FilterConditionalCompilation(rawText, activeDefines);
            return true;
        }

        private static bool IsValidRuntimeInitializeLoadTypeToken(string token)
        {
            return string.Equals(token, "AfterSceneLoad", StringComparison.Ordinal)
                || string.Equals(token, "BeforeSceneLoad", StringComparison.Ordinal)
                || string.Equals(token, "AfterAssembliesLoaded", StringComparison.Ordinal)
                || string.Equals(token, "BeforeSplashScreen", StringComparison.Ordinal)
                || string.Equals(token, "SubsystemRegistration", StringComparison.Ordinal);
        }

        public static string GenerateGlueSource(IReadOnlyList<ScriptGuidBinding> bindings) =>
            GenerateGlueSource(bindings, Array.Empty<SerializableTypeBinding>(), Array.Empty<RuntimeInitializeMethodBinding>());

        public static string GenerateGlueSource(
            IReadOnlyList<ScriptGuidBinding> bindings,
            IReadOnlyList<SerializableTypeBinding> serializableTypes) =>
            GenerateGlueSource(bindings, serializableTypes, Array.Empty<RuntimeInitializeMethodBinding>());

        public static string GenerateGlueSource(
            IReadOnlyList<ScriptGuidBinding> bindings,
            IReadOnlyList<SerializableTypeBinding> serializableTypes,
            IReadOnlyList<RuntimeInitializeMethodBinding> runtimeInitializeMethods) =>
            GenerateGlueSource(
                bindings,
                serializableTypes,
                runtimeInitializeMethods,
                Array.Empty<EditorCallableMethodBinding>());

        public static string GenerateGlueSource(
            IReadOnlyList<ScriptGuidBinding> bindings,
            IReadOnlyList<SerializableTypeBinding> serializableTypes,
            IReadOnlyList<RuntimeInitializeMethodBinding> runtimeInitializeMethods,
            IReadOnlyList<EditorCallableMethodBinding> editorCallableMethods)
        {
            List<SerializableTypeBinding> allJsonTypes = new List<SerializableTypeBinding>();
            HashSet<string> seenJsonTypes = new HashSet<string>(StringComparer.Ordinal);

            for (int i = 0; i < bindings.Count; i++)
            {
                ScriptGuidBinding b = bindings[i];
                if (seenJsonTypes.Add(b.FullTypeName))
                {
                    allJsonTypes.Add(new SerializableTypeBinding(
                        b.ClassName,
                        b.NamespaceName,
                        b.AssemblyName,
                        false,
                        b.SerializedFields,
                        b.ContainingTypePath));
                }
            }

            for (int i = 0; i < serializableTypes.Count; i++)
            {
                SerializableTypeBinding st = serializableTypes[i];
                if (seenJsonTypes.Add(st.FullTypeName))
                {
                    allJsonTypes.Add(st);
                }
            }

            StringBuilder sb = new StringBuilder();
            sb.AppendLine("using System;");
            sb.AppendLine("using System.Collections.Generic;");
            sb.AppendLine("using System.Runtime.CompilerServices;");
            sb.AppendLine("using UnityEngine;");
            sb.AppendLine("using Unitas.Bridge;");
            sb.AppendLine("using Unitas.Bridge.Messaging;");
            sb.AppendLine("using Unitas.Bridge.Scripting;");
            sb.AppendLine();
            sb.AppendLine("namespace UnitasGenerated");
            sb.AppendLine("{");

            AppendGeneratedMessageHandlers(sb, bindings);
            AppendGeneratedAnimatorMessageAdapters(sb, bindings);
            AppendGeneratedJsonSerializers(sb, allJsonTypes);
            AppendGlueInitializer(sb, bindings, allJsonTypes, runtimeInitializeMethods, editorCallableMethods);

            sb.AppendLine("}");
            return sb.ToString();
        }

        private static void AppendGeneratedMessageHandlers(
            StringBuilder sb,
            IReadOnlyList<ScriptGuidBinding> bindings)
        {
            for (int i = 0; i < bindings.Count; i++)
            {
                ScriptGuidBinding b = bindings[i];
                string handlerName = "GeneratedMessageHandler_" + i.ToString(CultureInfo.InvariantCulture) + "_" + b.ClassName;
                string fullType = "global::" + b.FullTypeName;

                string handlerInterfaces = b.AnimatorMethods.Count > 0
                    ? "IUnitasMessageHandler, IUnitasAnimatorMessageHandler"
                    : "IUnitasMessageHandler";
                sb.AppendLine("    public sealed class " + handlerName + " : " + handlerInterfaces);
                sb.AppendLine("    {");
                sb.AppendLine("        private readonly " + fullType + " _target;");
                sb.AppendLine();
                sb.AppendLine("        public " + handlerName + "(" + fullType + " target)");
                sb.AppendLine("        {");
                sb.AppendLine("            _target = target;");
                sb.AppendLine("        }");
                sb.AppendLine();

                HashSet<string> accessorZeroArg = new HashSet<string>(StringComparer.Ordinal);
                for (int mIdx = 0; mIdx < b.Methods.Count; mIdx++)
                {
                    ScriptMethodSignature method = b.Methods[mIdx];
                    if (method.ParameterCount == 0
                        && !method.IsPublic
                        && accessorZeroArg.Add(method.Name))
                    {
                        sb.AppendLine("        [UnsafeAccessor(UnsafeAccessorKind.Method, Name = \"" + method.Name + "\")]");
                        sb.AppendLine("        private static extern void Call0_" + method.Name + "(" + fullType + " target);");
                        sb.AppendLine();
                    }
                }

                HashSet<string> accessorOneArg = new HashSet<string>(StringComparer.Ordinal);
                for (int mIdx = 0; mIdx < b.Methods.Count; mIdx++)
                {
                    ScriptMethodSignature method = b.Methods[mIdx];
                    if (method.ParameterCount == 1
                        && !method.IsPublic
                        && !string.IsNullOrEmpty(method.ParameterType)
                        && accessorOneArg.Add(method.Name))
                    {
                        sb.AppendLine("        [UnsafeAccessor(UnsafeAccessorKind.Method, Name = \"" + method.Name + "\")]");
                        sb.AppendLine("        private static extern void Call1_" + method.Name + "(" + fullType + " target, " + method.ParameterType! + " arg);");
                        sb.AppendLine();
                    }
                }

                sb.AppendLine("        public bool Dispatch(string message)");
                sb.AppendLine("        {");
                sb.AppendLine("            switch (message)");
                sb.AppendLine("            {");

                HashSet<string> emittedZeroArg = new HashSet<string>(StringComparer.Ordinal);
                for (int mIdx = 0; mIdx < b.Methods.Count; mIdx++)
                {
                    ScriptMethodSignature method = b.Methods[mIdx];
                    if (method.ParameterCount == 0 && emittedZeroArg.Add(method.Name))
                    {
                        sb.AppendLine("                case \"" + method.Name + "\":");
                        if (method.IsPublic)
                        {
                            sb.AppendLine("                    _target." + method.Name + "();");
                        }
                        else
                        {
                            sb.AppendLine("                    Call0_" + method.Name + "(_target);");
                        }

                        sb.AppendLine("                    return true;");
                    }
                }

                sb.AppendLine("                default:");
                sb.AppendLine("                    return false;");
                sb.AppendLine("            }");
                sb.AppendLine("        }");
                sb.AppendLine();
                sb.AppendLine("        public bool Dispatch<T>(string message, T argument)");
                sb.AppendLine("        {");
                sb.AppendLine("            switch (message)");
                sb.AppendLine("            {");

                HashSet<string> emittedOneArg = new HashSet<string>(StringComparer.Ordinal);
                for (int mIdx = 0; mIdx < b.Methods.Count; mIdx++)
                {
                    ScriptMethodSignature method = b.Methods[mIdx];
                    if (method.ParameterCount == 1
                        && !string.IsNullOrEmpty(method.ParameterType)
                        && emittedOneArg.Add(method.Name))
                    {
                        string paramType = method.ParameterType!;
                        sb.AppendLine("                case \"" + method.Name + "\":");
                        sb.AppendLine("                    if (argument is " + paramType + " typed_" + mIdx.ToString(CultureInfo.InvariantCulture) + ")");
                        sb.AppendLine("                    {");
                        if (method.IsPublic)
                        {
                            sb.AppendLine("                        _target." + method.Name + "(typed_" + mIdx.ToString(CultureInfo.InvariantCulture) + ");");
                        }
                        else
                        {
                            sb.AppendLine("                        Call1_" + method.Name + "(_target, typed_" + mIdx.ToString(CultureInfo.InvariantCulture) + ");");
                        }

                        sb.AppendLine("                        return true;");
                        sb.AppendLine("                    }");
                        sb.AppendLine("                    return false;");
                    }
                }

                sb.AppendLine("                default:");
                sb.AppendLine("                    return Dispatch(message);");
                sb.AppendLine("            }");
                sb.AppendLine("        }");
                sb.AppendLine();
                AppendAnimatorMembers(sb, b);
                sb.AppendLine("    }");
                sb.AppendLine();
            }
        }

        private static readonly (string Name, string[] Declarations)[] AnimatorMessages =
        {
            ("OnStateEnter", new[] { "Animator animator", "AnimatorStateInfo stateInfo", "int layerIndex" }),
            ("OnStateUpdate", new[] { "Animator animator", "AnimatorStateInfo stateInfo", "int layerIndex" }),
            ("OnStateExit", new[] { "Animator animator", "AnimatorStateInfo stateInfo", "int layerIndex" }),
            ("OnStateMachineEnter", new[] { "string machineName", "int layerIndex" }),
            ("OnStateMachineExit", new[] { "string machineName", "int layerIndex" }),
            ("OnAnimatorIK", new[] { "int layerIndex" }),
            ("OnAnimatorMove", Array.Empty<string>()),
        };

        private static void AppendGeneratedAnimatorMessageAdapters(
            StringBuilder sb,
            IReadOnlyList<ScriptGuidBinding> bindings)
        {
            for (int i = 0; i < bindings.Count; i++)
            {
                ScriptGuidBinding b = bindings[i];
                if (!DefinesAnimatorMessage(b))
                {
                    continue;
                }

                string adapterName = "GeneratedAnimatorMessages_" + i.ToString(CultureInfo.InvariantCulture) + "_" + b.ClassName;
                string fullType = "global::" + b.FullTypeName;

                sb.AppendLine("    public sealed class " + adapterName + " : IUnitasAnimatorMessages");
                sb.AppendLine("    {");
                sb.AppendLine("        private readonly " + fullType + " _target;");
                sb.AppendLine();
                sb.AppendLine("        public " + adapterName + "(" + fullType + " target)");
                sb.AppendLine("        {");
                sb.AppendLine("            _target = target;");
                sb.AppendLine("        }");
                sb.AppendLine();

                for (int m = 0; m < AnimatorMessages.Length; m++)
                {
                    (string name, string[] declarations) = AnimatorMessages[m];
                    ScriptMethodSignature? method = FindAnimatorMethod(b.Methods, name, declarations);
                    if (method == null || method.IsPublic)
                    {
                        continue;
                    }

                    sb.AppendLine("        [UnsafeAccessor(UnsafeAccessorKind.Method, Name = \"" + name + "\")]");
                    sb.AppendLine("        private static extern void Call_" + name + "(" + fullType + " target" + JoinAccessorParameters(declarations) + ");");
                    sb.AppendLine();
                }

                for (int m = 0; m < AnimatorMessages.Length; m++)
                {
                    (string name, string[] declarations) = AnimatorMessages[m];
                    ScriptMethodSignature? method = FindAnimatorMethod(b.Methods, name, declarations);
                    sb.AppendLine("        public bool " + name + "(" + JoinDeclarations(declarations) + ")");
                    sb.AppendLine("        {");
                    if (method == null)
                    {
                        sb.AppendLine("            return false;");
                    }
                    else if (method.IsPublic)
                    {
                        sb.AppendLine("            _target." + name + "(" + JoinArgumentNames(declarations) + ");");
                        sb.AppendLine("            return true;");
                    }
                    else
                    {
                        sb.AppendLine("            Call_" + name + "(_target" + JoinAccessorArguments(declarations) + ");");
                        sb.AppendLine("            return true;");
                    }

                    sb.AppendLine("        }");
                    sb.AppendLine();
                }

                sb.AppendLine("    }");
                sb.AppendLine();
            }
        }

        private static ScriptMethodSignature? FindAnimatorMethod(
            IReadOnlyList<ScriptMethodSignature> methods,
            string name,
            string[] declarations)
        {
            for (int index = 0; index < methods.Count; index++)
            {
                ScriptMethodSignature candidate = methods[index];
                if (!string.Equals(candidate.Name, name, StringComparison.Ordinal))
                {
                    continue;
                }

                if (MatchesAnimatorSignature(candidate, declarations))
                {
                    return candidate;
                }
            }

            return null;
        }

        private static bool MatchesAnimatorSignature(ScriptMethodSignature method, string[] declarations)
        {
            if (method.ParameterCount != declarations.Length)
            {
                return false;
            }

            for (int index = 0; index < declarations.Length; index++)
            {
                if (!string.Equals(
                        NormalizeTypeName(method.ParameterTypes[index]),
                        NormalizeTypeName(DeclarationType(declarations[index])),
                        StringComparison.Ordinal))
                {
                    return false;
                }
            }

            return true;
        }

        private static string NormalizeTypeName(string typeName)
        {
            string simple = typeName;
            int dot = simple.LastIndexOf('.');
            if (dot >= 0)
            {
                simple = simple.Substring(dot + 1);
            }

            simple = simple.ToLowerInvariant();
            return simple == "int32" ? "int" : simple;
        }

        private static string DeclarationType(string declaration)
        {
            int space = declaration.IndexOf(' ', StringComparison.Ordinal);
            return space < 0 ? declaration : declaration.Substring(0, space);
        }

        private static string DeclarationName(string declaration)
        {
            int space = declaration.IndexOf(' ', StringComparison.Ordinal);
            return space < 0 ? declaration : declaration.Substring(space + 1);
        }

        private static string JoinDeclarations(string[] declarations)
        {
            return string.Join(", ", declarations);
        }

        private static string JoinArgumentNames(string[] declarations)
        {
            string[] names = new string[declarations.Length];
            for (int index = 0; index < declarations.Length; index++)
            {
                names[index] = DeclarationName(declarations[index]);
            }

            return string.Join(", ", names);
        }

        private static string JoinAccessorParameters(string[] declarations)
        {
            return declarations.Length == 0 ? string.Empty : ", " + JoinDeclarations(declarations);
        }

        private static string JoinAccessorArguments(string[] declarations)
        {
            return declarations.Length == 0 ? string.Empty : ", " + JoinArgumentNames(declarations);
        }

        private static bool DefinesAnimatorMessage(ScriptGuidBinding binding)
        {
            for (int index = 0; index < AnimatorMessages.Length; index++)
            {
                (string name, string[] declarations) = AnimatorMessages[index];
                if (FindAnimatorMethod(binding.Methods, name, declarations) != null)
                {
                    return true;
                }
            }

            return false;
        }

        private static bool IsAnimatorMessageName(string methodName)
        {
            for (int index = 0; index < AnimatorMessages.Length; index++)
            {
                if (string.Equals(AnimatorMessages[index].Name, methodName, StringComparison.Ordinal))
                {
                    return true;
                }
            }

            return false;
        }

        // Animator messages carry fixed multi-argument signatures the generic
        // zero/one-argument dispatch cannot express; accessors reach private
        // methods the same way the generic glue does. Reflection is banned.
        private static void AppendAnimatorMembers(StringBuilder sb, ScriptGuidBinding b)
        {
            HashSet<string> animatorMethods = new HashSet<string>(StringComparer.Ordinal);
            for (int i = 0; i < b.AnimatorMethods.Count; i++)
            {
                animatorMethods.Add(b.AnimatorMethods[i]);
            }

            if (animatorMethods.Count == 0)
            {
                return;
            }

            sb.AppendLine("        public bool DispatchAnimatorState(string message, Animator animator, AnimatorStateInfo stateInfo, int layerIndex)");
            sb.AppendLine("        {");
            sb.AppendLine("            switch (message)");
            sb.AppendLine("            {");
            string[] stateNames = { "OnStateEnter", "OnStateUpdate", "OnStateExit" };
            for (int i = 0; i < stateNames.Length; i++)
            {
                if (!animatorMethods.Contains(stateNames[i]))
                {
                    continue;
                }

                sb.AppendLine("                case \"" + stateNames[i] + "\":");
                sb.AppendLine("                    InvokeAnimatorMethod_" + stateNames[i] + "(animator, stateInfo, layerIndex);");
                sb.AppendLine("                    return true;");
            }

            sb.AppendLine("                default:");
            sb.AppendLine("                    return false;");
            sb.AppendLine("            }");
            sb.AppendLine("        }");
            sb.AppendLine();
            sb.AppendLine("        public bool DispatchAnimatorMachine(string message, string stateMachineName, int layerIndex)");
            sb.AppendLine("        {");
            sb.AppendLine("            switch (message)");
            sb.AppendLine("            {");
            string[] machineNames = { "OnStateMachineEnter", "OnStateMachineExit" };
            for (int i = 0; i < machineNames.Length; i++)
            {
                if (!animatorMethods.Contains(machineNames[i]))
                {
                    continue;
                }

                sb.AppendLine("                case \"" + machineNames[i] + "\":");
                sb.AppendLine("                    InvokeAnimatorMethod_" + machineNames[i] + "(stateMachineName, layerIndex);");
                sb.AppendLine("                    return true;");
            }

            sb.AppendLine("                default:");
            sb.AppendLine("                    return false;");
            sb.AppendLine("            }");
            sb.AppendLine("        }");
            sb.AppendLine();
            sb.AppendLine("        public bool DispatchAnimatorIK(string message, int layerIndex)");
            sb.AppendLine("        {");
            if (animatorMethods.Contains("OnAnimatorIK"))
            {
                sb.AppendLine("            if (message == \"OnAnimatorIK\")");
                sb.AppendLine("            {");
                sb.AppendLine("                InvokeAnimatorMethod_OnAnimatorIK(layerIndex);");
                sb.AppendLine("                return true;");
                sb.AppendLine("            }");
                sb.AppendLine();
            }

            sb.AppendLine("            return false;");
            sb.AppendLine("        }");
            sb.AppendLine();
            sb.AppendLine("        public bool DispatchAnimatorMove(string message)");
            sb.AppendLine("        {");
            if (animatorMethods.Contains("OnAnimatorMove"))
            {
                sb.AppendLine("            if (message == \"OnAnimatorMove\")");
                sb.AppendLine("            {");
                sb.AppendLine("                InvokeAnimatorMethod_OnAnimatorMove();");
                sb.AppendLine("                return true;");
                sb.AppendLine("            }");
                sb.AppendLine();
            }

            sb.AppendLine("            return false;");
            sb.AppendLine("        }");
            sb.AppendLine();
            EmitAnimatorAccessor(sb, b, animatorMethods, "OnStateEnter", "Animator animator, AnimatorStateInfo stateInfo, int layerIndex");
            EmitAnimatorAccessor(sb, b, animatorMethods, "OnStateUpdate", "Animator animator, AnimatorStateInfo stateInfo, int layerIndex");
            EmitAnimatorAccessor(sb, b, animatorMethods, "OnStateExit", "Animator animator, AnimatorStateInfo stateInfo, int layerIndex");
            EmitAnimatorAccessor(sb, b, animatorMethods, "OnStateMachineEnter", "string stateMachineName, int layerIndex");
            EmitAnimatorAccessor(sb, b, animatorMethods, "OnStateMachineExit", "string stateMachineName, int layerIndex");
            EmitAnimatorAccessor(sb, b, animatorMethods, "OnAnimatorIK", "int layerIndex");
            EmitAnimatorAccessor(sb, b, animatorMethods, "OnAnimatorMove", string.Empty);
        }

        // Emits the private helper that invokes one animator message on the
        // target; private script methods are reached through an UnsafeAccessor
        // the same way the generic glue reaches them.
        private static void EmitAnimatorAccessor(StringBuilder sb, ScriptGuidBinding b, HashSet<string> animatorMethods, string name, string parameterList)
        {
            if (!animatorMethods.Contains(name))
            {
                return;
            }

            string arguments = AnimatorArgumentNames(parameterList);
            string callArguments = arguments.Length == 0 ? string.Empty : ", " + arguments;
            bool isPublic = false;
            for (int i = 0; i < b.Methods.Count; i++)
            {
                if (string.Equals(b.Methods[i].Name, name, StringComparison.Ordinal) && b.Methods[i].IsPublic)
                {
                    isPublic = true;
                    break;
                }
            }

            if (!isPublic)
            {
                sb.AppendLine("        [UnsafeAccessor(UnsafeAccessorKind.Method, Name = \"" + name + "\")]\n        private static extern void CallAnim_" + name + "(" + b.FullTypeName + " target" + (parameterList.Length == 0 ? string.Empty : ", " + parameterList) + ");");
                sb.AppendLine();
            }

            sb.AppendLine("        private void InvokeAnimatorMethod_" + name + "(" + parameterList + ")");
            sb.AppendLine("        {");
            if (isPublic)
            {
                sb.AppendLine("            _target." + name + "(" + arguments + ");");
            }
            else
            {
                sb.AppendLine("            CallAnim_" + name + "(_target" + callArguments + ");");
            }

            sb.AppendLine("        }");
            sb.AppendLine();
        }

        private static string AnimatorArgumentNames(string parameterList)
        {
            if (parameterList.Length == 0)
            {
                return string.Empty;
            }

            string[] parameters = parameterList.Split(',');
            string[] names = new string[parameters.Length];
            for (int i = 0; i < parameters.Length; i++)
            {
                string trimmed = parameters[i].Trim();
                int space = trimmed.LastIndexOf(' ');
                names[i] = space >= 0 ? trimmed.Substring(space + 1) : trimmed;
            }

            return string.Join(", ", names);
        }

        private static void AppendGeneratedJsonSerializers(
            StringBuilder sb,
            List<SerializableTypeBinding> allJsonTypes)
        {
            Dictionary<string, SerializableTypeBinding> jsonTypeBySimpleName =
                new Dictionary<string, SerializableTypeBinding>(StringComparer.Ordinal);
            Dictionary<string, SerializableTypeBinding> jsonTypeByFullName =
                new Dictionary<string, SerializableTypeBinding>(StringComparer.Ordinal);
            for (int i = 0; i < allJsonTypes.Count; i++)
            {
                SerializableTypeBinding st = allJsonTypes[i];
                jsonTypeBySimpleName[st.TypeName] = st;
                jsonTypeByFullName[st.FullTypeName] = st;
            }

            for (int i = 0; i < allJsonTypes.Count; i++)
            {
                SerializableTypeBinding st = allJsonTypes[i];
                string serializerName = "GeneratedJsonSerializer_" + i.ToString(CultureInfo.InvariantCulture) + "_" + st.TypeName;
                string fullType = "global::" + st.FullTypeName;

                sb.AppendLine("    public static class " + serializerName);
                sb.AppendLine("    {");

                for (int fIdx = 0; fIdx < st.Fields.Count; fIdx++)
                {
                    ScriptSerializedField field = st.Fields[fIdx];
                    if (!field.IsPublic
                        && TryResolveFieldTypeExpression(field.TypeName, st.NamespaceName, jsonTypeBySimpleName, jsonTypeByFullName, out string resolvedFieldType, out string _, out string _))
                    {
                        string targetParam = st.IsValueType ? "ref " + fullType + " target" : fullType + " target";
                        sb.AppendLine("        [UnsafeAccessor(UnsafeAccessorKind.Field, Name = \"" + field.Name + "\")]");
                        sb.AppendLine("        private static extern ref " + resolvedFieldType + " FieldRef_" + field.Name + "(" + targetParam + ");");
                        sb.AppendLine();
                    }
                }

                sb.AppendLine("        public static void Write(" + fullType + " value, JsonSerializeWriter writer)");
                sb.AppendLine("        {");
                for (int fIdx = 0; fIdx < st.Fields.Count; fIdx++)
                {
                    ScriptSerializedField field = st.Fields[fIdx];
                    if (!TryResolveFieldTypeExpression(field.TypeName, st.NamespaceName, jsonTypeBySimpleName, jsonTypeByFullName, out string _, out string writeMethod, out string _))
                    {
                        continue;
                    }

                    string accessExpr = field.IsPublic
                        ? "value." + field.Name
                        : (st.IsValueType ? "FieldRef_" + field.Name + "(ref value)" : "FieldRef_" + field.Name + "(value)");
                    sb.AppendLine("            writer." + writeMethod + "(\"" + field.Name + "\", " + accessExpr + ");");
                }

                sb.AppendLine("        }");
                sb.AppendLine();

                sb.AppendLine("        public static void Read(ref " + fullType + " target, JsonParseNode node)");
                sb.AppendLine("        {");
                for (int fIdx = 0; fIdx < st.Fields.Count; fIdx++)
                {
                    ScriptSerializedField field = st.Fields[fIdx];
                    if (!TryResolveFieldTypeExpression(field.TypeName, st.NamespaceName, jsonTypeBySimpleName, jsonTypeByFullName, out string _, out string _, out string readMethod))
                    {
                        continue;
                    }

                    string targetRefExpr = field.IsPublic
                        ? "target." + field.Name
                        : (st.IsValueType ? "FieldRef_" + field.Name + "(ref target)" : "FieldRef_" + field.Name + "(target)");
                    sb.AppendLine("            " + targetRefExpr + " = node." + readMethod + "(\"" + field.Name + "\", " + targetRefExpr + ");");
                }

                sb.AppendLine("        }");
                sb.AppendLine("    }");
                sb.AppendLine();
            }
        }

        private static void AppendGlueInitializer(
            StringBuilder sb,
            IReadOnlyList<ScriptGuidBinding> bindings,
            List<SerializableTypeBinding> allJsonTypes,
            IReadOnlyList<RuntimeInitializeMethodBinding> runtimeInitializeMethods,
            IReadOnlyList<EditorCallableMethodBinding> editorCallableMethods)
        {
            sb.AppendLine("    public sealed class GlueInitializer");
            sb.AppendLine("    {");
            sb.AppendLine("        static GlueInitializer()");
            sb.AppendLine("        {");
            sb.AppendLine("            Initialize();");
            sb.AppendLine("        }");
            sb.AppendLine();
            sb.AppendLine("        public GlueInitializer()");
            sb.AppendLine("        {");
            sb.AppendLine("            Initialize();");
            sb.AppendLine("        }");
            sb.AppendLine();
            sb.AppendLine("        [ModuleInitializer]");
            sb.AppendLine("        public static void Initialize()");
            sb.AppendLine("        {");

            for (int i = 0; i < bindings.Count; i++)
            {
                ScriptGuidBinding b = bindings[i];
                string handlerName = "GeneratedMessageHandler_" + i.ToString(CultureInfo.InvariantCulture) + "_" + b.ClassName;
                string fullType = "global::" + b.FullTypeName;
                string hiHex = "0x" + b.GuidHi.ToString("X16", CultureInfo.InvariantCulture) + "UL";
                string loHex = "0x" + b.GuidLo.ToString("X16", CultureInfo.InvariantCulture) + "UL";

                sb.AppendLine("            ScriptGlueRegistry.Register<" + fullType + ">(");
                sb.AppendLine("                " + hiHex + ",");
                sb.AppendLine("                " + loHex + ",");
                sb.AppendLine("                () =>");
                sb.AppendLine("                {");
                sb.AppendLine("                    " + fullType + " inst = new " + fullType + "();");
                sb.AppendLine("                    " + handlerName + " handler = new " + handlerName + "(inst);");
                sb.AppendLine("                    MessageDispatcher.RegisterHandler(inst, handler);");
                sb.AppendLine("                    return inst;");
                sb.AppendLine("                },");
                sb.AppendLine("                inst => new " + handlerName + "(inst));");

                if (DefinesAnimatorMessage(b))
                {
                    string adapterName = "GeneratedAnimatorMessages_" + i.ToString(CultureInfo.InvariantCulture) + "_" + b.ClassName;
                    sb.AppendLine("            AnimatorMessages.RegisterHandlerFactory<" + fullType + ">(inst => new " + adapterName + "(inst));");
                }
            }

            for (int i = 0; i < allJsonTypes.Count; i++)
            {
                SerializableTypeBinding st = allJsonTypes[i];
                string serializerName = "GeneratedJsonSerializer_" + i.ToString(CultureInfo.InvariantCulture) + "_" + st.TypeName;
                string fullType = "global::" + st.FullTypeName;
                sb.AppendLine("            JsonUtility.RegisterType<" + fullType + ">(");
                sb.AppendLine("                () => new " + fullType + "(),");
                sb.AppendLine("                " + serializerName + ".Write,");
                sb.AppendLine("                " + serializerName + ".Read);");
            }

            if (runtimeInitializeMethods != null)
            {
                for (int i = 0; i < runtimeInitializeMethods.Count; i++)
                {
                    RuntimeInitializeMethodBinding rm = runtimeInitializeMethods[i];
                    string fullType = "global::" + rm.FullTypeName;
                    sb.AppendLine("            RuntimeInitializeOnLoadMethodAttribute.Register(");
                    sb.AppendLine("                RuntimeInitializeLoadType." + rm.LoadTypeName + ",");
                    sb.AppendLine("                " + fullType + "." + rm.MethodName + ");");
                }
            }

            if (editorCallableMethods != null)
            {
                for (int i = 0; i < editorCallableMethods.Count; i++)
                {
                    EditorCallableMethodBinding em = editorCallableMethods[i];
                    string fullType = "global::" + em.FullTypeName;
                    sb.AppendLine("            EditorMethodRegistry.Register(");
                    sb.AppendLine("                \"" + em.FullTypeName + "." + em.MethodName + "\",");
                    if (em.ReturnsVoid)
                    {
                        sb.AppendLine("                () =>");
                        sb.AppendLine("                {");
                        sb.AppendLine("                    " + fullType + "." + em.MethodName + "();");
                        sb.AppendLine("                    return null;");
                        sb.AppendLine("                });");
                    }
                    else
                    {
                        sb.AppendLine("                () => " + fullType + "." + em.MethodName + "());");
                    }
                }
            }

            sb.AppendLine("        }");
            sb.AppendLine("    }");
        }

        public static string FilterConditionalCompilation(string source, HashSet<string> defines)
        {
            string[] lines = source.Split('\n');
            StringBuilder output = new StringBuilder(source.Length);
            List<(bool ParentActive, bool BranchActive, bool SawTrueBranch)> stack =
                new List<(bool ParentActive, bool BranchActive, bool SawTrueBranch)>();

            bool IsActive()
            {
                if (stack.Count == 0)
                {
                    return true;
                }

                (bool parent, bool branch, bool _) = stack[stack.Count - 1];
                return parent && branch;
            }

            for (int i = 0; i < lines.Length; i++)
            {
                string rawLine = lines[i];
                string trimmed = rawLine.Trim();
                if (trimmed.StartsWith("#if ", StringComparison.Ordinal) || string.Equals(trimmed, "#if", StringComparison.Ordinal))
                {
                    string expr = trimmed.Length > 3 ? trimmed.Substring(3).Trim() : string.Empty;
                    bool parentActive = IsActive();
                    bool cond = parentActive && EvaluatePreprocessorExpression(expr, defines);
                    stack.Add((parentActive, cond, cond));
                    output.Append('\n');
                    continue;
                }

                if (trimmed.StartsWith("#elif ", StringComparison.Ordinal))
                {
                    if (stack.Count > 0)
                    {
                        (bool parentActive, bool _, bool sawTrue) = stack[stack.Count - 1];
                        string expr = trimmed.Substring(5).Trim();
                        bool cond = parentActive && !sawTrue && EvaluatePreprocessorExpression(expr, defines);
                        stack[stack.Count - 1] = (parentActive, cond, sawTrue || cond);
                    }

                    output.Append('\n');
                    continue;
                }

                if (string.Equals(trimmed, "#else", StringComparison.Ordinal)
                    || trimmed.StartsWith("#else ", StringComparison.Ordinal))
                {
                    if (stack.Count > 0)
                    {
                        (bool parentActive, bool _, bool sawTrue) = stack[stack.Count - 1];
                        bool cond = parentActive && !sawTrue;
                        stack[stack.Count - 1] = (parentActive, cond, true);
                    }

                    output.Append('\n');
                    continue;
                }

                if (string.Equals(trimmed, "#endif", StringComparison.Ordinal)
                    || trimmed.StartsWith("#endif ", StringComparison.Ordinal))
                {
                    if (stack.Count > 0)
                    {
                        stack.RemoveAt(stack.Count - 1);
                    }

                    output.Append('\n');
                    continue;
                }

                if (IsActive())
                {
                    output.Append(rawLine).Append('\n');
                }
                else
                {
                    output.Append('\n');
                }
            }

            return output.ToString();
        }

        private static bool EvaluatePreprocessorExpression(string expr, HashSet<string> defines)
        {
            string trimmed = expr.Trim();
            if (string.IsNullOrEmpty(trimmed))
            {
                return false;
            }

            while (trimmed.StartsWith('(') && trimmed.EndsWith(')') && HasMatchingOuterParens(trimmed))
            {
                trimmed = trimmed.Substring(1, trimmed.Length - 2).Trim();
            }

            int orIndex = FindTopLevelOperator(trimmed, "||");
            if (orIndex >= 0)
            {
                string left = trimmed.Substring(0, orIndex);
                string right = trimmed.Substring(orIndex + 2);
                return EvaluatePreprocessorExpression(left, defines) || EvaluatePreprocessorExpression(right, defines);
            }

            int andIndex = FindTopLevelOperator(trimmed, "&&");
            if (andIndex >= 0)
            {
                string left = trimmed.Substring(0, andIndex);
                string right = trimmed.Substring(andIndex + 2);
                return EvaluatePreprocessorExpression(left, defines) && EvaluatePreprocessorExpression(right, defines);
            }

            if (trimmed.StartsWith('!'))
            {
                return !EvaluatePreprocessorExpression(trimmed.Substring(1), defines);
            }

            if (string.Equals(trimmed, "true", StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }

            if (string.Equals(trimmed, "false", StringComparison.OrdinalIgnoreCase))
            {
                return false;
            }

            return defines.Contains(trimmed);
        }

        private static bool HasMatchingOuterParens(string text)
        {
            int depth = 0;
            for (int i = 0; i < text.Length; i++)
            {
                if (text[i] == '(')
                {
                    depth++;
                }
                else if (text[i] == ')')
                {
                    depth--;
                    if (depth == 0 && i < text.Length - 1)
                    {
                        return false;
                    }
                }
            }

            return depth == 0;
        }

        private static int FindTopLevelOperator(string text, string op)
        {
            int depth = 0;
            for (int i = 0; i <= text.Length - op.Length; i++)
            {
                char c = text[i];
                if (c == '(')
                {
                    depth++;
                }
                else if (c == ')')
                {
                    depth--;
                }
                else if (depth == 0 && string.CompareOrdinal(text, i, op, 0, op.Length) == 0)
                {
                    return i;
                }
            }

            return -1;
        }

        private static bool InheritsFromMonoBehaviour(
            string className,
            Dictionary<string, SourceTypeModel> classMap,
            HashSet<string> visited)
        {
            if (!visited.Add(className))
            {
                return false;
            }

            if (!classMap.TryGetValue(className, out SourceTypeModel? entry))
            {
                return false;
            }

            if (string.IsNullOrEmpty(entry.BaseListText))
            {
                return false;
            }

            string[] bases = entry.BaseListText.Split(',');
            for (int i = 0; i < bases.Length; i++)
            {
                string baseType = bases[i].Trim();
                if (string.Equals(baseType, "MonoBehaviour", StringComparison.Ordinal)
                    || string.Equals(baseType, "UnityEngine.MonoBehaviour", StringComparison.Ordinal)
                    || baseType.EndsWith(".MonoBehaviour", StringComparison.Ordinal))
                {
                    return true;
                }

                string simpleBase = baseType;
                int lastDot = simpleBase.LastIndexOf('.');
                if (lastDot >= 0)
                {
                    simpleBase = simpleBase.Substring(lastDot + 1);
                }

                if (ResolveTypeKey(simpleBase, classMap) is { } resolvedKey
                    && InheritsFromMonoBehaviour(resolvedKey, classMap, visited))
                {
                    return true;
                }
            }

            return false;
        }

        private static string? ResolveTypeKey(string simpleName, Dictionary<string, SourceTypeModel> classMap)
        {
            if (classMap.ContainsKey(simpleName))
            {
                return simpleName;
            }

            string dottedSuffix = "." + simpleName;
            string? unique = null;
            foreach (string key in classMap.Keys)
            {
                if (!key.EndsWith(dottedSuffix, StringComparison.Ordinal))
                {
                    continue;
                }

                if (unique != null)
                {
                    return null;
                }

                unique = key;
            }

            return unique;
        }

        private static List<string> CollectHierarchyTypeNames(string className, Dictionary<string, SourceTypeModel> classMap)
        {
            List<string> hierarchy = new List<string>();
            HashSet<string> visited = new HashSet<string>(StringComparer.Ordinal);
            string? current = className;

            while (!string.IsNullOrEmpty(current) && visited.Add(current))
            {
                if (!classMap.TryGetValue(current, out SourceTypeModel? entry))
                {
                    break;
                }

                hierarchy.Add(current);
                current = FindSimpleBaseName(entry.BaseListText, classMap);
            }

            return hierarchy;
        }

        private static string? FindSimpleBaseName(string baseListText, Dictionary<string, SourceTypeModel> classMap)
        {
            if (string.IsNullOrEmpty(baseListText))
            {
                return null;
            }

            string[] bases = baseListText.Split(',');
            for (int i = 0; i < bases.Length; i++)
            {
                string candidate = bases[i].Trim();
                int dot = candidate.LastIndexOf('.');
                string simple = dot >= 0 ? candidate.Substring(dot + 1) : candidate;
                if (ResolveTypeKey(simple, classMap) is { } key)
                {
                    return key;
                }
            }

            return null;
        }

        private static List<ScriptMethodSignature> CollectHierarchyMethods(string className, Dictionary<string, SourceTypeModel> classMap)
        {
            List<ScriptMethodSignature> methods = new List<ScriptMethodSignature>();
            List<string> hierarchy = CollectHierarchyTypeNames(className, classMap);
            for (int i = 0; i < hierarchy.Count; i++)
            {
                methods.AddRange(classMap[hierarchy[i]].MessageMethods);
            }

            return methods;
        }

        private static List<string> CollectHierarchyAnimatorMethods(string className, Dictionary<string, SourceTypeModel> classMap)
        {
            List<string> methods = new List<string>();
            List<string> hierarchy = CollectHierarchyTypeNames(className, classMap);
            for (int i = 0; i < hierarchy.Count; i++)
            {
                List<string> typeMethods = classMap[hierarchy[i]].AnimatorMethods;
                for (int m = 0; m < typeMethods.Count; m++)
                {
                    if (!methods.Contains(typeMethods[m]))
                    {
                        methods.Add(typeMethods[m]);
                    }
                }
            }

            return methods;
        }

        private static List<ScriptSerializedField> CollectHierarchyFields(string className, Dictionary<string, SourceTypeModel> classMap)
        {
            List<string> hierarchy = CollectHierarchyTypeNames(className, classMap);
            List<ScriptSerializedField> fields = new List<ScriptSerializedField>();
            HashSet<string> seenNames = new HashSet<string>(StringComparer.Ordinal);
            for (int i = hierarchy.Count - 1; i >= 0; i--)
            {
                List<ScriptSerializedField> typeFields = classMap[hierarchy[i]].Fields;
                for (int f = 0; f < typeFields.Count; f++)
                {
                    if (seenNames.Add(typeFields[f].Name))
                    {
                        fields.Add(typeFields[f]);
                    }
                }
            }

            return fields;
        }


        private static bool TryResolveFieldTypeExpression(
            string rawTypeName,
            string declaringNamespace,
            Dictionary<string, SerializableTypeBinding> jsonTypeBySimpleName,
            Dictionary<string, SerializableTypeBinding> jsonTypeByFullName,
            out string csharpTypeExpr,
            out string writeMethodName,
            out string readMethodName)
        {
            string cleaned = rawTypeName.Trim();
            if (cleaned.EndsWith('?'))
            {
                cleaned = cleaned.Substring(0, cleaned.Length - 1).Trim();
            }

            csharpTypeExpr = string.Empty;
            writeMethodName = string.Empty;
            readMethodName = string.Empty;

            if (TryResolvePrimitiveOrUnityFieldType(cleaned, out csharpTypeExpr, out writeMethodName, out readMethodName))
            {
                return true;
            }

            if (cleaned.EndsWith("[]", StringComparison.Ordinal))
            {
                return TryResolveArrayFieldType(
                    cleaned,
                    declaringNamespace,
                    jsonTypeBySimpleName,
                    jsonTypeByFullName,
                    out csharpTypeExpr,
                    out writeMethodName,
                    out readMethodName);
            }

            if ((cleaned.StartsWith("List<", StringComparison.Ordinal) || cleaned.StartsWith("System.Collections.Generic.List<", StringComparison.Ordinal))
                && cleaned.EndsWith('>'))
            {
                return TryResolveListFieldType(
                    cleaned,
                    declaringNamespace,
                    jsonTypeBySimpleName,
                    jsonTypeByFullName,
                    out csharpTypeExpr,
                    out writeMethodName,
                    out readMethodName);
            }

            if (TryResolveCustomJsonType(cleaned, declaringNamespace, jsonTypeBySimpleName, jsonTypeByFullName, out string customFull))
            {
                csharpTypeExpr = customFull;
                writeMethodName = "WriteNested<" + customFull + ">";
                readMethodName = "ReadNested<" + customFull + ">";
                return true;
            }

            return false;
        }

        private static bool TryResolvePrimitiveOrUnityFieldType(
            string cleaned,
            out string csharpTypeExpr,
            out string writeMethodName,
            out string readMethodName)
        {
            csharpTypeExpr = string.Empty;
            writeMethodName = string.Empty;
            readMethodName = string.Empty;

            if (string.Equals(cleaned, "int", StringComparison.Ordinal) || string.Equals(cleaned, "Int32", StringComparison.Ordinal) || string.Equals(cleaned, "System.Int32", StringComparison.Ordinal))
            {
                csharpTypeExpr = "int";
                writeMethodName = "WriteInt";
                readMethodName = "ReadInt";
                return true;
            }

            if (string.Equals(cleaned, "long", StringComparison.Ordinal) || string.Equals(cleaned, "Int64", StringComparison.Ordinal) || string.Equals(cleaned, "System.Int64", StringComparison.Ordinal))
            {
                csharpTypeExpr = "long";
                writeMethodName = "WriteLong";
                readMethodName = "ReadLong";
                return true;
            }

            if (string.Equals(cleaned, "float", StringComparison.Ordinal) || string.Equals(cleaned, "Single", StringComparison.Ordinal) || string.Equals(cleaned, "System.Single", StringComparison.Ordinal))
            {
                csharpTypeExpr = "float";
                writeMethodName = "WriteFloat";
                readMethodName = "ReadFloat";
                return true;
            }

            if (string.Equals(cleaned, "double", StringComparison.Ordinal) || string.Equals(cleaned, "Double", StringComparison.Ordinal) || string.Equals(cleaned, "System.Double", StringComparison.Ordinal))
            {
                csharpTypeExpr = "double";
                writeMethodName = "WriteDouble";
                readMethodName = "ReadDouble";
                return true;
            }

            if (string.Equals(cleaned, "bool", StringComparison.Ordinal) || string.Equals(cleaned, "Boolean", StringComparison.Ordinal) || string.Equals(cleaned, "System.Boolean", StringComparison.Ordinal))
            {
                csharpTypeExpr = "bool";
                writeMethodName = "WriteBool";
                readMethodName = "ReadBool";
                return true;
            }

            if (string.Equals(cleaned, "string", StringComparison.Ordinal) || string.Equals(cleaned, "String", StringComparison.Ordinal) || string.Equals(cleaned, "System.String", StringComparison.Ordinal))
            {
                csharpTypeExpr = "string";
                writeMethodName = "WriteString";
                readMethodName = "ReadString";
                return true;
            }

            if (string.Equals(cleaned, "Vector2", StringComparison.Ordinal) || string.Equals(cleaned, "UnityEngine.Vector2", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::UnityEngine.Vector2";
                writeMethodName = "WriteVector2";
                readMethodName = "ReadVector2";
                return true;
            }

            if (string.Equals(cleaned, "Vector3", StringComparison.Ordinal) || string.Equals(cleaned, "UnityEngine.Vector3", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::UnityEngine.Vector3";
                writeMethodName = "WriteVector3";
                readMethodName = "ReadVector3";
                return true;
            }

            if (string.Equals(cleaned, "Vector4", StringComparison.Ordinal) || string.Equals(cleaned, "UnityEngine.Vector4", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::UnityEngine.Vector4";
                writeMethodName = "WriteVector4";
                readMethodName = "ReadVector4";
                return true;
            }

            if (string.Equals(cleaned, "Quaternion", StringComparison.Ordinal) || string.Equals(cleaned, "UnityEngine.Quaternion", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::UnityEngine.Quaternion";
                writeMethodName = "WriteQuaternion";
                readMethodName = "ReadQuaternion";
                return true;
            }

            if (string.Equals(cleaned, "Rect", StringComparison.Ordinal) || string.Equals(cleaned, "UnityEngine.Rect", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::UnityEngine.Rect";
                writeMethodName = "WriteRect";
                readMethodName = "ReadRect";
                return true;
            }

            if (string.Equals(cleaned, "Bounds", StringComparison.Ordinal) || string.Equals(cleaned, "UnityEngine.Bounds", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::UnityEngine.Bounds";
                writeMethodName = "WriteBounds";
                readMethodName = "ReadBounds";
                return true;
            }

            return false;
        }

        private static bool TryResolveArrayFieldType(
            string cleaned,
            string declaringNamespace,
            Dictionary<string, SerializableTypeBinding> jsonTypeBySimpleName,
            Dictionary<string, SerializableTypeBinding> jsonTypeByFullName,
            out string csharpTypeExpr,
            out string writeMethodName,
            out string readMethodName)
        {
            csharpTypeExpr = string.Empty;
            writeMethodName = string.Empty;
            readMethodName = string.Empty;

            string elem = cleaned.Substring(0, cleaned.Length - 2).Trim();
            if (elem.Contains('[', StringComparison.Ordinal))
            {
                return false;
            }

            if (string.Equals(elem, "int", StringComparison.Ordinal) || string.Equals(elem, "Int32", StringComparison.Ordinal))
            {
                csharpTypeExpr = "int[]";
                writeMethodName = "WriteIntList";
                readMethodName = "ReadIntArray";
                return true;
            }

            if (string.Equals(elem, "float", StringComparison.Ordinal) || string.Equals(elem, "Single", StringComparison.Ordinal))
            {
                csharpTypeExpr = "float[]";
                writeMethodName = "WriteFloatList";
                readMethodName = "ReadFloatArray";
                return true;
            }

            if (string.Equals(elem, "bool", StringComparison.Ordinal) || string.Equals(elem, "Boolean", StringComparison.Ordinal))
            {
                csharpTypeExpr = "bool[]";
                writeMethodName = "WriteBoolList";
                readMethodName = "ReadBoolArray";
                return true;
            }

            if (string.Equals(elem, "string", StringComparison.Ordinal) || string.Equals(elem, "String", StringComparison.Ordinal))
            {
                csharpTypeExpr = "string[]";
                writeMethodName = "WriteStringList";
                readMethodName = "ReadStringArray";
                return true;
            }

            if (TryResolveCustomJsonType(elem, declaringNamespace, jsonTypeBySimpleName, jsonTypeByFullName, out string elemFull))
            {
                csharpTypeExpr = elemFull + "[]";
                writeMethodName = "WriteNestedList<" + elemFull + ">";
                readMethodName = "ReadNestedArray<" + elemFull + ">";
                return true;
            }

            return false;
        }

        private static bool TryResolveListFieldType(
            string cleaned,
            string declaringNamespace,
            Dictionary<string, SerializableTypeBinding> jsonTypeBySimpleName,
            Dictionary<string, SerializableTypeBinding> jsonTypeByFullName,
            out string csharpTypeExpr,
            out string writeMethodName,
            out string readMethodName)
        {
            csharpTypeExpr = string.Empty;
            writeMethodName = string.Empty;
            readMethodName = string.Empty;

            int openAngle = cleaned.IndexOf('<', StringComparison.Ordinal);
            string elem = cleaned.Substring(openAngle + 1, cleaned.Length - openAngle - 2).Trim();
            if (elem.Contains('<', StringComparison.Ordinal) || elem.Contains('[', StringComparison.Ordinal))
            {
                return false;
            }

            if (string.Equals(elem, "int", StringComparison.Ordinal) || string.Equals(elem, "Int32", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::System.Collections.Generic.List<int>";
                writeMethodName = "WriteIntList";
                readMethodName = "ReadIntList";
                return true;
            }

            if (string.Equals(elem, "float", StringComparison.Ordinal) || string.Equals(elem, "Single", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::System.Collections.Generic.List<float>";
                writeMethodName = "WriteFloatList";
                readMethodName = "ReadFloatList";
                return true;
            }

            if (string.Equals(elem, "bool", StringComparison.Ordinal) || string.Equals(elem, "Boolean", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::System.Collections.Generic.List<bool>";
                writeMethodName = "WriteBoolList";
                readMethodName = "ReadBoolList";
                return true;
            }

            if (string.Equals(elem, "string", StringComparison.Ordinal) || string.Equals(elem, "String", StringComparison.Ordinal))
            {
                csharpTypeExpr = "global::System.Collections.Generic.List<string>";
                writeMethodName = "WriteStringList";
                readMethodName = "ReadStringList";
                return true;
            }

            if (TryResolveCustomJsonType(elem, declaringNamespace, jsonTypeBySimpleName, jsonTypeByFullName, out string elemFull))
            {
                csharpTypeExpr = "global::System.Collections.Generic.List<" + elemFull + ">";
                writeMethodName = "WriteNestedList<" + elemFull + ">";
                readMethodName = "ReadNestedList<" + elemFull + ">";
                return true;
            }

            return false;
        }

        private static bool TryResolveCustomJsonType(
            string rawTypeName,
            string declaringNamespace,
            Dictionary<string, SerializableTypeBinding> jsonTypeBySimpleName,
            Dictionary<string, SerializableTypeBinding> jsonTypeByFullName,
            out string globalFullName)
        {
            globalFullName = string.Empty;
            if (jsonTypeByFullName.TryGetValue(rawTypeName, out SerializableTypeBinding? exactFull))
            {
                globalFullName = "global::" + exactFull.FullTypeName;
                return true;
            }

            if (!string.IsNullOrEmpty(declaringNamespace))
            {
                string scopedCandidate = declaringNamespace + "." + rawTypeName;
                if (jsonTypeByFullName.TryGetValue(scopedCandidate, out SerializableTypeBinding? scopedMatch))
                {
                    globalFullName = "global::" + scopedMatch.FullTypeName;
                    return true;
                }
            }

            if (jsonTypeBySimpleName.TryGetValue(rawTypeName, out SerializableTypeBinding? simpleMatch))
            {
                globalFullName = "global::" + simpleMatch.FullTypeName;
                return true;
            }

            return false;
        }

        private sealed class SourceFileModel
        {
            internal string FilePath = string.Empty;

            internal string NamespaceName = string.Empty;

            internal List<SourceTypeModel> Types { get; } = new List<SourceTypeModel>();

            internal List<(string Library, string Method, int Line)> DllImports { get; } =
                new List<(string Library, string Method, int Line)>();

            internal static SourceFileModel Parse(string activeSource, string filePath)
            {
                SourceFileModel model = new SourceFileModel { FilePath = filePath };
                SyntaxNode root = CSharpSyntaxTree.ParseText(activeSource).GetRoot();
                Dictionary<string, SourceTypeModel> typesByDottedName =
                    new Dictionary<string, SourceTypeModel>(StringComparer.Ordinal);

                foreach (SyntaxNode node in root.DescendantNodes())
                {
                    switch (node)
                    {
                        case BaseNamespaceDeclarationSyntax namespaceDeclaration when model.NamespaceName.Length == 0:
                            model.NamespaceName = namespaceDeclaration.Name.ToString();
                            break;
                        case TypeDeclarationSyntax typeDeclaration
                            when typeDeclaration is ClassDeclarationSyntax || typeDeclaration is StructDeclarationSyntax:
                            MergeTypeDeclaration(model, typesByDottedName, typeDeclaration);
                            break;
                        case BaseMethodDeclarationSyntax methodDeclaration:
                            CollectDllImport(model, methodDeclaration.AttributeLists, MethodName(methodDeclaration), methodDeclaration.SyntaxTree);
                            break;
                        case DelegateDeclarationSyntax delegateDeclaration:
                            CollectDllImport(model, delegateDeclaration.AttributeLists, delegateDeclaration.Identifier.Text, delegateDeclaration.SyntaxTree);
                            break;
                    }
                }

                return model;
            }

            private static string MethodName(BaseMethodDeclarationSyntax method)
            {
                switch (method)
                {
                    case MethodDeclarationSyntax methodDeclaration:
                        return methodDeclaration.Identifier.Text;
                    case ConstructorDeclarationSyntax constructorDeclaration:
                        return constructorDeclaration.Identifier.Text;
                    case OperatorDeclarationSyntax operatorDeclaration:
                        return "operator " + operatorDeclaration.OperatorToken.Text;
                    case DestructorDeclarationSyntax destructorDeclaration:
                        return destructorDeclaration.Identifier.Text;
                    default:
                        return string.Empty;
                }
            }

            private static void CollectDllImport(
                SourceFileModel model,
                SyntaxList<AttributeListSyntax> attributeLists,
                string memberName,
                SyntaxTree tree)
            {
                for (int a = 0; a < attributeLists.Count; a++)
                {
                    AttributeListSyntax list = attributeLists[a];
                    for (int k = 0; k < list.Attributes.Count; k++)
                    {
                        AttributeSyntax attribute = list.Attributes[k];
                        if (!IsAttributeNamed(attribute, "DllImport")
                            || attribute.ArgumentList == null
                            || attribute.ArgumentList.Arguments.Count == 0)
                        {
                            continue;
                        }

                        ExpressionSyntax argument = attribute.ArgumentList.Arguments[0].Expression;
                        if (!argument.IsKind(SyntaxKind.StringLiteralExpression))
                        {
                            continue;
                        }

                        string library = ((LiteralExpressionSyntax)argument).Token.ValueText;
                        int line = tree.GetLineSpan(list.Span).StartLinePosition.Line + 1;
                        model.DllImports.Add((library, memberName, line));
                    }
                }
            }
        }

        private sealed class SourceTypeModel
        {
            internal string Name = string.Empty;

            internal string DottedName = string.Empty;

            internal string NamespaceName = string.Empty;

            internal string FilePath = string.Empty;

            internal bool IsStruct { get; set; }

            internal bool IsAbstractOrStatic { get; set; }

            internal string? Accessibility { get; set; }

            internal bool HasSerializableAttribute { get; set; }

            internal string BaseListText = string.Empty;

            internal List<ScriptMethodSignature> MessageMethods { get; } = new List<ScriptMethodSignature>();

            internal List<string> AnimatorMethods { get; } = new List<string>();

            internal List<ScriptSerializedField> Fields { get; } = new List<ScriptSerializedField>();

            internal List<StaticAttributedMethodModel> StaticAttributedMethods { get; } =
                new List<StaticAttributedMethodModel>();
        }

        private sealed class StaticAttributedMethodModel
        {
            internal string Name = string.Empty;

            internal bool IsPublic { get; set; }

            internal bool ReturnsVoid { get; set; }

            internal List<AttributeSyntax> Attributes { get; } = new List<AttributeSyntax>();
        }

        private static void MergeTypeDeclaration(
            SourceFileModel model,
            Dictionary<string, SourceTypeModel> typesByDottedName,
            TypeDeclarationSyntax declaration)
        {
            string dottedName = DottedTypeName(declaration);
            if (!typesByDottedName.TryGetValue(dottedName, out SourceTypeModel? type))
            {
                type = new SourceTypeModel
                {
                    Name = declaration.Identifier.Text,
                    DottedName = dottedName,
                    NamespaceName = model.NamespaceName,
                    FilePath = model.FilePath,
                };
                typesByDottedName.Add(dottedName, type);
                model.Types.Add(type);
            }

            for (int i = 0; i < declaration.Modifiers.Count; i++)
            {
                SyntaxToken modifier = declaration.Modifiers[i];
                if (modifier.IsKind(SyntaxKind.AbstractKeyword) || modifier.IsKind(SyntaxKind.StaticKeyword))
                {
                    type.IsAbstractOrStatic = true;
                }

                if (type.Accessibility == null)
                {
                    switch (modifier.Kind())
                    {
                        case SyntaxKind.PublicKeyword:
                            type.Accessibility = "public";
                            break;
                        case SyntaxKind.InternalKeyword:
                            type.Accessibility = "internal";
                            break;
                        case SyntaxKind.PrivateKeyword:
                            type.Accessibility = "private";
                            break;
                        case SyntaxKind.ProtectedKeyword:
                            type.Accessibility = "protected";
                            break;
                    }
                }
            }

            type.IsStruct = declaration is StructDeclarationSyntax;
            if (HasAttributeNamed(declaration.AttributeLists, "Serializable"))
            {
                type.HasSerializableAttribute = true;
            }

            type.BaseListText = BaseListToText(declaration);
            CollectMessageMethods(type, declaration);
            CollectAnimatorMethods(type, declaration);
            CollectFields(type, declaration);
            CollectStaticAttributedMethods(type, declaration);
        }

        private static string DottedTypeName(TypeDeclarationSyntax declaration)
        {
            string name = declaration.Identifier.Text;
            SyntaxNode? parent = declaration.Parent;
            while (parent is TypeDeclarationSyntax parentType)
            {
                name = parentType.Identifier.Text + "." + name;
                parent = parentType.Parent;
            }

            return name;
        }

        private static string BaseListToText(TypeDeclarationSyntax declaration)
        {
            // Generic types report an empty base list: the previous parser could
            // not see past the type parameter list, and Unity disallows generic
            // MonoBehaviour scripts, so nothing downstream may inherit them.
            if (declaration.TypeParameterList != null || declaration.BaseList == null)
            {
                return string.Empty;
            }

            return declaration.BaseList.Types.ToString();
        }

        private static void CollectMessageMethods(SourceTypeModel type, TypeDeclarationSyntax declaration)
        {
            foreach (MemberDeclarationSyntax member in declaration.Members)
            {
                if (!(member is MethodDeclarationSyntax method)
                    || method.TypeParameterList != null
                    || method.Modifiers.Any(SyntaxKind.OverrideKeyword)
                    || (method.Body == null && method.ExpressionBody == null))
                {
                    continue;
                }

                string returnType = method.ReturnType.ToString();
                if (!string.Equals(returnType, "void", StringComparison.Ordinal)
                    && !string.Equals(returnType, "IEnumerator", StringComparison.Ordinal)
                    && !string.Equals(returnType, "System.Collections.IEnumerator", StringComparison.Ordinal))
                {
                    continue;
                }

                string methodName = method.Identifier.Text;
                if (ReservedMethodNames.Contains(methodName))
                {
                    continue;
                }

                bool isPublic = method.Modifiers.Any(SyntaxKind.PublicKeyword);
                SeparatedSyntaxList<ParameterSyntax> parameters = method.ParameterList.Parameters;
                if (parameters.Count == 0)
                {
                    type.MessageMethods.Add(new ScriptMethodSignature(methodName, isPublic, Array.Empty<string>(), true));
                    continue;
                }

                if (parameters.Count > 3 || (parameters.Count > 1 && !IsAnimatorMessageName(methodName)))
                {
                    continue;
                }

                List<string>? parameterTypes = ReadParameterTypes(parameters);
                if (parameterTypes == null)
                {
                    continue;
                }

                type.MessageMethods.Add(new ScriptMethodSignature(methodName, isPublic, parameterTypes, true));
            }
        }

        private static List<string>? ReadParameterTypes(SeparatedSyntaxList<ParameterSyntax> parameters)
        {
            List<string> parameterTypes = new List<string>();
            for (int index = 0; index < parameters.Count; index++)
            {
                ParameterSyntax parameter = parameters[index];
                if (parameter.Type == null
                    || parameter.Modifiers.Any(SyntaxKind.RefKeyword)
                    || parameter.Modifiers.Any(SyntaxKind.OutKeyword)
                    || parameter.Modifiers.Any(SyntaxKind.InKeyword)
                    || parameter.Modifiers.Any(SyntaxKind.ParamsKeyword))
                {
                    return null;
                }

                string parameterType = parameter.Type.ToString();
                if (parameterType.EndsWith('?'))
                {
                    parameterType = parameterType.Substring(0, parameterType.Length - 1).Trim();
                }

                if (parameterType.Length == 0)
                {
                    return null;
                }

                parameterTypes.Add(parameterType);
            }

            return parameterTypes;
        }

        // Animator messages use fixed multi-argument signatures; the generic
        // zero/one-argument dispatch cannot carry them and reflection is banned.
        private static readonly string[] AnimatorSignatures =
        {
            "OnStateEnter(Animator,AnimatorStateInfo,int)",
            "OnStateUpdate(Animator,AnimatorStateInfo,int)",
            "OnStateExit(Animator,AnimatorStateInfo,int)",
            "OnStateMachineEnter(string,int)",
            "OnStateMachineExit(string,int)",
            "OnAnimatorIK(int)",
            "OnAnimatorMove()",
        };

        private static void CollectAnimatorMethods(SourceTypeModel type, TypeDeclarationSyntax declaration)
        {
            HashSet<string> collected = new HashSet<string>(StringComparer.Ordinal);
            foreach (MemberDeclarationSyntax member in declaration.Members)
            {
                if (!(member is MethodDeclarationSyntax method) || method.TypeParameterList != null)
                {
                    continue;
                }

                string methodName = method.Identifier.Text;
                if (collected.Add(methodName) && Array.IndexOf(AnimatorSignatures, SignatureText(method)) >= 0)
                {
                    type.AnimatorMethods.Add(methodName);
                }
            }
        }

        private static string SignatureText(MethodDeclarationSyntax method)
        {
            SeparatedSyntaxList<ParameterSyntax> parameters = method.ParameterList.Parameters;
            string[] parameterTypes = new string[parameters.Count];
            for (int i = 0; i < parameters.Count; i++)
            {
                parameterTypes[i] = parameters[i].Type?.ToString().Trim() ?? string.Empty;
            }

            return method.Identifier.Text + "(" + string.Join(",", parameterTypes) + ")";
        }

        private static void CollectFields(SourceTypeModel type, TypeDeclarationSyntax declaration)
        {
            foreach (MemberDeclarationSyntax member in declaration.Members)
            {
                if (!(member is FieldDeclarationSyntax field))
                {
                    continue;
                }

                if (field.Modifiers.Any(SyntaxKind.StaticKeyword)
                    || field.Modifiers.Any(SyntaxKind.ConstKeyword)
                    || field.Modifiers.Any(SyntaxKind.ReadOnlyKeyword))
                {
                    continue;
                }

                if (HasAttributeNamed(field.AttributeLists, "NonSerialized"))
                {
                    continue;
                }

                bool isPublic = field.Modifiers.Any(SyntaxKind.PublicKeyword);
                bool hasSerializeField = HasAttributeNamed(field.AttributeLists, "SerializeField");
                if (!isPublic && !hasSerializeField)
                {
                    continue;
                }

                string fieldType = field.Declaration.Type.ToString();
                SeparatedSyntaxList<VariableDeclaratorSyntax> variables = field.Declaration.Variables;
                for (int i = 0; i < variables.Count; i++)
                {
                    type.Fields.Add(new ScriptSerializedField(variables[i].Identifier.Text, fieldType, isPublic, hasSerializeField));
                }
            }
        }

        private static void CollectStaticAttributedMethods(SourceTypeModel type, TypeDeclarationSyntax declaration)
        {
            foreach (MemberDeclarationSyntax member in declaration.Members)
            {
                if (!(member is MethodDeclarationSyntax method)
                    || !method.Modifiers.Any(SyntaxKind.StaticKeyword)
                    || method.ParameterList.Parameters.Count != 0
                    || method.AttributeLists.Count == 0)
                {
                    continue;
                }

                StaticAttributedMethodModel attributedMethod = new StaticAttributedMethodModel
                {
                    Name = method.Identifier.Text,
                    IsPublic = method.Modifiers.Any(SyntaxKind.PublicKeyword),
                    ReturnsVoid = string.Equals(method.ReturnType.ToString(), "void", StringComparison.Ordinal),
                };
                for (int a = 0; a < method.AttributeLists.Count; a++)
                {
                    SeparatedSyntaxList<AttributeSyntax> attributes = method.AttributeLists[a].Attributes;
                    for (int k = 0; k < attributes.Count; k++)
                    {
                        attributedMethod.Attributes.Add(attributes[k]);
                    }
                }

                type.StaticAttributedMethods.Add(attributedMethod);
            }
        }

        private static bool IsAttributeNamed(AttributeSyntax attribute, string simpleName)
        {
            string name = attribute.Name.ToString();
            int lastDot = name.LastIndexOf('.');
            if (lastDot >= 0)
            {
                name = name.Substring(lastDot + 1);
            }

            return string.Equals(name, simpleName, StringComparison.Ordinal)
                || string.Equals(name, simpleName + "Attribute", StringComparison.Ordinal);
        }

        private static bool HasAttributeNamed(SyntaxList<AttributeListSyntax> attributeLists, string simpleName)
        {
            for (int a = 0; a < attributeLists.Count; a++)
            {
                SeparatedSyntaxList<AttributeSyntax> attributes = attributeLists[a].Attributes;
                for (int k = 0; k < attributes.Count; k++)
                {
                    if (IsAttributeNamed(attributes[k], simpleName))
                    {
                        return true;
                    }
                }
            }

            return false;
        }

        private static AttributeSyntax? FindAttribute(IReadOnlyList<AttributeSyntax> attributes, string simpleName)
        {
            for (int i = 0; i < attributes.Count; i++)
            {
                if (IsAttributeNamed(attributes[i], simpleName))
                {
                    return attributes[i];
                }
            }

            return null;
        }


        public static string GenerateInstrumentedScriptSource(
            string sourceText,
            string scriptPath,
            bool debuggingEnabled,
            HashSet<string>? defines = null)
        {
            if (!debuggingEnabled || string.IsNullOrEmpty(sourceText))
            {
                return sourceText;
            }

            CSharpParseOptions parseOptions = new CSharpParseOptions(LanguageVersion.CSharp9);
            if (defines != null && defines.Count > 0)
            {
                parseOptions = parseOptions.WithPreprocessorSymbols(defines);
            }

            SyntaxNode root = CSharpSyntaxTree.ParseText(sourceText, parseOptions).GetRoot();
            InstrumentingRewriter rewriter = new InstrumentingRewriter(scriptPath ?? string.Empty);
            SyntaxNode rewritten = rewriter.Visit(root) ?? root;
            return rewritten.ToFullString();
        }

        private sealed class InstrumentingRewriter : CSharpSyntaxRewriter
        {
            private readonly string _scriptPath;

            public InstrumentingRewriter(string scriptPath)
            {
                _scriptPath = scriptPath;
            }

            public override SyntaxNode? VisitMethodDeclaration(MethodDeclarationSyntax node)
            {
                MethodDeclarationSyntax visited = (MethodDeclarationSyntax)base.VisitMethodDeclaration(node)!;
                if (visited.Body == null || visited.ReturnType is RefTypeSyntax)
                {
                    return visited;
                }
                return visited.WithBody(WrapBody(visited.Body));
            }

            public override SyntaxNode? VisitConstructorDeclaration(ConstructorDeclarationSyntax node)
            {
                ConstructorDeclarationSyntax visited = (ConstructorDeclarationSyntax)base.VisitConstructorDeclaration(node)!;
                if (visited.Body == null)
                {
                    return visited;
                }
                return visited.WithBody(WrapBody(visited.Body));
            }

            public override SyntaxNode? VisitBlock(BlockSyntax node)
            {
                BlockSyntax rewritten = (BlockSyntax)base.VisitBlock(node)!;
                MethodScope? scope = FindScope(node);
                if (scope == null)
                {
                    return rewritten;
                }

                List<string> names = new List<string>(scope.Parameters);
                names.AddRange(CollectEnclosingLocals(node));
                List<StatementSyntax> statements = new List<StatementSyntax>();
                for (int i = 0; i < node.Statements.Count; i++)
                {
                    StatementSyntax original = node.Statements[i];
                    statements.Add(BuildProbe(original, scope.MethodName, names));
                    statements.Add(rewritten.Statements[i]);
                    names.AddRange(DeclaredLocals(original));
                }

                return rewritten.WithStatements(SyntaxFactory.List<StatementSyntax>(statements));
            }

            private StatementSyntax BuildProbe(StatementSyntax statement, string methodName, IReadOnlyList<string> names)
            {
                int line = statement.GetLocation().GetLineSpan().StartLinePosition.Line + 1;
                List<string> unique = UniqueNames(names);
                string nameArguments = string.Join(", ", unique.ConvertAll(name => SyntaxFactory.Literal(name).ToFullString()));
                string valueArguments = string.Join(", ", unique.ConvertAll(EscapeIdentifier));
                string text = "Unitas.Debugging.DebugAgent.Hit("
                    + SyntaxFactory.Literal(_scriptPath).ToFullString()
                    + ", "
                    + line.ToString(CultureInfo.InvariantCulture)
                    + ", "
                    + SyntaxFactory.Literal(methodName).ToFullString()
                    + ", new string[] { "
                    + nameArguments
                    + " }, new object[] { "
                    + valueArguments
                    + " });";
                StatementSyntax probe = SyntaxFactory.ParseStatement(text);

                SyntaxTriviaList leading = statement.GetLeadingTrivia();
                SyntaxTrivia indentation = default;
                if (leading.Count > 0 && leading[leading.Count - 1].IsKind(SyntaxKind.WhitespaceTrivia))
                {
                    indentation = leading[leading.Count - 1];
                    leading = leading.RemoveAt(leading.Count - 1);
                }

                return probe
                    .WithLeadingTrivia(leading.Add(indentation))
                    .WithTrailingTrivia(SyntaxFactory.TriviaList(SyntaxFactory.ElasticCarriageReturnLineFeed, indentation));
            }

            private static BlockSyntax WrapBody(BlockSyntax body)
            {
                SyntaxTrivia indentation = GetIndentation(body.Statements.Count > 0 ? body.Statements[0] : null);
                StatementSyntax enter = SyntaxFactory.ParseStatement("Unitas.Debugging.DebugAgent.EnterFrame();")
                    .WithLeadingTrivia(SyntaxFactory.TriviaList(indentation))
                    .WithTrailingTrivia(SyntaxFactory.TriviaList(SyntaxFactory.ElasticCarriageReturnLineFeed));
                BlockSyntax tryBody = body.WithStatements(body.Statements.Insert(0, enter));
                BlockSyntax finallyBody = SyntaxFactory.Block(
                    SyntaxFactory.ParseStatement("Unitas.Debugging.DebugAgent.LeaveFrame();"));
                TryStatementSyntax tryStatement = SyntaxFactory.TryStatement(
                    tryBody,
                    SyntaxFactory.List<CatchClauseSyntax>(),
                    SyntaxFactory.FinallyClause(finallyBody));
                return SyntaxFactory.Block(tryStatement).WithTriviaFrom(body);
            }

            private static MethodScope? FindScope(BlockSyntax block)
            {
                for (SyntaxNode? current = block.Parent; current != null; current = current.Parent)
                {
                    if (current is MethodDeclarationSyntax method)
                    {
                        return new MethodScope(
                            BuildMemberName(method, method.Identifier.Text),
                            CollectParameters(method.ParameterList.Parameters));
                    }
                    if (current is ConstructorDeclarationSyntax constructor)
                    {
                        return new MethodScope(
                            BuildMemberName(constructor, constructor.Identifier.Text),
                            CollectParameters(constructor.ParameterList.Parameters));
                    }
                }

                return null;
            }

            private static string BuildMemberName(SyntaxNode member, string memberName)
            {
                List<string> parts = new List<string>();
                for (SyntaxNode? current = member.Parent; current != null; current = current.Parent)
                {
                    if (current is NamespaceDeclarationSyntax namespaceDeclaration)
                    {
                        parts.Insert(0, namespaceDeclaration.Name.ToString());
                    }
                    else if (current is FileScopedNamespaceDeclarationSyntax fileScoped)
                    {
                        parts.Insert(0, fileScoped.Name.ToString());
                    }
                    else if (current is TypeDeclarationSyntax type)
                    {
                        parts.Insert(0, type.Identifier.Text);
                    }
                }

                parts.Add(memberName);
                return string.Join(".", parts);
            }

            private static List<string> CollectParameters(SeparatedSyntaxList<ParameterSyntax> parameters)
            {
                List<string> names = new List<string>();
                for (int i = 0; i < parameters.Count; i++)
                {
                    ParameterSyntax parameter = parameters[i];
                    if (parameter.Modifiers.Any(SyntaxKind.OutKeyword))
                    {
                        continue;
                    }
                    names.Add(parameter.Identifier.Text);
                }

                return names;
            }

            private static List<string> CollectEnclosingLocals(BlockSyntax block)
            {
                List<string> names = new List<string>();
                for (SyntaxNode? current = block.Parent; current != null; current = current.Parent)
                {
                    if (current is MethodDeclarationSyntax || current is ConstructorDeclarationSyntax)
                    {
                        break;
                    }
                    if (current is not BlockSyntax outer)
                    {
                        continue;
                    }
                    SyntaxNode pathChild = FindPathChild(outer, block);
                    for (int i = 0; i < outer.Statements.Count; i++)
                    {
                        StatementSyntax statement = outer.Statements[i];
                        if (ReferenceEquals(statement, pathChild))
                        {
                            break;
                        }
                        names.AddRange(DeclaredLocals(statement));
                    }
                }

                return names;
            }

            private static SyntaxNode FindPathChild(BlockSyntax outer, SyntaxNode inner)
            {
                SyntaxNode current = inner;
                while (current.Parent != null && !ReferenceEquals(current.Parent, outer))
                {
                    current = current.Parent;
                }

                return current;
            }

            private static List<string> DeclaredLocals(StatementSyntax statement)
            {
                List<string> names = new List<string>();
                if (statement is LocalDeclarationStatementSyntax local)
                {
                    SeparatedSyntaxList<VariableDeclaratorSyntax> variables = local.Declaration.Variables;
                    for (int i = 0; i < variables.Count; i++)
                    {
                        if (variables[i].Initializer != null)
                        {
                            names.Add(variables[i].Identifier.Text);
                        }
                    }
                }

                return names;
            }

            private static List<string> UniqueNames(IReadOnlyList<string> names)
            {
                List<string> unique = new List<string>();
                HashSet<string> seen = new HashSet<string>(StringComparer.Ordinal);
                for (int i = names.Count - 1; i >= 0; i--)
                {
                    if (seen.Add(names[i]))
                    {
                        unique.Add(names[i]);
                    }
                }

                unique.Reverse();
                return unique;
            }

            private static string EscapeIdentifier(string name)
            {
                return SyntaxFacts.GetKeywordKind(name) != SyntaxKind.None ? "@" + name : name;
            }

            private static SyntaxTrivia GetIndentation(SyntaxNode? node)
            {
                if (node == null)
                {
                    return default;
                }
                SyntaxTriviaList leading = node.GetLeadingTrivia();
                if (leading.Count > 0 && leading[leading.Count - 1].IsKind(SyntaxKind.WhitespaceTrivia))
                {
                    return leading[leading.Count - 1];
                }

                return default;
            }
        }

        private sealed class MethodScope
        {
            public MethodScope(string methodName, List<string> parameters)
            {
                MethodName = methodName;
                Parameters = parameters;
            }

            public string MethodName { get; }

            public List<string> Parameters { get; }
        }
    }
}
