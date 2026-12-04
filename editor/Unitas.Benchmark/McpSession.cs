using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Sockets;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.Logging.Abstractions;
using ModelContextProtocol;
using ModelContextProtocol.Client;
using ModelContextProtocol.Protocol;

namespace Unitas.Benchmark
{
    public sealed record ToolCallOutcome(bool Ok, string? Error, JsonNode? Result);

    public sealed class McpSession : IAsyncDisposable
    {
        public const string PersonCredentialEnvironmentVariable = "UNITAS_PERSON_CREDENTIAL";
        public const string PersonCredentialPlaceholder = "$UNITAS_PERSON_CREDENTIAL";
        public const string AgentHeaderName = "X-Unitas-Agent";
        public const string AuthorizedByHeaderName = "X-Unitas-Authorized-By";
        public const string ClientName = "unitas-benchmark";

        // The editor binds its HTTP endpoint after a cold start, which takes
        // seconds on a loaded host; wait long enough to cover that instead of
        // giving up while the editor is still coming up.
        private static readonly TimeSpan StartupTimeout = TimeSpan.FromSeconds(60);

        public static readonly TimeSpan RequestTimeout = TimeSpan.FromSeconds(300);

        private readonly Process process;
        private readonly HttpClientTransport transport;
        private readonly McpClient client;
        private readonly string? personCredential;
        private readonly StreamWriter? editorLog;

        private McpSession(
            Process process,
            HttpClientTransport transport,
            McpClient client,
            string? personCredential,
            StreamWriter? editorLog)
        {
            this.process = process;
            this.transport = transport;
            this.client = client;
            this.personCredential = personCredential;
            this.editorLog = editorLog;
        }

        public static async Task<McpSession> StartAsync(
            string editorPath,
            string workingDirectory,
            string? personCredential,
            CancellationToken cancellationToken)
        {
            int port = FreeLoopbackPort();
            ProcessStartInfo startInfo = new ProcessStartInfo
            {
                FileName = ResolveDotnetHost(),
                WorkingDirectory = workingDirectory,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
            };
            startInfo.ArgumentList.Add(editorPath);
            startInfo.ArgumentList.Add("--http");
            startInfo.ArgumentList.Add(port.ToString(CultureInfo.InvariantCulture));
            if (!string.IsNullOrEmpty(personCredential))
            {
                startInfo.Environment[PersonCredentialEnvironmentVariable] = personCredential;
            }

            Process started = Process.Start(startInfo)
                ?? throw new InvalidOperationException("the editor process did not start");
            StreamWriter? editorLog = OpenEditorLog(workingDirectory);
            object logGate = new object();
            started.EnableRaisingEvents = true;
            started.OutputDataReceived += (_, args) =>
                WriteEditorLog(editorLog, logGate, args.Data, personCredential);
            started.ErrorDataReceived += (_, args) =>
                WriteEditorLog(editorLog, logGate, args.Data, personCredential);
            started.BeginOutputReadLine();
            started.BeginErrorReadLine();

            Uri endpoint = new Uri("http://127.0.0.1:" + port.ToString(CultureInfo.InvariantCulture) + "/");
            Stopwatch watch = Stopwatch.StartNew();
            while (true)
            {
                HttpClientTransportOptions transportOptions = new HttpClientTransportOptions
                {
                    Endpoint = endpoint,
                    Name = ClientName,
                    AdditionalHeaders = new Dictionary<string, string>
                    {
                        [AgentHeaderName] = ClientName,
                        [AuthorizedByHeaderName] = "person-local",
                    },
                };
                HttpClientTransport clientTransport = new HttpClientTransport(
                    transportOptions,
                    NullLoggerFactory.Instance);
                try
                {
                    McpClientOptions clientOptions = new McpClientOptions
                    {
                        ClientInfo = new Implementation
                        {
                            Name = ClientName,
                            Version = "1.0.0",
                        },
                    };
                    McpClient connected = await McpClient.CreateAsync(
                        clientTransport,
                        clientOptions,
                        NullLoggerFactory.Instance,
                        cancellationToken).ConfigureAwait(false);
                    return new McpSession(started, clientTransport, connected, personCredential, editorLog);
                }
                catch (Exception) when (!cancellationToken.IsCancellationRequested && watch.Elapsed < StartupTimeout)
                {
                    await clientTransport.DisposeAsync().ConfigureAwait(false);
                    await Task.Delay(100, cancellationToken).ConfigureAwait(false);
                }
                catch
                {
                    await clientTransport.DisposeAsync().ConfigureAwait(false);
                    StopProcess(started);
                    CloseEditorLog(editorLog);
                    throw;
                }
            }
        }

