using System;
using System.Linq;
using System.Runtime.InteropServices;
using Unitas.Bridge;
using UnityEngine;
using UnityEngine.Playables;
using UnityEngine.SceneManagement;

namespace Unitas.Bridge.Tests
{
    /// <summary>
    /// The playable director surface: the managed wrapper drives the native
    /// timeline, and the emitted declarations keep the pinned native widths.
    /// </summary>
    public static class PlayableDirectorTests
    {
        public static void Run()
        {
            ManagedDirectorDrivesTheNativeTimeline();
            ReadOnlyGettersDoNotCreateNativeState();
            DestroyingTheDirectorReleasesTheNativeHandle();
            CallsAgainstADisposedHostAreSafe();
            NativeDeclarationsKeepThePinnedWidths();
            DirectorsAreIsolatedFromEachOther();
            ANullProviderAnswersTheDefaults();
            ASceneReloadReleasesTheNativeDirector();
            ASceneUnloadReleasesTheNativeDirector();
        }

        private static void ManagedDirectorDrivesTheNativeTimeline()
        {
            using (BridgeHost host = new BridgeHost())
            {
                if (!ReferenceEquals(PlayableDirector.Provider, host))
                {
                    throw new InvalidOperationException("BridgeHost did not register as PlayableDirector.Provider.");
                }

                GameObject owner = new GameObject("DirectorOwner");
                try
                {
                    PlayableDirector director = owner.AddComponent<PlayableDirector>();

                    Check.Equal("The director starts paused", (int)PlayState.Paused, (int)director.state);
                    Check.Equal("The director holds the last frame by default", (int)DirectorWrapMode.Hold, (int)director.wrapMode);
                    Check.Equal("The empty timeline has no duration", 0.0, director.duration);

                    director.wrapMode = DirectorWrapMode.Loop;
                    Check.Equal("The native keeps the loop wrap mode", (int)DirectorWrapMode.Loop, (int)director.wrapMode);

                    director.wrapMode = DirectorWrapMode.None;
                    Check.Equal("The native keeps the none wrap mode", (int)DirectorWrapMode.None, (int)director.wrapMode);

                    director.wrapMode = DirectorWrapMode.Hold;
                    Check.Equal("The native keeps the hold wrap mode", (int)DirectorWrapMode.Hold, (int)director.wrapMode);

                    // The runtime clamps the time to the duration of the timeline,
                    // so the value that comes back is the one the runtime holds.
                    director.time = 1.25;
                    Check.Equal("The native clamps the time to the empty timeline", 0.0, director.time);

                    director.Play();
                    Check.Equal("The native plays the director", (int)PlayState.Playing, (int)director.state);

                    director.Pause();
                    Check.Equal("The native pauses the director", (int)PlayState.Paused, (int)director.state);

                    director.Evaluate();
                    director.Stop();
                    Check.Equal("The native stops the director", (int)PlayState.Paused, (int)director.state);
                    Check.Equal("The native rewinds a stopped director", 0.0, director.time);
                }
                finally
                {
                    UnityEngine.Object.Destroy(owner);
                }
            }

            if (PlayableDirector.Provider != null)
            {
                throw new InvalidOperationException("BridgeHost.Dispose did not clear PlayableDirector.Provider.");
            }
        }

