using System;
using System.Collections.Generic;
using System.IO;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Unitas.Scripting;

namespace Unitas.Bridge.Tests
{
    // Adversarial-but-valid C# sources for the Roslyn-based script analyzer.
    // These pin the parsed model (dll imports, message methods, runtime-init
    // and editor-callable methods, serialized fields) and the generated glue
    // against shapes the old line/regex parser mishandled.
    public static class AdversarialSourceAnalysisTests
    {
        public static void Run()
        {
            TestCommentAndStringMethodLookalikesAreIgnored();
            TestNestedClassMessageMethods();
            TestGenericMonoBehaviourIsNotAScript();
            TestExpressionBodiedMembers();
            TestMultiLineAttributes();
            TestFieldDeclarationSplitAcrossLines();
            TestDllImportOnPartialMethod();
        }

        private static void TestCommentAndStringMethodLookalikesAreIgnored()
        {
            string path = WriteTemp(
                "CommentProbe.cs",
                "using UnityEngine;\n"
                + "using System.Runtime.InteropServices;\n"
                + "\n"
                + "public class CommentProbe : MonoBehaviour\n"
                + "{\n"
                + "    // void GhostInComment() { }\n"
                + "    /* private void GhostInBlockComment() { } */\n"
                + "    private string tooltip = \"public void GhostInString() { }\";\n"
                + "    // [DllImport(\"ghost.dll\")] private static extern int GhostImport();\n"
                + "\n"
                + "    private void Update()\n"
                + "    {\n"
                + "    }\n"
                + "}\n");
            try
            {
                List<ScriptGuidBinding> bindings = DiscoverBindings(path, "00000000000000000000000000000001");
                Check.Equal("comment probe yields one binding", 1, bindings.Count);
                ScriptGuidBinding binding = bindings[0];
                Check.Equal("comment probe class name", "CommentProbe", binding.ClassName);
                Check.Equal("comment probe method count", 1, binding.Methods.Count);
                Check.Equal("comment probe only real Update is parsed", "Update", binding.Methods[0].Name);
                Check.That("comment probe Update is private", !binding.Methods[0].IsPublic);

                string glue = ScriptAnalyzerAndGlueGenerator.GenerateGlueSource(bindings);
                Check.That("glue dispatches Update", glue.Contains("case \"Update\"", StringComparison.Ordinal));
                Check.That("glue has no comment ghost", !glue.Contains("GhostInComment", StringComparison.Ordinal));
                Check.That("glue has no block comment ghost", !glue.Contains("GhostInBlockComment", StringComparison.Ordinal));
                Check.That("glue has no string ghost", !glue.Contains("GhostInString", StringComparison.Ordinal));

                List<ParsedDllImportCall> imports = ScriptAnalyzerAndGlueGenerator.ScanDllImports(path, new HashSet<string>());
                Check.Equal("comment probe dll import scan finds none", 0, imports.Count);
            }
            finally
            {
                File.Delete(path);
            }
        }

        private static void TestNestedClassMessageMethods()
        {
            string path = WriteTemp(
                "NestedChild.cs",
                "using UnityEngine;\n"
                + "\n"
                + "public class NestedHolder\n"
                + "{\n"
                + "    private void Update()\n"
                + "    {\n"
                + "    }\n"
                + "\n"
                + "    public class NestedChild : MonoBehaviour\n"
                + "    {\n"
                + "        private void Update()\n"
                + "        {\n"
                + "        }\n"
                + "\n"
                + "        public void OnChildMessage(int amount)\n"
                + "        {\n"
                + "        }\n"
                + "    }\n"
                + "}\n");
            try
            {
                List<ScriptGuidBinding> bindings = DiscoverBindings(path, "00000000000000000000000000000002");
                Check.Equal("nested probe yields one binding", 1, bindings.Count);
                ScriptGuidBinding binding = bindings[0];
                Check.Equal("nested probe binding is the MonoBehaviour", "NestedChild", binding.ClassName);
                Check.Equal("nested probe method count", 2, binding.Methods.Count);

                ScriptMethodSignature? update = FindMethod(binding.Methods, "Update");
                Check.That("nested probe has Update", update != null);
                ScriptMethodSignature? child = FindMethod(binding.Methods, "OnChildMessage");
                Check.That("nested probe has OnChildMessage", child != null);
                if (child != null)
                {
                    Check.Equal("nested probe OnChildMessage arity", 1, child.ParameterCount);
                    Check.Equal("nested probe OnChildMessage param type", "int", child.ParameterType ?? string.Empty);
                }

                string glue = ScriptAnalyzerAndGlueGenerator.GenerateGlueSource(bindings);
                Check.That("glue dispatches nested Update", glue.Contains("case \"Update\"", StringComparison.Ordinal));
                Check.That("glue dispatches OnChildMessage", glue.Contains("case \"OnChildMessage\"", StringComparison.Ordinal));
                Check.That("glue does not nest holder handler", !glue.Contains("NestedHolder\"", StringComparison.Ordinal));
                Check.That(
                    "nested binding FullTypeName carries the containing chain",
                    string.Equals(binding.FullTypeName, "NestedHolder.NestedChild", StringComparison.Ordinal));
                Check.That(
                    "nested glue handler targets the nested type",
                    glue.Contains("global::NestedHolder.NestedChild", StringComparison.Ordinal));
                Check.That(
                    "nested glue never references the simple name as a type",
                    !glue.Contains("global::NestedChild", StringComparison.Ordinal));
                Check.That(
                    "glue generated from the nested binding compiles with the fixture",
                    GlueAndFixtureCompile(glue, File.ReadAllText(path)));
            }
            finally
            {
                File.Delete(path);
            }
        }

