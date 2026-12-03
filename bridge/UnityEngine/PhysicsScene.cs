using System;

namespace UnityEngine
{
    /// <summary>
    /// The physics operations a provider adds for the physics scenes that own
    /// a world of their own.
    /// </summary>
    public interface ILocalPhysicsProvider
    {
        /// <summary>Advances a local physics scene by the requested step.</summary>
        bool SimulateLocalPhysicsScene(int sceneHandle, float step);
    }

    /// <summary>
    /// A physics scene that owns a world of its own. A scene loaded with a
    /// local physics mode has one: it advances only when its own Simulate
    /// runs, and the default physics scene never sees its bodies.
    /// </summary>
    public readonly struct PhysicsScene : IEquatable<PhysicsScene>
    {
        /// <summary>
        /// The handle of the local physics scene, or zero when the scene shares
        /// the default physics world.
        /// </summary>
        internal int handle { get; }

        public PhysicsScene(int handle)
        {
            this.handle = handle;
        }

        /// <summary>Reports whether the scene owns a physics world of its own.</summary>
        public bool IsValid() => handle != 0;

        /// <summary>Advances the physics scene by the requested step.</summary>
        public void Simulate(float step)
        {
            if (!IsValid())
            {
                Debug.LogError("PhysicsScene.Simulate(...) needs a scene that owns a physics world of its own.");
                return;
            }
            if (!float.IsFinite(step) || step <= 0f)
            {
                return;
            }
            if (Physics.Provider is ILocalPhysicsProvider provider)
            {
                provider.SimulateLocalPhysicsScene(handle, step);
            }
        }

        public bool Equals(PhysicsScene other) => handle == other.handle;

        public override bool Equals(object? obj) => obj is PhysicsScene scene && Equals(scene);

        public override int GetHashCode() => handle;

        public static bool operator ==(PhysicsScene left, PhysicsScene right) => left.Equals(right);

        public static bool operator !=(PhysicsScene left, PhysicsScene right) => !left.Equals(right);
    }
}
