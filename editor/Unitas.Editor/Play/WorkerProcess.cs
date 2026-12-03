using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Tasks;
using Unitas.Debugging;

namespace Unitas.Editor.Mcp
{
    public interface IPlayWorker : IDisposable
    {
        bool HasExited { get; }

        int? ExitCode { get; }

        int? ProcessId { get; }

        JsonObject SendCommand(JsonObject command);

        void Kill();
    }

    public delegate IPlayWorker PlayWorkerFactory(string? bundleDirectory);

    /// <summary>
    /// A worker that keeps the tail of the worker's error output. The editor
    /// surfaces the tail when a play session crashes, so the failure names
    /// itself instead of reporting a boolean.
    /// </summary>
    public interface IPlayWorkerErrorLog
    {
        IReadOnlyList<string> LastErrorLines { get; }
    }

    /// <summary>
    /// A worker factory that also receives the loopback port the worker exposes its
    /// debug adapter on. The port is null when the session runs without debugging.
    /// </summary>
    public delegate IPlayWorker PlayWorkerFactoryWithDebugPort(string? bundleDirectory, int? dapPort);

    public sealed class WorkerProcess : IPlayWorker, IPlayWorkerErrorLog
    {
        public const string PlayerBinaryEnvVar = "UNITAS_PLAYER_BINARY";
        public const string BundleDirectoryEnvVar = "UNITAS_PLAYER_BUNDLE_DIR";

        // The native runtime the worker loads. A worker that runs a project
        // opens its files relative to that project, so a runtime library named
        // by a path relative to the editor travels as the absolute path the
        // editor itself resolves.
        public const string RuntimeLibraryEnvVar = "UNITAS_RUNTIME_LIBRARY";

        // The Unity project the worker stages a bundle from when no bundle is
        // named. The player CLI takes a bundle directory or a project, so a
        // worker without either refuses to start and the session ends with an
        // exit code instead of a reason.
        private const string FallbackProjectRelativePath = "samples/marble-rush";

        // A worker command that does not answer in this window means the
        // worker is wedged; the session ends with a report instead of the
        // editor waiting on a line that never comes. The window must clear a
        // healthy worker on a saturated host: the verify gate runs every test
        // shard at once, so a starved worker can need far longer than a quiet
        // machine's answer time before its first line arrives.
        public static readonly TimeSpan DefaultCommandTimeout = TimeSpan.FromSeconds(120);

        // The tail of the worker's error output the editor keeps. The ring
        // bounds the memory a chatty worker can cost, and the tail is what
        // names the failure of a crashed session.
        public const int ErrorLineRingCapacity = 40;

        // How often the command wait checks whether the worker is still
        // making progress, and how often a reader waits for a worker's error
        // output to end.
        private const int ProgressPollMilliseconds = 250;
        private const int ErrorStreamPollMilliseconds = 10;

        private readonly Process process;
        private readonly TimeSpan commandTimeout;
        private readonly object syncLock = new object();
        private readonly object errorLock = new object();
        private readonly Queue<string> errorLines = new Queue<string>();
        private readonly Task errorReader;
        private bool disposed;
        private bool exitedObserved;
        private bool errorStreamCompleted;
        private int? observedExitCode;

        public WorkerProcess(
            string executablePath,
            IReadOnlyList<string> arguments,
            string? workingDirectory = null,
            TimeSpan? commandTimeout = null,
            IReadOnlyDictionary<string, string>? environment = null)
        {
            if (string.IsNullOrWhiteSpace(executablePath))
            {
                throw new ArgumentException("Worker executable path must not be empty.", nameof(executablePath));
            }

            ArgumentNullException.ThrowIfNull(arguments);

            this.commandTimeout = commandTimeout ?? DefaultCommandTimeout;

            ProcessStartInfo startInfo = new ProcessStartInfo
            {
                FileName = executablePath,
                UseShellExecute = false,
                RedirectStandardInput = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                CreateNoWindow = true,
                StandardInputEncoding = new UTF8Encoding(false),
                StandardOutputEncoding = new UTF8Encoding(false),
                StandardErrorEncoding = new UTF8Encoding(false),
            };

            if (!string.IsNullOrWhiteSpace(workingDirectory))
            {
                startInfo.WorkingDirectory = workingDirectory;
            }

            foreach (string argument in arguments)
            {
                startInfo.ArgumentList.Add(argument);
            }

            if (environment != null)
            {
                foreach (KeyValuePair<string, string> entry in environment)
                {
                    startInfo.Environment[entry.Key] = entry.Value;
                }
            }

            Process started = new Process
            {
                StartInfo = startInfo,
            };

            try
            {
                if (!started.Start())
                {
                    started.Dispose();
                    throw new McpError.InvalidRequest("failed to start play worker process");
                }
            }
            catch (Exception error) when (!(error is McpError))
            {
                started.Dispose();
                throw new McpError.Io(error);
            }

            process = started;
            // The worker's error output is read by a reader that owns the
            // stream. The framework's asynchronous reader loses what a worker
            // wrote before it exited, so a crashed worker reported no
            // diagnostics at all; a reader that owns the stream keeps the
            // whole tail and ends when the worker closes its output.
            errorReader = Task.Run(() => ReadErrorLines(process.StandardError));
        }

