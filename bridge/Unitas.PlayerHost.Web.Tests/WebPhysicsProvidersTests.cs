using System;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine;

namespace Unitas.PlayerHost.Web.Tests
{
    /// <summary>
    /// The web physics providers against a real native runtime library: a body
    /// built through the object ABI keeps its velocity across a tick, and a
    /// raycast probe finds the body the provider created. The test skips with a
    /// printed SKIP line when no native library resolves in the sandbox; the
    /// exit status stays 0 in that case.
    /// </summary>
    public static class WebPhysicsProvidersTests
    {
        private const string LibraryName = "unitas_runtime";

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_new();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_destroy(ulong runtime);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr unitas_runtime_path_buffer(ulong runtime, ulong capacity);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern ulong unitas_runtime_object_create(ulong handle, ulong nameAddress, ulong nameLength);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_object_set_transform(
            ulong handle,
            ulong entity,
            double positionX,
            double positionY,
            double positionZ,
            double rotationX,
            double rotationY,
            double rotationZ,
            double rotationW,
            double scaleX,
            double scaleY,
            double scaleZ);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_object_create_body(
            ulong handle,
            ulong entity,
            uint shape,
            double radius,
            double halfX,
            double halfY,
            double halfZ,
            double height,
            uint isTrigger);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int unitas_runtime_tick(ulong handle, double deltaSeconds);

