using System;

namespace Unitas.PlayerHost.Web.Tests
{
    public static class Program
    {
        public static int Main()
        {
            SceneFactsTests.Run();
            ScriptExecutionTests.Run();
            HostInteropTests.Run();
            return Check.FailureCount == 0 ? 0 : 1;
        }
    }
}
