using System;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using Unitas.Bridge;
using Unitas.Scripting;
using UnityEngine;

namespace Unitas.PlayerHost.Tests
{
    public delegate int PlayerInitDelegate(ulong runtimeHandle, IntPtr bundleRoot, IntPtr persistRoot, IntPtr startupScene);

    public delegate int PlayerTickDelegate(double deltaSeconds);

    public delegate int PlayerShutdownDelegate();

    public static class Program
    {
        public static int Main(string[] args)
        {
            if (PlayerHostBootFailureTests.IsChildProcess(args))
            {
                return PlayerHostBootFailureTests.RunChildProcess();
            }

            PlayerHostBootFailureTests.Run();
            string repoRoot = PlayerHostBootTests.FindRepoRoot();
            string sampleRoot = Path.Combine(repoRoot, "samples", "marble-rush");
            string tempRoot = Path.Combine(
                Path.GetTempPath(),
                "unitas-playerhost-shared-" + Guid.NewGuid().ToString("N"));
            string bundleRoot = Path.Combine(tempRoot, "marble-rush");
            string managedDir = Path.Combine(bundleRoot, "Managed");
            Directory.CreateDirectory(managedDir);
            try
            {
                PlayerHostBootTests.StageBundle(sampleRoot, bundleRoot);
                PlayerHostBootTests.CompileGameAssembly(sampleRoot, managedDir);
                PlayerHostBootTests.RunWithStagedBundle(bundleRoot);
                PlayerHostScenePathTests.RunWithStagedBundle(bundleRoot);
                PlayerHostCollectibleAlcTests.RunWithStagedBundle(bundleRoot);
                PlayerHostHotReloadTests.Run(sampleRoot);
                PlayerHostArtifactTests.Run();
            }
            finally
            {
                PlayerHostBootTests.TryDelete(tempRoot);
            }

            return Check.FailureCount > 0 ? 1 : 0;
        }
    }

    public sealed class HostFolderLoadContext : AssemblyLoadContext
    {
        private readonly string _folder;

        public HostFolderLoadContext(string folder)
            : base("UnitasPlayerHostArtifact", isCollectible: false)
        {
            _folder = folder;
            Resolving += (context, assemblyName) =>
            {
                string? simpleName = assemblyName.Name;
                if (simpleName == null)
                {
                    return null;
                }

                string candidate = Path.Combine(_folder, simpleName + ".dll");
                return File.Exists(candidate) ? context.LoadFromAssemblyPath(candidate) : null;
            };
        }
    }

    public static class PlayerHostArtifactTests
    {
        private static readonly string[] RequiredArtifacts =
        {
            "Unitas.PlayerHost.dll",
            "Unitas.PlayerHost.deps.json",
            "Unitas.PlayerHost.runtimeconfig.json",
            "Unitas.Bridge.dll",
            "Unitas.Scripting.dll",
            "UnityEngine.dll",
        };

