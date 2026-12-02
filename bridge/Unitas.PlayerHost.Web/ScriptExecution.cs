using System;
using System.IO;
using System.Runtime.Loader;
using Unitas.Bridge.Scripting;

namespace Unitas.PlayerHost.Web
{
    /// <summary>
    /// The outcome of loading the packaged game scripts in the browser and running the
    /// engine's script machinery over them.
    /// </summary>
    public sealed class ScriptExecutionResult
    {
        public ScriptExecutionResult(int initializedScriptCount, string failureReason)
        {
            InitializedScriptCount = initializedScriptCount;
            FailureReason = failureReason ?? string.Empty;
        }

        /// <summary>
        /// The number of packaged game scripts the engine brought to life in the browser.
        /// </summary>
        public int InitializedScriptCount { get; }

        /// <summary>
        /// Empty when the payload loaded and the scripts ran; otherwise the reason the
        /// browser could not run the packaged game scripts.
        /// </summary>
        public string FailureReason { get; }

        public bool Loaded => FailureReason.Length == 0;
    }

    /// <summary>
    /// Loads the packaged game assembly and its generated glue into the browser runtime
    /// through the engine's own script machinery and counts the game scripts it started.
    /// </summary>
    public static class ScriptExecution
    {
        /// <summary>The staged game assembly of the packaged bundle.</summary>
        public const string GameAssemblyFileName = "Assembly-CSharp.dll";

        /// <summary>The generated glue assembly that binds the game scripts to the engine.</summary>
        public const string GlueAssemblyFileName = "Unitas.Generated.dll";

        /// <summary>
        /// The guid prefix the engine hands out for a script type no packaged glue bound.
        /// Such a script was never packaged, so it is not a packaged game script.
        /// </summary>
        private const ulong DynamicScriptGuidHi = 0xD000000000000000UL;

        public static ScriptExecutionResult Run(byte[] gameAssembly, byte[] glueAssembly)
        {
            try
            {
                string managedDirectory = StageManagedPayload(gameAssembly, glueAssembly);
                AssemblyLoadContext context = ScriptGlueRegistry.CreateCollectibleContext(
                    "UnitasWebHost",
                    managedDirectory);
                ScriptGlueRegistry.LoadAssemblyIntoContext(
                    Path.Combine(managedDirectory, GameAssemblyFileName),
                    context);
                ScriptGlueRegistry.LoadGlueAssembly(
                    Path.Combine(managedDirectory, GlueAssemblyFileName),
                    context);
                return new ScriptExecutionResult(StartPackagedScripts(context), string.Empty);
            }
            catch (Exception ex)
            {
                return new ScriptExecutionResult(0, ex.Message);
            }
        }

        /// <summary>
        /// Writes the packaged payload where the engine's script machinery reads it from.
        /// </summary>
        private static string StageManagedPayload(byte[] gameAssembly, byte[] glueAssembly)
        {
            string managedDirectory = Path.Combine(Path.GetTempPath(), "unitas-web-managed");
            Directory.CreateDirectory(managedDirectory);
            File.WriteAllBytes(Path.Combine(managedDirectory, GameAssemblyFileName), gameAssembly);
            File.WriteAllBytes(Path.Combine(managedDirectory, GlueAssemblyFileName), glueAssembly);
            return managedDirectory;
        }

        /// <summary>
        /// Starts every packaged game script the generated glue bound to the engine and
        /// counts the ones the engine could bring to life.
        /// </summary>
        private static int StartPackagedScripts(AssemblyLoadContext context)
        {
            int started = 0;
            foreach (var assembly in context.Assemblies)
            {
                if (!string.Equals(assembly.GetName().Name, "Assembly-CSharp", StringComparison.Ordinal))
                {
                    continue;
                }

                foreach (var scriptType in assembly.GetTypes())
                {
                    if (!ScriptGlueRegistry.TryGetOrRegisterGuidForType(scriptType, out ulong guidHi, out ulong guidLo))
                    {
                        continue;
                    }

                    if (guidHi == DynamicScriptGuidHi)
                    {
                        continue;
                    }

                    if (ScriptGlueRegistry.TryCreate(guidHi, guidLo, out _, out _))
                    {
                        started++;
                    }
                }
            }

            return started;
        }
    }
}
