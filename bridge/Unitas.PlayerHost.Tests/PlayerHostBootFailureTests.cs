using System;
using System.Diagnostics;
using System.IO;

namespace Unitas.PlayerHost.Tests
{
    public static class PlayerHostBootFailureTests
    {
        private const string ChildArgument = "--boot-failure-probe";

        public static bool IsChildProcess(string[] args)
        {
            return args.Length == 1 && string.Equals(args[0], ChildArgument, StringComparison.Ordinal);
        }

        public static int RunChildProcess()
        {
            string invalidScenePath = Path.Combine(Path.GetTempPath(), "invalid\0scene.unity");
            return PlayerHostCore.Init(1UL, Path.GetTempPath(), Path.GetTempPath(), invalidScenePath);
        }

        public static void Run()
        {
            var startInfo = new ProcessStartInfo("dotnet")
            {
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
            };
            startInfo.ArgumentList.Add(typeof(Program).Assembly.Location);
            startInfo.ArgumentList.Add(ChildArgument);

            using Process? process = Process.Start(startInfo);
            Check.That("boot failure probe process starts", process != null);
            if (process == null)
            {
                return;
            }

            process.StandardOutput.ReadToEnd();
            string error = process.StandardError.ReadToEnd();
            process.WaitForExit();

            Check.Equal("boot failure preserves the BootFailed stage", (int)PlayerHostStage.BootFailed, process.ExitCode);
            Check.That("boot failure reports the exception type", error.Contains("System.ArgumentException", StringComparison.Ordinal));
            Check.That("boot failure reports the exception message", error.Contains("Null character in path", StringComparison.Ordinal));
            Check.That("boot failure reports the exception stack trace", error.Contains("at Unitas.PlayerHost.PlayerHostCore.Init", StringComparison.Ordinal));
        }
    }
}
