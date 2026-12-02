using System;
using System.IO;

namespace Unitas.PlayerHost.Web.Tests
{
    public static class ScriptExecutionTests
    {

        public static void Run()
        {
            // A payload the browser runtime cannot load yields a failure reason, not a count.
            ScriptExecutionResult broken = ScriptExecution.Run(new byte[] { 1, 2, 3 }, new byte[] { 4, 5, 6 });
            Check.That("a broken payload reports a failure reason", broken.FailureReason.Length > 0);
            Check.Equal("a broken payload initializes no script", 0, broken.InitializedScriptCount);
            Check.That("a broken payload is not reported as loaded", !broken.Loaded);

            // A real assembly without packaged game scripts loads and starts no script.
            byte[] engine = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "UnityEngine.dll"));
            ScriptExecutionResult empty = ScriptExecution.Run(engine, engine);
            Check.That("a real assembly loads", empty.Loaded);
            Check.That("a real assembly without game scripts reports no failure", empty.FailureReason.Length == 0);
            Check.Equal("a real assembly without game scripts starts no script", 0, empty.InitializedScriptCount);

            // The packaged game scripts start through the engine's script machinery.
            string sample = Path.Combine(
                AppContext.BaseDirectory,
                "..",
                "..",
                "..",
                "..",
                "..",
                "samples",
                "marble-rush",
                "Library",
                "UnitasScriptAssemblies");
            string gamePath = Path.Combine(sample, "Assembly-CSharp.dll");
            string gluePath = Path.Combine(sample, "Unitas.Generated.dll");
            if (!File.Exists(gamePath) || !File.Exists(gluePath))
            {
                Console.WriteLine("SKIP: " + Path.GetFileName(gamePath));
                return;
            }

            ScriptExecutionResult packaged = ScriptExecution.Run(
                File.ReadAllBytes(gamePath),
                File.ReadAllBytes(gluePath));
            Check.That("the packaged game scripts load", packaged.Loaded);
            Check.That("the packaged game scripts report no failure", packaged.FailureReason.Length == 0);
            Check.That(
                "the packaged game scripts start at least one script",
                packaged.InitializedScriptCount >= 1);
        }
    }
}