        private static void TestGenericMonoBehaviourIsNotAScript()
        {
            string path = WriteTemp(
                "GenericProbe.cs",
                "using UnityEngine;\n"
                + "\n"
                + "public class GenericProbe<T> : MonoBehaviour\n"
                + "{\n"
                + "    private void Update()\n"
                + "    {\n"
                + "    }\n"
                + "}\n");
            try
            {
                List<ScriptGuidBinding> bindings = DiscoverBindings(path, "00000000000000000000000000000003");
                Check.Equal("generic MonoBehaviour yields no script binding", 0, bindings.Count);
            }
            finally
            {
                File.Delete(path);
            }
        }

        private static void TestExpressionBodiedMembers()
        {
            string path = WriteTemp(
                "ExpressionProbe.cs",
                "using UnityEngine;\n"
                + "\n"
                + "public class ExpressionProbe : MonoBehaviour\n"
                + "{\n"
                + "    [SerializeField]\n"
                + "    private int score = 1;\n"
                + "\n"
                + "    public int Score => score;\n"
                + "\n"
                + "    private void Update() => score++;\n"
                + "\n"
                + "    private void OnValue(float delta) => score += (int)delta;\n"
                + "}\n");
            try
            {
                List<ScriptGuidBinding> bindings = DiscoverBindings(path, "00000000000000000000000000000004");
                Check.Equal("expression probe yields one binding", 1, bindings.Count);
                ScriptGuidBinding binding = bindings[0];

                Check.Equal("expression probe method count", 2, binding.Methods.Count);
                Check.That("expression probe has Update", FindMethod(binding.Methods, "Update") != null);
                ScriptMethodSignature? onValue = FindMethod(binding.Methods, "OnValue");
                Check.That("expression probe has OnValue", onValue != null);
                if (onValue != null)
                {
                    Check.Equal("expression probe OnValue arity", 1, onValue.ParameterCount);
                    Check.Equal("expression probe OnValue param type", "float", onValue.ParameterType ?? string.Empty);
                }

                Check.That("expression-bodied property is not a method", FindMethod(binding.Methods, "Score") == null);
                Check.Equal("expression probe field count", 1, binding.SerializedFields.Count);
                if (binding.SerializedFields.Count == 1)
                {
                    ScriptSerializedField field = binding.SerializedFields[0];
                    Check.Equal("expression probe field name", "score", field.Name);
                    Check.Equal("expression probe field type", "int", field.TypeName);
                    Check.That("expression probe field is private", !field.IsPublic);
                    Check.That("expression probe field is serialized", field.HasSerializeField);
                }

                string glue = ScriptAnalyzerAndGlueGenerator.GenerateGlueSource(bindings);
                Check.That("glue dispatches expression-bodied Update", glue.Contains("case \"Update\"", StringComparison.Ordinal));
                Check.That("glue uses one-arg accessor for OnValue", glue.Contains("float arg", StringComparison.Ordinal));
                Check.That("glue has no Score case", !glue.Contains("case \"Score\"", StringComparison.Ordinal));
            }
            finally
            {
                File.Delete(path);
            }
        }