        public bool HasExited
        {
            get
            {
                lock (syncLock)
                {
                    return RefreshExitedLocked();
                }
            }
        }

        public int? ExitCode
        {
            get
            {
                lock (syncLock)
                {
                    RefreshExitedLocked();
                    return observedExitCode;
                }
            }
        }

        public int? ProcessId
        {
            get
            {
                lock (syncLock)
                {
                    if (disposed)
                    {
                        return null;
                    }

                    try
                    {
                        return process.Id;
                    }
                    catch (InvalidOperationException)
                    {
                        return null;
                    }
                }
            }
        }

        /// <summary>
        /// The last lines the worker wrote to its error output, oldest first.
        /// </summary>
        public IReadOnlyList<string> LastErrorLines
        {
            get
            {
                lock (errorLock)
                {
                    return new List<string>(errorLines);
                }
            }
        }

        private void ReadErrorLines(StreamReader reader)
        {
            try
            {
                while (true)
                {
                    string? line = reader.ReadLine();
                    if (line == null)
                    {
                        break;
                    }

                    lock (errorLock)
                    {
                        errorLines.Enqueue(line);
                        while (errorLines.Count > ErrorLineRingCapacity)
                        {
                            errorLines.Dequeue();
                        }
                    }
                }
            }
            catch (IOException)
            {
            }
            catch (ObjectDisposedException)
            {
            }
            finally
            {
                lock (errorLock)
                {
                    errorStreamCompleted = true;
                }
            }
        }

        /// <summary>
        /// Waits until the worker has written every error line it will write.
        /// A worker that has exited closes its error output, so the end of the
        /// stream is the end of its diagnostics.
        /// </summary>
        public bool WaitForErrorStreamCompletion(TimeSpan timeout)
        {
            Stopwatch wait = Stopwatch.StartNew();
            while (wait.Elapsed < timeout)
            {
                lock (errorLock)
                {
                    if (errorStreamCompleted)
                    {
                        return true;
                    }
                }

                Thread.Sleep(ErrorStreamPollMilliseconds);
            }

            lock (errorLock)
            {
                return errorStreamCompleted;
            }
        }

        /// <summary>
        /// The number of error lines the worker has written so far. A change in
        /// the count means the worker is still alive and talking.
        /// </summary>
        private int ErrorLineCount
        {
            get
            {
                lock (errorLock)
                {
                    return errorLines.Count;
                }
            }
        }

        /// <summary>
        /// The CPU time the worker has spent. A worker that is working spends
        /// it, whether or not it has answered yet.
        /// </summary>
        private TimeSpan ProcessorTime
        {
            get
            {
                try
                {
                    return process.TotalProcessorTime;
                }
                catch (InvalidOperationException)
                {
                    return TimeSpan.Zero;
                }
                catch (NotSupportedException)
                {
                    return TimeSpan.Zero;
                }
            }
        }

