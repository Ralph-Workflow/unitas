using System;

namespace Unitas.BindingCostProbe
{
    public static class Check
    {
        public static int FailureCount { get; private set; }

        public static void That(string name, bool condition)
        {
            if (condition)
            {
                Console.WriteLine("PASS: " + name);
                return;
            }

            FailureCount++;
            Console.WriteLine("FAIL: " + name);
        }
    }
}