        private static void TestMultiLineAttributes()
        {
            string path = WriteTemp(
                "MultiLineInit.cs",
                "using UnityEngine;\n"
                + "\n"
                + "public static class MultiLineInitProbe\n"
                + "{\n"
                + "    [RuntimeInitializeOnLoadMethod(\n"
                + "        UnityEngine.RuntimeInitializeLoadType.BeforeSceneLoad)]\n"
                + "    public static void OnBeforeScene()\n"
                + "    {\n"
                + "    }\n"
                + "\n"
                + "    [RuntimeInitializeOnLoadMethod]\n"
                + "    public static void OnDefault()\n"
                + "    {\n"
                + "    }\n"
                + "\n"
                + "    [EditorCallableMethod]\n"
                + "    public static int ComputeAnswer() => 42;\n"
                + "}\n");
            try
            {
                List<RuntimeInitializeMethodBinding> init = ScriptAnalyzerAndGlueGenerator.DiscoverRuntimeInitializeMethodsForAssembly(
                    new[] { path },
                    new HashSet<string>());
                Check.Equal("multi-line attribute finds both runtime init methods", 2, init.Count);
                if (init.Count == 2)
                {
                    Check.Equal("multi-line attribute method name", "OnBeforeScene", init[0].MethodName);
                    Check.Equal("multi-line attribute load type", "BeforeSceneLoad", init[0].LoadTypeName);
                    Check.Equal("parameterless attribute method name", "OnDefault", init[1].MethodName);
                    Check.Equal("parameterless attribute load type", "AfterSceneLoad", init[1].LoadTypeName);
                }

                List<EditorCallableMethodBinding> editor = ScriptAnalyzerAndGlueGenerator.DiscoverEditorCallableMethodsForAssembly(
                    new[] { path },
                    new HashSet<string>());
                Check.Equal("editor callable found", 1, editor.Count);
                if (editor.Count == 1)
                {
                    Check.Equal("editor callable type", "MultiLineInitProbe", editor[0].FullTypeName);
                    Check.Equal("editor callable method", "ComputeAnswer", editor[0].MethodName);
                    Check.That("editor callable returns int", !editor[0].ReturnsVoid);
                }

                string glue = ScriptAnalyzerAndGlueGenerator.GenerateGlueSource(
                    Array.Empty<ScriptGuidBinding>(),
                    Array.Empty<SerializableTypeBinding>(),
                    init,
                    editor);
                Check.That("glue calls runtime init target", glue.Contains("global::MultiLineInitProbe.OnBeforeScene", StringComparison.Ordinal));
                Check.That("glue registers editor callable", glue.Contains("\"MultiLineInitProbe.ComputeAnswer\"", StringComparison.Ordinal));
            }
            finally
            {
                File.Delete(path);
            }
        }

        private static void TestFieldDeclarationSplitAcrossLines()
        {
            string path = WriteTemp(
                "SplitFieldProbe.cs",
                "using UnityEngine;\n"
                + "\n"
                + "public class SplitFieldProbe : MonoBehaviour\n"
                + "{\n"
                + "    [SerializeField]\n"
                + "    private int\n"
                + "        splitValue = 42;\n"
                + "\n"
                + "    public float speed\n"
                + "        = 1.5f;\n"
                + "}\n");
            try
            {
                List<ScriptGuidBinding> bindings = DiscoverBindings(path, "00000000000000000000000000000005");
                Check.Equal("split field probe yields one binding", 1, bindings.Count);
                ScriptGuidBinding binding = bindings[0];
                Check.Equal("split field probe field count", 2, binding.SerializedFields.Count);

                ScriptSerializedField? split = FindField(binding.SerializedFields, "splitValue");
                Check.That("splitValue parsed", split != null);
                if (split != null)
                {
                    Check.Equal("splitValue type", "int", split.TypeName);
                    Check.That("splitValue is private", !split.IsPublic);
                    Check.That("splitValue is serialized", split.HasSerializeField);
                }

                ScriptSerializedField? speed = FindField(binding.SerializedFields, "speed");
                Check.That("speed parsed", speed != null);
                if (speed != null)
                {
                    Check.Equal("speed type", "float", speed.TypeName);
                    Check.That("speed is public", speed.IsPublic);
                }

                List<SerializableTypeBinding> serializable = ScriptAnalyzerAndGlueGenerator.DiscoverSerializableTypesForAssembly(
                    "Assembly-CSharp",
                    new[] { path },
                    new HashSet<string>());
                Check.Equal("split field probe serializable type count", 1, serializable.Count);
                if (serializable.Count == 1)
                {
                    Check.Equal("split field probe serializable field count", 2, serializable[0].Fields.Count);
                }
            }
            finally
            {
                File.Delete(path);
            }
        }