        public static WorkerProcess StartDefault(
            string? bundleDirectory = null,
            int? dapPort = null,
            string? projectDirectory = null)
        {
            string executable = ResolvePlayerBinaryPath();
            List<string> arguments = new List<string>();
            AddPlayerInput(arguments, bundleDirectory, projectDirectory);
            arguments.Add("--control-stdio");
            Dictionary<string, string> workerEnvironment = new Dictionary<string, string>(StringComparer.Ordinal);
            if (dapPort.HasValue)
            {
                workerEnvironment[DebugAgent.DapPortEnvironmentVariable] =
                    dapPort.Value.ToString(CultureInfo.InvariantCulture);
            }

            string? runtimeLibrary = Environment.GetEnvironmentVariable(RuntimeLibraryEnvVar);
            if (!string.IsNullOrWhiteSpace(projectDirectory)
                && !string.IsNullOrWhiteSpace(runtimeLibrary)
                && !Path.IsPathRooted(runtimeLibrary))
            {
                workerEnvironment[RuntimeLibraryEnvVar] = Path.GetFullPath(runtimeLibrary);
            }

            IReadOnlyDictionary<string, string>? environment = workerEnvironment.Count == 0
                ? null
                : workerEnvironment;

            // A worker that runs a project opens that project's files relative
            // to its own working directory.
            string? workingDirectory = string.IsNullOrWhiteSpace(projectDirectory)
                ? FindRepositoryRoot()
                : projectDirectory;

            return new WorkerProcess(executable, arguments, workingDirectory, null, environment);
        }

        /// <summary>
        /// A free loopback port the worker can bind for its debug adapter. The port
        /// is released again, so the worker claims it when it starts.
        /// </summary>
        public static int PickFreeLoopbackPort()
        {
            TcpListener listener = DebugAgent.BeginLoopbackListener(IPAddress.Loopback, 0);
            try
            {
                return ((IPEndPoint)listener.LocalEndpoint).Port;
            }
            finally
            {
                listener.Stop();
            }
        }

        /// The player CLI takes a bundle directory or a project it stages one
        /// from. A named project wins, so a worker runs the project the caller
        /// asks for; a caller-supplied bundle wins otherwise, and otherwise the
        /// staged bundle the environment points at is reused, so a worker start
        /// does not re-stage the project for every play session. Without either
        /// the player refuses to start, so the worker names the project it
        /// stages from.
        private static void AddPlayerInput(List<string> arguments, string? requested, string? projectDirectory)
        {
            string? bundle = ResolveBundleDirectory(requested);
            if (!string.IsNullOrWhiteSpace(bundle))
            {
                // A worker that stages a project cooks it again for every play
                // session, which is the slowest part of a scenario. The staged
                // bundle the environment names is reused when it stages the
                // same project, so a scenario does not re-cook the project.
                if (string.IsNullOrWhiteSpace(projectDirectory)
                    || BundleStagesProject(bundle!, projectDirectory!))
                {
                    arguments.Add(bundle!);
                    return;
                }
            }

            if (!string.IsNullOrWhiteSpace(projectDirectory))
            {
                arguments.Add("--project");
                arguments.Add(projectDirectory);
                return;
            }

            arguments.Add("--project");
            arguments.Add(ResolveProjectDirectory());
        }

        // The staged bundle carries the project's settings, so the bundle that
        // stages a project is the one whose settings match it.
        private static bool BundleStagesProject(string bundleDirectory, string projectDirectory)
        {
            string bundleSettings = Path.Combine(bundleDirectory, "ProjectSettings");
            string projectSettings = Path.Combine(projectDirectory, "ProjectSettings");
            if (!Directory.Exists(bundleSettings) || !Directory.Exists(projectSettings))
            {
                return false;
            }

            string[] staged;
            try
            {
                staged = Directory.GetFiles(bundleSettings);
            }
            catch (IOException)
            {
                // The bundle was re-staged while it was read, so it cannot be
                // compared with the project it claims to stage.
                return false;
            }
            catch (UnauthorizedAccessException)
            {
                return false;
            }

            if (staged.Length == 0)
            {
                return false;
            }

            foreach (string file in staged)
            {
                string projectFile = Path.Combine(projectSettings, Path.GetFileName(file));
                if (!File.Exists(projectFile) || !SameFileContent(file, projectFile))
                {
                    return false;
                }
            }

            return true;
        }

        private static bool SameFileContent(string left, string right)
        {
            byte[] leftBytes = File.ReadAllBytes(left);
            byte[] rightBytes = File.ReadAllBytes(right);
            if (leftBytes.Length != rightBytes.Length)
            {
                return false;
            }

            for (int index = 0; index < leftBytes.Length; index++)
            {
                if (leftBytes[index] != rightBytes[index])
                {
                    return false;
                }
            }

            return true;
        }

        /// The bundle a play worker runs against. A caller-supplied bundle wins;
        /// otherwise the staged bundle the environment points at is reused, so a
        /// worker start does not re-stage the project for every play session.
        private static string? ResolveBundleDirectory(string? requested)
        {
            if (!string.IsNullOrWhiteSpace(requested))
            {
                return requested;
            }

            string? configured = Environment.GetEnvironmentVariable(BundleDirectoryEnvVar);
            if (!string.IsNullOrWhiteSpace(configured) && Directory.Exists(configured))
            {
                return configured;
            }

            return null;
        }