        public static void Run()
        {
            string artifactFolder = Path.Combine(
                PlayerHostBootTests.FindRepoRoot(),
                "bridge",
                "Unitas.PlayerHost",
                "bin",
                FindConfiguration(),
                "net8.0");
            foreach (string artifact in RequiredArtifacts)
            {
                Check.That(
                    "host folder carries " + artifact,
                    File.Exists(Path.Combine(artifactFolder, artifact)));
            }

            string assemblyPath = Path.Combine(artifactFolder, "Unitas.PlayerHost.dll");
            if (!File.Exists(assemblyPath))
            {
                return;
            }

            var context = new HostFolderLoadContext(artifactFolder);
            var assembly = context.LoadFromAssemblyPath(assemblyPath);
            Check.That(
                "isolated load context loads the host assembly",
                string.Equals(assembly.GetName().Name, "Unitas.PlayerHost", StringComparison.Ordinal));
            Check.That(
                "isolated load context loads the host from the artifact folder",
                string.Equals(assembly.Location, assemblyPath, StringComparison.Ordinal));
            Check.That(
                "artifact folder resolves the Unitas.Bridge dependency",
                context.LoadFromAssemblyPath(Path.Combine(artifactFolder, "Unitas.Bridge.dll")) != null);
            Check.That(
                "artifact folder resolves the Unitas.Scripting dependency",
                context.LoadFromAssemblyPath(Path.Combine(artifactFolder, "Unitas.Scripting.dll")) != null);

            // Method-group creation compiles only when the wrapper
            // signatures match these delegates; the UnitasPlayer* exports
            // forward to these wrappers verbatim (reflection-free proof).
            PlayerInitDelegate init = PlayerHostEntry.Init;
            PlayerTickDelegate tick = PlayerHostEntry.Tick;
            PlayerShutdownDelegate shutdown = PlayerHostEntry.Shutdown;

            // Compiles only when the tick entry takes exactly one double
            // argument; replaces the reflection parameter-count assertion.
            Check.That("the tick entry carries only the frame delta", TickEntry(0.02) == 7);

            int invalidInit = init(0UL, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);

            Check.Equal("isolated host rejects an invalid runtime handle", 1, invalidInit);
            Check.Equal("isolated host reports NotInitialized before boot", 7, tick(0.02));
            Check.Equal("isolated host reports NotInitialized before boot on shutdown", 7, shutdown());
        }

        private static int TickEntry(double deltaSeconds)
        {
            return PlayerHostEntry.Tick(deltaSeconds);
        }

        private static string FindConfiguration()
        {
            DirectoryInfo? current = new DirectoryInfo(AppContext.BaseDirectory);
            string configuration = "Release";
            while (current != null && !string.Equals(current.Name, "bin", StringComparison.Ordinal))
            {
                configuration = current.Name;
                current = current.Parent;
            }

            return configuration;
        }
    }

    public static class PlayerHostBootTests
    {
        private const double DeltaSeconds = 0.02;

        public static void Run()
        {
            string repoRoot = FindRepoRoot();
            string sampleRoot = Path.Combine(repoRoot, "samples", "marble-rush");
            string tempRoot = Path.Combine(
                Path.GetTempPath(),
                "unitas-playerhost-" + Guid.NewGuid().ToString("N"));
            string bundleRoot = Path.Combine(tempRoot, "marble-rush");
            string managedDir = Path.Combine(bundleRoot, "Managed");
            Directory.CreateDirectory(managedDir);
            try
            {
                StageBundle(sampleRoot, bundleRoot);
                CompileGameAssembly(sampleRoot, managedDir);
                RunWithStagedBundle(bundleRoot);
            }
            finally
            {
                TryDelete(tempRoot);
            }
        }

