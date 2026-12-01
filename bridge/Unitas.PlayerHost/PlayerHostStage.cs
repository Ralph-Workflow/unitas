namespace Unitas.PlayerHost
{
    public enum PlayerHostStage
    {
        Ok = 0,
        InvalidArgument = 1,
        BundleInvalid = 2,
        AssemblyLoadFailed = 3,
        BootFailed = 4,
        TickFailed = 5,
        ShutdownFailed = 6,
        NotInitialized = 7,
        AlreadyInitialized = 8,
        BufferTooSmall = 9,
    }
}