        /// The Unity project the player stages a bundle from when no bundle is
        /// named. It ships with the repository, so an editor outside the
        /// repository has to name a bundle instead.
        private static string ResolveProjectDirectory()
        {
            string? root = FindRepositoryRoot();
            string? project = root == null
                ? null
                : Path.Combine(root, FallbackProjectRelativePath.Replace('/', Path.DirectorySeparatorChar));
            if (project != null && Directory.Exists(Path.Combine(project, "ProjectSettings")))
            {
                return project;
            }

            throw new McpError.InvalidRequest(
                "no play bundle is available; set " + BundleDirectoryEnvVar + " or name a bundle directory");
        }

        public static string ResolvePlayerBinaryPath()
        {
            string? configured = Environment.GetEnvironmentVariable(PlayerBinaryEnvVar);
            if (!string.IsNullOrWhiteSpace(configured) && File.Exists(configured))
            {
                return Path.GetFullPath(configured);
            }

            string? repoRoot = FindRepositoryRoot();
            if (repoRoot != null)
            {
                string debugBinary = Path.Combine(repoRoot, "target", "debug", BinaryFileName());
                if (File.Exists(debugBinary))
                {
                    return debugBinary;
                }

                string releaseBinary = Path.Combine(repoRoot, "target", "release", BinaryFileName());
                if (File.Exists(releaseBinary))
                {
                    return releaseBinary;
                }
            }

            throw new McpError.InvalidRequest(
                "unitas-player binary was not found; set " + PlayerBinaryEnvVar + " or build target/debug/unitas-player");
        }

        public static string? FindRepositoryRoot()
        {
            string? current = AppContext.BaseDirectory;
            for (int depth = 0; depth < 12 && !string.IsNullOrEmpty(current); depth++)
            {
                if (File.Exists(Path.Combine(current, "Cargo.toml"))
                    && Directory.Exists(Path.Combine(current, "crates")))
                {
                    return current;
                }

                DirectoryInfo? parent = Directory.GetParent(current);
                current = parent?.FullName;
            }

            string cwd = Directory.GetCurrentDirectory();
            if (File.Exists(Path.Combine(cwd, "Cargo.toml"))
                && Directory.Exists(Path.Combine(cwd, "crates")))
            {
                return cwd;
            }

            return null;
        }

        public JsonObject SendCommand(JsonObject command)
        {
            ArgumentNullException.ThrowIfNull(command);

            lock (syncLock)
            {
                if (disposed || RefreshExitedLocked())
                {
                    throw SessionEndedErrorLocked();
                }

                string requestLine = command.ToJsonString();
                string? responseLine;
                try
                {
                    process.StandardInput.WriteLine(requestLine);
                    process.StandardInput.Flush();
                    responseLine = ReadResponseLineLocked();
                }
                catch (IOException)
                {
                    RefreshExitedLocked();
                    exitedObserved = true;
                    throw SessionEndedErrorLocked();
                }
                catch (ObjectDisposedException)
                {
                    exitedObserved = true;
                    throw SessionEndedErrorLocked();
                }
                catch (InvalidOperationException)
                {
                    exitedObserved = true;
                    throw SessionEndedErrorLocked();
                }

                if (responseLine == null)
                {
                    try
                    {
                        process.WaitForExit(200);
                    }
                    catch (InvalidOperationException)
                    {
                    }

                    RefreshExitedLocked();
                    exitedObserved = true;
                    throw SessionEndedErrorLocked();
                }

                JsonNode? parsed;
                try
                {
                    parsed = JsonNode.Parse(responseLine);
                }
                catch (Exception error)
                {
                    throw new McpError.ParseError("invalid worker response JSON: " + error.Message);
                }

                if (!(parsed is JsonObject responseObject))
                {
                    throw new McpError.ParseError("worker response must be a JSON object");
                }

                return responseObject;
            }
        }