        private static void ReadOnlyGettersDoNotCreateNativeState()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject owner = new GameObject("ReadOnlyDirectorOwner");
                try
                {
                    PlayableDirector director = owner.AddComponent<PlayableDirector>();

                    // A read of the native state never brings a director to life, so the
                    // getters answer the inert defaults until a mutator asks for one.
                    Check.Equal("A fresh director has no duration", 0.0, director.duration);
                    Check.Equal("A fresh director has no time", 0.0, director.time);
                    Check.Equal("A fresh director is paused", (int)PlayState.Paused, (int)director.state);
                    Check.Equal("A fresh director holds the last frame", (int)DirectorWrapMode.Hold, (int)director.wrapMode);

                    // The mutator still brings the native director to life.
                    director.Play();
                    Check.Equal("The native plays the director", (int)PlayState.Playing, (int)director.state);
                    director.Stop();
                    Check.Equal("The native stops the director", (int)PlayState.Paused, (int)director.state);
                }
                finally
                {
                    UnityEngine.Object.Destroy(owner);
                }
            }
        }

        private static void DestroyingTheDirectorReleasesTheNativeHandle()
        {
            using (BridgeHost host = new BridgeHost())
            {
                IPlayableDirectorProvider? provider = PlayableDirector.Provider;
                if (provider == null)
                {
                    throw new InvalidOperationException("The playable director provider is missing.");
                }

                GameObject owner = new GameObject("DestroyedDirectorOwner");
                try
                {
                    PlayableDirector director = owner.AddComponent<PlayableDirector>();
                    director.Play();
                    Check.Equal("The native plays the director", (int)PlayState.Playing, (int)director.state);

                    UnityEngine.Object.Destroy(director);
                    UnityEngine.Object.DestroyPendingDestroys();

                    Check.Equal("The destroyed director holds no native state", (int)PlayState.Paused, (int)provider.GetState(director));
                    Check.Equal("The destroyed director holds no native time", 0.0, provider.GetTime(director));

                    bool threw = false;
                    try
                    {
                        _ = director.time;
                    }
                    catch (MissingReferenceException)
                    {
                        threw = true;
                    }

                    Check.That("The destroyed director throws on access", threw);

                    // Releasing a director twice must not throw.
                    provider.Destroy(director);
                }
                finally
                {
                    UnityEngine.Object.Destroy(owner);
                }
            }
        }

        private static void CallsAgainstADisposedHostAreSafe()
        {
            BridgeHost host = new BridgeHost();
            IPlayableDirectorProvider? provider = PlayableDirector.Provider;
            if (provider == null)
            {
                throw new InvalidOperationException("The playable director provider is missing.");
            }

            GameObject owner = new GameObject("DisposedDirectorOwner");
            PlayableDirector director = owner.AddComponent<PlayableDirector>();
            director.Play();

            host.Dispose();

            Check.Equal("A disposed host answers the time", 0.0, provider.GetTime(director));
            Check.Equal("A disposed host answers the duration", 0.0, provider.GetDuration(director));
            Check.Equal("A disposed host answers the state", (int)PlayState.Paused, (int)provider.GetState(director));
            Check.Equal("A disposed host answers the wrap mode", (int)DirectorWrapMode.Hold, (int)provider.GetWrapMode(director));

            // The teardown of a component whose host is gone must not throw.
            provider.Destroy(director);

            UnityEngine.Object.Destroy(owner);
        }

        private static void DirectorsAreIsolatedFromEachOther()
        {
            using (BridgeHost host = new BridgeHost())
            {
                GameObject firstOwner = new GameObject("FirstDirectorOwner");
                GameObject secondOwner = new GameObject("SecondDirectorOwner");
                try
                {
                    PlayableDirector first = firstOwner.AddComponent<PlayableDirector>();
                    PlayableDirector second = secondOwner.AddComponent<PlayableDirector>();

                    first.wrapMode = DirectorWrapMode.Loop;
                    second.wrapMode = DirectorWrapMode.None;
                    first.Play();

                    Check.Equal("The first director keeps its own wrap mode", (int)DirectorWrapMode.Loop, (int)first.wrapMode);
                    Check.Equal("The second director keeps its own wrap mode", (int)DirectorWrapMode.None, (int)second.wrapMode);
                    Check.Equal("The first director plays", (int)PlayState.Playing, (int)first.state);
                    Check.Equal("The second director stays paused", (int)PlayState.Paused, (int)second.state);

                    second.Play();
                    first.Stop();

                    Check.Equal("The stopped director is paused", (int)PlayState.Paused, (int)first.state);
                    Check.Equal("The other director keeps playing", (int)PlayState.Playing, (int)second.state);
                    Check.Equal("The first director keeps its own wrap mode", (int)DirectorWrapMode.Loop, (int)first.wrapMode);
                    Check.Equal("The second director keeps its own wrap mode", (int)DirectorWrapMode.None, (int)second.wrapMode);
                }
                finally
                {
                    UnityEngine.Object.Destroy(firstOwner);
                    UnityEngine.Object.Destroy(secondOwner);
                }
            }
        }

        private static void ANullProviderAnswersTheDefaults()
        {
            using (BridgeHost host = new BridgeHost())
            {
                IPlayableDirectorProvider? provider = PlayableDirector.Provider;
                if (provider == null)
                {
                    throw new InvalidOperationException("The playable director provider is missing.");
                }

                GameObject owner = new GameObject("NullProviderDirectorOwner");
                try
                {
                    PlayableDirector director = owner.AddComponent<PlayableDirector>();

                    PlayableDirector.Provider = null;
                    try
                    {
                        Check.Equal("A director without a provider has no time", 0.0, director.time);
                        Check.Equal("A director without a provider has no duration", 0.0, director.duration);
                        Check.Equal("A director without a provider is paused", (int)PlayState.Paused, (int)director.state);
                        Check.Equal("A director without a provider holds the last frame", (int)DirectorWrapMode.Hold, (int)director.wrapMode);
                    }
                    finally
                    {
                        PlayableDirector.Provider = provider;
                    }
                }
                finally
                {
                    UnityEngine.Object.Destroy(owner);
                }
            }
        }

        private static void ASceneReloadReleasesTheNativeDirector()
        {
            FakeSceneProvider scenes = new FakeSceneProvider("assets/Level1.unity", "assets/Level2.unity");
            FakeSceneBackend backend = new FakeSceneBackend();
            using (BridgeHost host = new BridgeHost())
            {
                host.Provider = scenes;
                host.Backend = backend;

                IPlayableDirectorProvider? provider = PlayableDirector.Provider;
                if (provider == null)
                {
                    throw new InvalidOperationException("The playable director provider is missing.");
                }

                SceneManager.LoadScene("Level1", LoadSceneMode.Single);

                GameObject owner = new GameObject("ReloadedDirectorOwner");
                PlayableDirector director = owner.AddComponent<PlayableDirector>();
                director.Play();
                Check.Equal("The native plays the director", (int)PlayState.Playing, (int)provider.GetState(director));

                // A single-mode load destroys the objects of the replaced scene, and the
                // teardown has to take the native director with it.
                SceneManager.LoadScene("Level2", LoadSceneMode.Single);

                Check.Equal("The scene teardown releases the native director", (int)PlayState.Paused, (int)provider.GetState(director));
                Check.Equal("The scene teardown releases the native time", 0.0, provider.GetTime(director));
                Check.Equal("The scene teardown releases the native wrap mode", (int)DirectorWrapMode.Hold, (int)provider.GetWrapMode(director));
            }
        }

        private static void ASceneUnloadReleasesTheNativeDirector()
        {
            FakeSceneProvider scenes = new FakeSceneProvider("assets/Level1.unity", "assets/Level2.unity");
            FakeSceneBackend backend = new FakeSceneBackend();
            using (BridgeHost host = new BridgeHost())
            {
                host.Provider = scenes;
                host.Backend = backend;

                IPlayableDirectorProvider? provider = PlayableDirector.Provider;
                if (provider == null)
                {
                    throw new InvalidOperationException("The playable director provider is missing.");
                }

                SceneManager.LoadScene("Level1", LoadSceneMode.Single);

                GameObject owner = new GameObject("UnloadedDirectorOwner");
                PlayableDirector director = owner.AddComponent<PlayableDirector>();
                director.Play();
                Check.Equal("The native plays the unloaded director", (int)PlayState.Playing, (int)provider.GetState(director));

                // An unload takes the objects of the scene with it, and the teardown
                // has to take the native director with them.
                SceneManager.UnloadScene("Level1");

                Check.Equal("The scene unload releases the native director", (int)PlayState.Paused, (int)provider.GetState(director));
                Check.Equal("The scene unload releases the native time", 0.0, provider.GetTime(director));
                Check.Equal("The scene unload releases the native wrap mode", (int)DirectorWrapMode.Hold, (int)provider.GetWrapMode(director));
            }
        }

        private static void NativeDeclarationsKeepThePinnedWidths()
        {
            AssertDeclaration("unitas_runtime_director_create", typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_destroy", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_play", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_pause", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_stop", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_evaluate", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_get_time", typeof(double), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_set_time", typeof(int), typeof(ulong), typeof(ulong), typeof(double));
            AssertDeclaration("unitas_runtime_director_get_duration", typeof(double), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_get_state", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_get_wrap_mode", typeof(int), typeof(ulong), typeof(ulong));
            AssertDeclaration("unitas_runtime_director_set_wrap_mode", typeof(int), typeof(ulong), typeof(ulong), typeof(int));
        }

        private static void AssertDeclaration(string name, Type returnType, params Type[] parameterTypes)
        {
            var method = typeof(RuntimeInterop).GetMethods().FirstOrDefault(candidate => candidate.Name == name);
            Check.That(name + " is declared", method != null);
            if (method == null)
            {
                return;
            }

            Check.That(name + " returns the pinned type", method.ReturnType == returnType);
            var parameters = method.GetParameters();
            Check.Equal(name + " takes the pinned parameter count", parameterTypes.Length, parameters.Length);
            for (int index = 0; index < parameterTypes.Length && index < parameters.Length; index++)
            {
                Check.That(name + " parameter " + index + " keeps the pinned width", parameters[index].ParameterType == parameterTypes[index]);
            }

            var import = (DllImportAttribute?)Attribute.GetCustomAttribute(method, typeof(DllImportAttribute));
            Check.That(name + " is a native import", import != null);
            if (import == null)
            {
                return;
            }

            Check.Equal(name + " imports the runtime library", "unitas_runtime", import.Value);
            Check.That(name + " uses the cdecl calling convention", import.CallingConvention == CallingConvention.Cdecl);
        }
    }
}