        public static void Run()
        {
            ZeroRuntimeGuardsReturnFalseAndEmpty();

            if (!NativeLibraryResolves())
            {
                Console.WriteLine(
                    "SKIP: no native runtime library resolved in this sandbox (UNITAS_RUNTIME_LIBRARY="
                    + (Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY") ?? "<unset>")
                    + "); native WebPhysicsProviders roundtrip tests skipped");
                return;
            }

            try
            {
                RuntimeBodyVelocityRoundtripAndRaycastProbe();
            }
            catch (DllNotFoundException)
            {
                Console.WriteLine(
                    "SKIP: the native runtime library could not be bound for the WebPhysicsProviders roundtrip test (UNITAS_RUNTIME_LIBRARY="
                    + (Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY") ?? "<unset>")
                    + ")");
            }
            catch (EntryPointNotFoundException)
            {
                Console.WriteLine(
                    "SKIP: the native runtime library lacks an entry point the WebPhysicsProviders roundtrip test needs (UNITAS_RUNTIME_LIBRARY="
                    + (Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY") ?? "<unset>")
                    + ")");
            }
        }

        private static bool NativeLibraryResolves()
        {
            string? configured = Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY");
            if (!string.IsNullOrEmpty(configured))
            {
                return NativeLibrary.TryLoad(configured, out _);
            }

            string fileName = OperatingSystem.IsWindows() ? "unitas_runtime.dll"
                : OperatingSystem.IsMacOS() ? "libunitas_runtime.dylib"
                : "libunitas_runtime.so";
            return NativeLibrary.TryLoad(fileName, out _);
        }

        private static void ZeroRuntimeGuardsReturnFalseAndEmpty()
        {
            var providers = new WebPhysicsProviders(0);
            Check.That("WebPhysicsProviders implements IPhysicsProvider", providers is IPhysicsProvider);
            Check.That("WebPhysicsProviders implements IPhysicsRigidbodyDepthProvider", providers is IPhysicsRigidbodyDepthProvider);
            Check.That("WebPhysicsProviders implements IPhysics2DProvider", providers is IPhysics2DProvider);
            Check.That("WebPhysicsProviders implements ICharacterControllerProvider", providers is ICharacterControllerProvider);

            Check.That("Zero runtime Raycast returns false", !providers.Raycast(Vector3.zero, Vector3.forward, 10f, -1, false, out _));
            Check.That("Zero runtime TryGetBodyVelocity returns false", !providers.TryGetBodyVelocity(1, out _));
            Check.That("Zero runtime TrySetBodyVelocity returns false", !providers.TrySetBodyVelocity(1, Vector3.one));
            Check.That("Zero runtime TryGetBodyAngularVelocity returns false", !providers.TryGetBodyAngularVelocity(1, out _));
            Check.That("Zero runtime Raycast2D returns false", !providers.Raycast2D(Vector2.zero, Vector2.right, 10f, -1, false, out _));
            Check.That("Zero runtime TryTeleport returns false", !providers.TryTeleport(1, Vector3.zero));
            Check.That("Zero runtime TryGetConfig returns false", !providers.TryGetConfig(1, out _));
            Check.That("Zero runtime TryMove returns false", !providers.TryMove(default, out _));
            Check.That("Zero runtime OverlapSphere returns no colliders", providers.OverlapSphere(Vector3.zero, 1f, -1, false).Length == 0);
            Check.That("Zero runtime RaycastAll returns no hits", providers.RaycastAll(Vector3.zero, Vector3.forward, 10f, -1, false).Length == 0);
        }

        private static void RuntimeBodyVelocityRoundtripAndRaycastProbe()
        {
            ulong runtime = unitas_runtime_new();
            Check.That("the web physics runtime handle is created", runtime != 0);
            if (runtime == 0)
            {
                return;
            }

            try
            {
                var providers = new WebPhysicsProviders(runtime);

                ulong entity = CreateProbeEntity(runtime);
                Check.That("the probe entity is created through the object ABI", entity != 0);
                if (entity == 0)
                {
                    return;
                }

                Check.Equal("the probe body is created through the object ABI", 0, CreateProbeBody(runtime, entity));

                bool wrote = providers.TrySetBodyVelocity(entity, new Vector3(1.5f, 0f, 0f));
                Check.That("the provider writes the body velocity", wrote);

                Check.Equal("the runtime ticks after the velocity write", 0, unitas_runtime_tick(runtime, 0.02));

                bool read = providers.TryGetBodyVelocity(entity, out Vector3 velocity);
                Check.That("the provider reads the body velocity back", read);
                Check.That(
                    "the body velocity roundtrips through the provider",
                    Mathf.Abs(velocity.x - 1.5f) < 0.001f && Mathf.Abs(velocity.y) < 0.001f && Mathf.Abs(velocity.z) < 0.001f);

                bool hitAnything = providers.Raycast(new Vector3(-5f, 0f, 0f), Vector3.right, 20f, -1, false, out RaycastHit hit);
                Check.That("the raycast probe hits the constructed body", hitAnything);
                Check.That("the raycast probe reports the body surface distance", Mathf.Abs(hit.distance - 4.5f) < 0.01f);
                Check.That("the raycast probe reports the hit point", Mathf.Abs(hit.point.x + 0.5f) < 0.01f);

                bool missed = providers.Raycast(new Vector3(-5f, 0f, 50f), Vector3.right, 20f, -1, false, out _);
                Check.That("a raycast that misses the constructed body returns false", !missed);
            }
            finally
            {
                unitas_runtime_destroy(runtime);
            }
        }

        private static ulong CreateProbeEntity(ulong runtime)
        {
            byte[] name = Encoding.UTF8.GetBytes("WebPhysicsProbe");
            IntPtr buffer = unitas_runtime_path_buffer(runtime, (ulong)name.Length);
            if (buffer == IntPtr.Zero)
            {
                return 0;
            }

            Marshal.Copy(name, 0, buffer, name.Length);
            ulong entity = unitas_runtime_object_create(runtime, (ulong)buffer.ToInt64(), (ulong)name.Length);
            if (entity == 0)
            {
                return 0;
            }

            unitas_runtime_object_set_transform(runtime, entity, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1);
            return entity;
        }

        private static int CreateProbeBody(ulong runtime, ulong entity)
        {
            // Shape 0 is a sphere; it lands on the entity transform at the origin.
            return unitas_runtime_object_create_body(runtime, entity, 0, 0.5, 0, 0, 0, 0, 0);
        }
    }
}