        private static void TestDllImportOnPartialMethod()
        {
            string path = WriteTemp(
                "NativeProbe.cs",
                "using System.Runtime.InteropServices;\n"
                + "\n"
                + "public static partial class NativeProbe\n"
                + "{\n"
                + "    // [DllImport(\"ghost.dll\")] private static extern int GhostImport();\n"
                + "\n"
                + "    private string lure = \"[DllImport(\\\"fake.dll\\\")] static extern int Fake()\";\n"
                + "\n"
                + "    [DllImport(\"user32.dll\",\n"
                + "        EntryPoint = \"MessageBoxW\",\n"
                + "        CharSet = CharSet.Unicode)]\n"
                + "    private static extern partial int Show(int handle, string text, string caption, int type);\n"
                + "\n"
                + "    private static partial int Show(int handle, string text, string caption, int type) => 0;\n"
                + "}\n");
            try
            {
                List<ParsedDllImportCall> imports = ScriptAnalyzerAndGlueGenerator.ScanDllImports(path, new HashSet<string>());
                Check.Equal("partial method dll import scan finds one", 1, imports.Count);
                if (imports.Count == 1)
                {
                    Check.Equal("partial method dll import library", "user32.dll", imports[0].LibraryName);
                    Check.Equal("partial method dll import method", "Show", imports[0].MethodName);
                    Check.Equal("partial method dll import line", 9, imports[0].Line);
                    Check.Equal("partial method dll import path", path, imports[0].FilePath);
                }
            }
            finally
            {
                File.Delete(path);
            }
        }

        private static List<ScriptGuidBinding> DiscoverBindings(string path, string guid)
        {
            return ScriptAnalyzerAndGlueGenerator.DiscoverScriptBindingsForAssembly(
                "Assembly-CSharp",
                new[] { path },
                new HashSet<string>(),
                new Dictionary<string, string>(StringComparer.Ordinal)
                {
                    { Path.GetFullPath(path), guid },
                });
        }

        private static ScriptMethodSignature? FindMethod(IReadOnlyList<ScriptMethodSignature> methods, string name)
        {
            for (int i = 0; i < methods.Count; i++)
            {
                if (string.Equals(methods[i].Name, name, StringComparison.Ordinal))
                {
                    return methods[i];
                }
            }

            return null;
        }

        private static ScriptSerializedField? FindField(IReadOnlyList<ScriptSerializedField> fields, string name)
        {
            for (int i = 0; i < fields.Count; i++)
            {
                if (string.Equals(fields[i].Name, name, StringComparison.Ordinal))
                {
                    return fields[i];
                }
            }

            return null;
        }

        private static string WriteTemp(string fileName, string source)
        {
            string path = Path.Combine(
                Path.GetTempPath(),
                "unitas_adv_" + Guid.NewGuid().ToString("N") + "_" + fileName);
            File.WriteAllText(path, source);
            return path;
        }

        private static bool GlueAndFixtureCompile(string glueSource, string fixtureSource)
        {
            string bridgeDir = Path.Combine(
                AppContext.BaseDirectory,
            "..", "..", "..", "..", "Unitas.Bridge", "bin", "Release", "net8.0");
            string bridgeAssemblyPath = Path.GetFullPath(Path.Combine(bridgeDir, "Unitas.Bridge.dll"));
            string unityEnginePath = Path.GetFullPath(Path.Combine(bridgeDir, "UnityEngine.dll"));
            List<MetadataReference> references = new List<MetadataReference>();
            string objectBase = typeof(object).Assembly.Location;
            references.Add(MetadataReference.CreateFromFile(objectBase));
            string runtimeDir = Path.GetDirectoryName(objectBase) ?? string.Empty;
            foreach (string name in new[] { "System.Runtime.dll", "System.Runtime.Extensions.dll", "System.Collections.dll", "System.Linq.dll", "System.Console.dll", "netstandard.dll" })
            {
                string candidate = Path.Combine(runtimeDir, name);
                if (File.Exists(candidate))
                {
                    references.Add(MetadataReference.CreateFromFile(candidate));
                }
            }

            if (File.Exists(bridgeAssemblyPath))
            {
                references.Add(MetadataReference.CreateFromFile(bridgeAssemblyPath));
            }

            if (File.Exists(unityEnginePath))
            {
                references.Add(MetadataReference.CreateFromFile(unityEnginePath));
            }

            CSharpCompilation compilation = CSharpCompilation.Create(
                "unitas_adv_glue_proof",
                new[]
                {
                    CSharpSyntaxTree.ParseText(fixtureSource),
                    CSharpSyntaxTree.ParseText(glueSource)
                },
                references,
                new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, allowUnsafe: true));
            using MemoryStream pe = new MemoryStream();
            using MemoryStream pdb = new MemoryStream();
            return compilation.Emit(pe, pdb).Success;
        }
    }
}