        public async Task<IReadOnlyList<string>> ListToolNamesAsync(CancellationToken cancellationToken)
        {
            IList<McpClientTool> tools = await client.ListToolsAsync(
                cancellationToken: cancellationToken).ConfigureAwait(false);
            List<string> names = new List<string>();
            foreach (McpClientTool tool in tools)
            {
                names.Add(tool.Name);
            }

            return names;
        }

        public async Task<ToolCallOutcome> CallAsync(
            string tool,
            JsonObject arguments,
            CancellationToken cancellationToken)
        {
            using CancellationTokenSource request = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
            Task<CallToolResult> call = client.CallToolAsync(
                new CallToolRequestParams
                {
                    Name = tool,
                    Arguments = ToArguments(arguments, personCredential),
                },
                request.Token).AsTask();
            bool answered = await AwaitsReplyAsync(call, RequestTimeout).ConfigureAwait(false);
            if (!answered)
            {
                await request.CancelAsync().ConfigureAwait(false);
                return new ToolCallOutcome(
                    false,
                    "the editor did not answer " + tool + " within " + Seconds(RequestTimeout)
                        + "s (" + DescribeEditorState() + ")",
                    null);
            }

            try
            {
                CallToolResult result = await call.ConfigureAwait(false);
                JsonNode? payload = ToPayload(result);
                if (result.IsError == true)
                {
                    return new ToolCallOutcome(false, "the editor reported a tool error", payload);
                }

                return new ToolCallOutcome(true, null, payload);
            }
            catch (Exception error) when (error is McpException
                || error is JsonException
                || error is InvalidOperationException
                || error is IOException
                || error is HttpRequestException)
            {
                return new ToolCallOutcome(false, error.Message + " (" + DescribeEditorState() + ")", null);
            }
        }

        public static async Task<bool> AwaitsReplyAsync(Task reply, TimeSpan limit)
        {
            Task finished = await Task.WhenAny(reply, Task.Delay(limit)).ConfigureAwait(false);
            return ReferenceEquals(finished, reply);
        }

        public static string DescribeEditorExit(int exitCode)
        {
            if (exitCode > 128)
            {
                int signal = exitCode - 128;
                return "the editor host was killed by signal " + signal.ToString(CultureInfo.InvariantCulture)
                    + " (exit code " + exitCode.ToString(CultureInfo.InvariantCulture) + ")";
            }

            return "the editor host exited with code " + exitCode.ToString(CultureInfo.InvariantCulture);
        }

        private string DescribeEditorState()
        {
            try
            {
                return process.HasExited
                    ? DescribeEditorExit(process.ExitCode)
                    : "the editor host is still running";
            }
            catch (InvalidOperationException)
            {
                return "the editor host state is unknown";
            }
        }

        private static string Seconds(TimeSpan span)
        {
            return span.TotalSeconds.ToString(CultureInfo.InvariantCulture);
        }

        public async ValueTask DisposeAsync()
        {
            try
            {
                await client.DisposeAsync().ConfigureAwait(false);
            }
            finally
            {
                try
                {
                    await transport.DisposeAsync().ConfigureAwait(false);
                }
                finally
                {
                    StopProcess(process);
                    CloseEditorLog(editorLog);
                }
            }
        }