        private string? ReadResponseLineLocked()
        {
            Task<string?> readTask = process.StandardOutput.ReadLineAsync();
            // The window is a window of silence, not of wall clock. A worker
            // that is loading the runtime, compiling a project or running a
            // scenario burns CPU while it works; on a host that runs every
            // gate shard at once that work can take far longer than a quiet
            // machine's answer time. Only a worker that has stopped making
            // any progress at all is wedged, and that is what the window
            // measures.
            Stopwatch silence = Stopwatch.StartNew();
            TimeSpan processorTime = ProcessorTime;
            int errorLineCount = ErrorLineCount;
            while (true)
            {
                using CancellationTokenSource poll = new CancellationTokenSource();
                Task delay = Task.Delay(ProgressPollMilliseconds, poll.Token);
                Task finished = Task.WhenAny(readTask, delay).GetAwaiter().GetResult();
                if (finished == readTask)
                {
                    poll.Cancel();
                    return readTask.GetAwaiter().GetResult();
                }

                TimeSpan currentProcessorTime = ProcessorTime;
                int currentErrorLineCount = ErrorLineCount;
                if (currentProcessorTime != processorTime || currentErrorLineCount != errorLineCount)
                {
                    processorTime = currentProcessorTime;
                    errorLineCount = currentErrorLineCount;
                    silence.Restart();
                }

                if (silence.Elapsed >= commandTimeout)
                {
                    // The worker is not answering and is not working; the
                    // session cannot continue on a stream that may still
                    // deliver a late line.
                    _ = readTask.ContinueWith(static task => _ = task.Exception, TaskScheduler.Default);
                    Kill();
                    int? pid = ProcessId;
                    string pidPart = pid.HasValue ? (" (pid " + pid.Value + ")") : string.Empty;
                    string exitPart = observedExitCode.HasValue
                        ? (" (exit code " + observedExitCode.Value + ")")
                        : (exitedObserved ? " (exited)" : " (still running)");
                    IReadOnlyList<string> stderr = LastErrorLines;
                    string stderrPart = stderr.Count > 0
                        ? ("; stderr: " + string.Join(" | ", stderr))
                        : string.Empty;
                    throw new McpError.InvalidRequest(
                        "play session ended: worker"
                        + pidPart
                        + " did not answer within "
                        + commandTimeout.TotalSeconds.ToString("0.###", CultureInfo.InvariantCulture)
                        + " seconds"
                        + exitPart
                        + stderrPart);
                }
            }
        }

        public void Kill()
        {
            lock (syncLock)
            {
                if (disposed)
                {
                    return;
                }

                try
                {
                    if (!process.HasExited)
                    {
                        process.Kill(true);
                        process.WaitForExit(1000);
                    }
                }
                catch (InvalidOperationException)
                {
                }
                catch (NotSupportedException)
                {
                }

                RefreshExitedLocked();
                exitedObserved = true;
            }
        }

        public void Dispose()
        {
            lock (syncLock)
            {
                if (disposed)
                {
                    return;
                }

                try
                {
                    if (!process.HasExited)
                    {
                        try
                        {
                            process.StandardInput.Close();
                        }
                        catch (IOException)
                        {
                        }
                        catch (ObjectDisposedException)
                        {
                        }
                        catch (InvalidOperationException)
                        {
                        }

                        if (!process.WaitForExit(200))
                        {
                            process.Kill(true);
                            process.WaitForExit(1000);
                        }
                    }
                }
                catch (InvalidOperationException)
                {
                }
                catch (NotSupportedException)
                {
                }

                RefreshExitedLocked();
                exitedObserved = true;
                disposed = true;
                process.Dispose();

                // The reader ends when the worker closes its error output. It
                // is given a moment to finish so no reader outlives the
                // worker it reads.
                errorReader.Wait(TimeSpan.FromSeconds(1));
            }
        }

        private static string BinaryFileName()
        {
            return OperatingSystem.IsWindows() ? "unitas-player.exe" : "unitas-player";
        }

        private bool RefreshExitedLocked()
        {
            if (exitedObserved)
            {
                return true;
            }

            if (disposed)
            {
                exitedObserved = true;
                return true;
            }

            try
            {
                if (process.HasExited)
                {
                    exitedObserved = true;
                    observedExitCode = process.ExitCode;
                    return true;
                }
            }
            catch (InvalidOperationException)
            {
                exitedObserved = true;
                return true;
            }

            return false;
        }

        private McpError.InvalidRequest SessionEndedErrorLocked()
        {
            string suffix = observedExitCode.HasValue
                ? (" (exit code " + observedExitCode.Value + ")")
                : string.Empty;
            return new McpError.InvalidRequest("play session ended: worker process exited" + suffix);
        }
    }
}