        public static void RunWithStagedBundle(string bundleRoot)
        {
            string persistRoot = Path.Combine(
                Path.GetTempPath(),
                "unitas-playerhost-persist-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(persistRoot);
            try
            {
                ulong runtimeHandle = RuntimeInterop.unitas_runtime_new();
                Check.That("native runtime handle created", runtimeHandle != 0UL);

                IntPtr bundlePtr = Marshal.StringToCoTaskMemUTF8(bundleRoot);
                IntPtr persistPtr = Marshal.StringToCoTaskMemUTF8(persistRoot);
                string scenePath = Path.Combine(bundleRoot, "Assets", "Scenes", "MarbleRush.unity");
                IntPtr scenePtr = Marshal.StringToCoTaskMemUTF8(scenePath);
                int initResult;
                try
                {
                    initResult = PlayerHostEntry.Init(runtimeHandle, bundlePtr, persistPtr, scenePtr);
                }
                finally
                {
                    Marshal.FreeCoTaskMem(bundlePtr);
                    Marshal.FreeCoTaskMem(persistPtr);
                    Marshal.FreeCoTaskMem(scenePtr);
                }

                Check.Equal("UnitasPlayerInit returns success", 0, initResult);
                if (initResult != 0)
                {
                    return;
                }

                for (int frame = 0; frame < 2; frame++)
                {
                    Check.Equal("settle tick " + frame + " returns success", 0, PlayerHostEntry.Tick(DeltaSeconds));
                }

                BridgeHost? host = PlayerHostCore.Host;
                Check.That("running host is exposed for input injection", host != null);
                GameObject? ball = GameObject.Find("PlayerBall");
                Check.That("scene PlayerBall is live", ball != null);
                if (ball == null || host == null)
                {
                    return;
                }

                float startZ = ball.transform.position.z;
                int pickupsBefore = CountPickups();
                Check.That("ScoreManager spawned the twelve runtime pickups", pickupsBefore == 12);
                host.InjectKey(KeyCode.W, true);
                for (int frame = 0; frame < 20; frame++)
                {
                    Check.Equal("drive tick " + frame + " returns success", 0, PlayerHostEntry.Tick(DeltaSeconds));
                }

                host.InjectKey(KeyCode.W, false);
                for (int frame = 0; frame < 5; frame++)
                {
                    PlayerHostEntry.Tick(DeltaSeconds);
                }

                float endZ = ball.transform.position.z;
                Check.That("marble moved north under injected input", endZ > startZ + 0.5f);
                Check.That("a pickup was collected after driving over it", CountPickups() < pickupsBefore);

                Check.Equal("the focus entry reports success", 0, PlayerHostEntry.SetFocus(false));
                Check.That("the focus entry clears the focus flag", !Application.isFocused);
                Check.Equal("the focus entry reports success", 0, PlayerHostEntry.SetFocus(true));
                Check.That("the focus entry sets the focus flag", Application.isFocused);
                Check.Equal("the pause entry reports success", 0, PlayerHostEntry.SetPaused(true));
                Check.That("the pause entry sets the pause flag", Application.isPaused);
                Check.Equal("the pause entry reports success", 0, PlayerHostEntry.SetPaused(false));
                Check.That("the pause entry clears the pause flag", !Application.isPaused);

                Check.Equal("UnitasPlayerShutdown returns success", 0, PlayerHostEntry.Shutdown());
                Check.Equal("tick after shutdown reports NotInitialized", 7, PlayerHostEntry.Tick(DeltaSeconds));
                Check.Equal("double shutdown reports NotInitialized", 7, PlayerHostEntry.Shutdown());
            }
            finally
            {
                TryDelete(persistRoot);
            }
        }

        private static int CountPickups()
        {
            int count = 0;
            for (int i = 1; i <= 12; i++)
            {
                if (GameObject.Find("Pickup_" + i) != null)
                {
                    count++;
                }
            }

            return count;
        }

        public static void CompileGameAssembly(string sampleRoot, string managedDir)
        {
            var options = new ScriptCompilationOptions
            {
                OutputDirectory = managedDir,
                IsEditor = false,
                EmitGeneratedGlue = true,
                AutoLoadGeneratedGlue = false,
            };
            ScriptCompilationResult result = ScriptCompilation.CompileProject(sampleRoot, options);
            Check.That("game script assembly compiled", result.Succeeded);
            Check.That("generated glue assembly staged in Managed", result.GeneratedGlueAssemblyPath != null);
        }

        public static void StageBundle(string sampleRoot, string bundleRoot)
        {
            foreach (string directory in new[] { "Assets", "ProjectSettings", "Packages" })
            {
                CopyDirectory(Path.Combine(sampleRoot, directory), Path.Combine(bundleRoot, directory));
            }
        }

        private static void CopyDirectory(string source, string destination)
        {
            Directory.CreateDirectory(destination);
            foreach (string file in Directory.GetFiles(source))
            {
                File.Copy(file, Path.Combine(destination, Path.GetFileName(file)));
            }

            foreach (string child in Directory.GetDirectories(source))
            {
                CopyDirectory(child, Path.Combine(destination, Path.GetFileName(child)));
            }
        }

        public static string FindRepoRoot()
        {
            string? current = AppContext.BaseDirectory;
            while (!string.IsNullOrEmpty(current))
            {
                if (File.Exists(Path.Combine(current, "Makefile"))
                    && Directory.Exists(Path.Combine(current, "samples", "marble-rush")))
                {
                    return current;
                }

                current = Directory.GetParent(current)?.FullName;
            }

            throw new InvalidOperationException("Could not locate repository root from " + AppContext.BaseDirectory);
        }

        public static void TryDelete(string path)
        {
            try
            {
                if (Directory.Exists(path))
                {
                    Directory.Delete(path, recursive: true);
                }
            }
            catch (Exception)
            {
            }
        }
    }