        private static StreamWriter? OpenEditorLog(string workingDirectory)
        {
            try
            {
                string logPath = Path.GetFullPath(
                    Path.Combine(workingDirectory, "..", "benchmark-lane", "editor.log"));
                string? directory = Path.GetDirectoryName(logPath);
                if (!string.IsNullOrEmpty(directory))
                {
                    Directory.CreateDirectory(directory);
                }

                return new StreamWriter(
                    new FileStream(logPath, FileMode.Create, FileAccess.Write, FileShare.Read))
                {
                    AutoFlush = true,
                };
            }
            catch (Exception error) when (error is IOException || error is UnauthorizedAccessException)
            {
                return null;
            }
        }

        private static void WriteEditorLog(
            StreamWriter? editorLog,
            object logGate,
            string? line,
            string? personCredential)
        {
            if (editorLog == null || line == null)
            {
                return;
            }

            string text = RedactCredential(line, personCredential);
            lock (logGate)
            {
                try
                {
                    editorLog.WriteLine(text);
                }
                catch (ObjectDisposedException)
                {
                }
                catch (IOException)
                {
                }
            }
        }

        private static string RedactCredential(string line, string? personCredential)
        {
            string text = line;
            if (!string.IsNullOrEmpty(personCredential))
            {
                text = text.Replace(personCredential, BenchmarkReport.RedactedMarker, StringComparison.Ordinal);
            }

            return text.Replace(
                PersonCredentialPlaceholder,
                BenchmarkReport.RedactedMarker,
                StringComparison.Ordinal);
        }

        private static void CloseEditorLog(StreamWriter? editorLog)
        {
            if (editorLog == null)
            {
                return;
            }

            try
            {
                editorLog.Dispose();
            }
            catch (IOException)
            {
            }
        }

        private static Dictionary<string, JsonElement> ToArguments(
            JsonObject arguments,
            string? personCredential)
        {
            Dictionary<string, JsonElement> converted = new Dictionary<string, JsonElement>();
            foreach (KeyValuePair<string, JsonNode?> pair in arguments)
            {
                JsonNode? value = pair.Value;
                if (string.Equals(pair.Key, "personCredential", StringComparison.OrdinalIgnoreCase)
                    && !string.IsNullOrEmpty(personCredential)
                    && (value == null
                        || (value is JsonValue textValue
                            && textValue.TryGetValue(out string? text)
                            && string.Equals(text, PersonCredentialPlaceholder, StringComparison.Ordinal))))
                {
                    value = JsonValue.Create(personCredential);
                }

                string json = value == null ? "null" : value.ToJsonString();
                converted[pair.Key] = JsonSerializer.Deserialize<JsonElement>(json);
            }

            return converted;
        }

        private static JsonNode? ToPayload(CallToolResult result)
        {
            if (result.StructuredContent is JsonElement structured)
            {
                return JsonNode.Parse(structured.GetRawText());
            }

            foreach (ContentBlock block in result.Content)
            {
                if (block is TextContentBlock text)
                {
                    try
                    {
                        return JsonNode.Parse(text.Text);
                    }
                    catch (JsonException)
                    {
                        return JsonValue.Create(text.Text);
                    }
                }
            }

            return null;
        }

        private static int FreeLoopbackPort()
        {
            using TcpListener listener = new TcpListener(IPAddress.Loopback, 0);
            listener.Start();
            return ((IPEndPoint)listener.LocalEndpoint).Port;
        }

        private static void StopProcess(Process started)
        {
            try
            {
                if (!started.HasExited)
                {
                    started.Kill(true);
                    started.WaitForExit(5000);
                }
            }
            catch (InvalidOperationException)
            {
            }
            finally
            {
                started.Dispose();
            }
        }

        private static string ResolveDotnetHost()
        {
            string? hostPath = Environment.GetEnvironmentVariable("DOTNET_HOST_PATH");
            if (!string.IsNullOrWhiteSpace(hostPath) && File.Exists(hostPath))
            {
                return hostPath;
            }

            string? processPath = Environment.ProcessPath;
            if (processPath != null
                && string.Equals(
                    Path.GetFileNameWithoutExtension(processPath),
                    "dotnet",
                    StringComparison.OrdinalIgnoreCase))
            {
                return processPath;
            }

            return "dotnet";
        }
    }
}