    public static class PlayerHostCollectibleAlcTests
    {
        private const double DeltaSeconds = 0.02;

        public static void RunWithStagedBundle(string bundleRoot)
        {
            WeakReference? firstContextRef = RunIsolatedSession(bundleRoot);
            Check.That("first session created a collectible load context", firstContextRef != null);
            if (firstContextRef != null)
            {
                PumpGarbageCollector(firstContextRef);
                Check.That("first game script AssemblyLoadContext is collected after shutdown", !firstContextRef.IsAlive);
            }

            WeakReference? secondContextRef = RunIsolatedSession(bundleRoot);
            Check.That("reload session created a fresh collectible load context", secondContextRef != null);
            if (secondContextRef != null)
            {
                PumpGarbageCollector(secondContextRef);
                Check.That("reloaded game script AssemblyLoadContext is collected after shutdown", !secondContextRef.IsAlive);
            }
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private static WeakReference? RunIsolatedSession(string bundleRoot)
        {
            string persistRoot = Path.Combine(
                Path.GetTempPath(),
                "unitas-playerhost-alc-persist-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(persistRoot);
            try
            {
                ulong runtimeHandle = RuntimeInterop.unitas_runtime_new();
                Check.That("collectible session native runtime handle created", runtimeHandle != 0UL);
                string scenePath = Path.Combine(bundleRoot, "Assets", "Scenes", "MarbleRush.unity");
                IntPtr bundlePtr = Marshal.StringToCoTaskMemUTF8(bundleRoot);
                IntPtr persistPtr = Marshal.StringToCoTaskMemUTF8(persistRoot);
                IntPtr scenePtr = Marshal.StringToCoTaskMemUTF8(scenePath);
                int initResult;
                try
                {
                    initResult = PlayerHostEntry.Init(runtimeHandle, bundlePtr, persistPtr, scenePtr);
                }
                finally
                {
                    Marshal.FreeCoTaskMem(bundlePtr);
                    Marshal.FreeCoTaskMem(persistPtr);
                    Marshal.FreeCoTaskMem(scenePtr);
                }

                Check.Equal("collectible session UnitasPlayerInit returns success", 0, initResult);
                if (initResult != 0)
                {
                    return null;
                }

                WeakReference? contextRef = PlayerHostCore.CaptureLoadContextWeakReference();
                Check.That("collectible load context is alive while session is running", contextRef != null && contextRef.IsAlive);

                for (int frame = 0; frame < 3; frame++)
                {
                    Check.Equal("collectible session tick " + frame + " returns success", 0, PlayerHostEntry.Tick(DeltaSeconds));
                }

                Check.Equal("collectible session UnitasPlayerShutdown returns success", 0, PlayerHostEntry.Shutdown());
                Check.That("load context reference cleared on PlayerHostCore after shutdown", PlayerHostCore.CaptureLoadContextWeakReference() == null);
                return contextRef;
            }
            finally
            {
                PlayerHostBootTests.TryDelete(persistRoot);
            }
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private static void PumpGarbageCollector(WeakReference contextRef)
        {
            for (int i = 0; i < 10 && contextRef.IsAlive; i++)
            {
                GC.Collect();
                GC.WaitForPendingFinalizers();
                GC.Collect();
            }
        }
    }
}
