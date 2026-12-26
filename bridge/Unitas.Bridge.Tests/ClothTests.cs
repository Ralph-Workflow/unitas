using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class ClothTests
    {
        public static void Run()
        {
            TestManagedAbiDeclarations();
            TestClothDrivesTheNativeCloth();
            TestClothBindsToANativeCloth();
        }

        private delegate int ClothCreate(ulong handle, ulong entity, UIntPtr paramsAddress, ulong paramsLength);

        private delegate int ClothSetDamping(ulong handle, ulong entity, double damping);

        private delegate int ClothAssignCapsuleCollider(ulong handle, ulong entity, ulong colliderEntity, double radius, double height, uint direction);

        private delegate int ClothClearColliders(ulong handle, ulong entity);

        private delegate int ClothClearTransformMotion(ulong handle, ulong entity);

        private delegate int ClothParticleCount(ulong handle, ulong entity);

        private delegate int ClothGetParticles(ulong handle, ulong entity, UIntPtr outBuffer, uint maxParticles);

        private delegate int ClothContactCount(ulong handle, ulong entity);

        private delegate int ClothDestroy(ulong handle, ulong entity);

        /// <summary>
        /// The managed imports must carry the pinned native cloth ABI: the entry point
        /// name, the parameter widths and the cdecl convention of every cloth call.
        /// </summary>
        private static void TestManagedAbiDeclarations()
        {
            ClothCreate create = RuntimeInterop.unitas_runtime_cloth_create;
            ClothSetDamping setDamping = RuntimeInterop.unitas_runtime_cloth_set_damping;
            ClothAssignCapsuleCollider assignCapsule = RuntimeInterop.unitas_runtime_cloth_assign_capsule_collider;
            ClothClearColliders clearColliders = RuntimeInterop.unitas_runtime_cloth_clear_colliders;
            ClothClearTransformMotion clearTransformMotion = RuntimeInterop.unitas_runtime_cloth_clear_transform_motion;
            ClothParticleCount particleCount = RuntimeInterop.unitas_runtime_cloth_particle_count;
            ClothGetParticles getParticles = RuntimeInterop.unitas_runtime_cloth_get_particles;
            ClothContactCount contactCount = RuntimeInterop.unitas_runtime_cloth_contact_count;
            ClothDestroy destroy = RuntimeInterop.unitas_runtime_cloth_destroy;

            CheckAbi(
                "unitas_runtime_cloth_create",
                create,
                typeof(ulong),
                typeof(ulong),
                typeof(UIntPtr),
                typeof(ulong));
            CheckAbi(
                "unitas_runtime_cloth_set_damping",
                setDamping,
                typeof(ulong),
                typeof(ulong),
                typeof(double));
            CheckAbi(
                "unitas_runtime_cloth_assign_capsule_collider",
                assignCapsule,
                typeof(ulong),
                typeof(ulong),
                typeof(ulong),
                typeof(double),
                typeof(double),
                typeof(uint));
            CheckAbi("unitas_runtime_cloth_clear_colliders", clearColliders, typeof(ulong), typeof(ulong));
            CheckAbi("unitas_runtime_cloth_clear_transform_motion", clearTransformMotion, typeof(ulong), typeof(ulong));
            CheckAbi("unitas_runtime_cloth_particle_count", particleCount, typeof(ulong), typeof(ulong));
            CheckAbi(
                "unitas_runtime_cloth_get_particles",
                getParticles,
                typeof(ulong),
                typeof(ulong),
                typeof(UIntPtr),
                typeof(uint));
            CheckAbi("unitas_runtime_cloth_contact_count", contactCount, typeof(ulong), typeof(ulong));
            CheckAbi("unitas_runtime_cloth_destroy", destroy, typeof(ulong), typeof(ulong));
        }

        private static void CheckAbi(string name, Delegate entryPoint, params Type[] parameterTypes)
        {
            Check.Equal(name + " entry point name", name, entryPoint.Method.Name);
            var parameters = entryPoint.Method.GetParameters();
            Check.Equal(name + " parameter count", parameterTypes.Length, parameters.Length);
            for (int index = 0; index < parameterTypes.Length; index++)
            {
                Check.That(
                    name + " parameter " + index + " type",
                    parameters[index].ParameterType == parameterTypes[index]);
            }
            DllImportAttribute? attribute = (DllImportAttribute?)Attribute.GetCustomAttribute(
                entryPoint.Method,
                typeof(DllImportAttribute));
            Check.That(name + " is a native import", attribute != null);
            Check.That(
                name + " imports the runtime library",
                attribute != null && attribute.Value == "unitas_runtime");
            Check.That(
                name + " uses the cdecl convention",
                attribute != null && attribute.CallingConvention == CallingConvention.Cdecl);
        }

        /// <summary>
        /// The managed cloth creates, tunes and queries the native cloth of its owner.
        /// </summary>
        private static void TestClothDrivesTheNativeCloth()
        {
            FakeClothProvider cloth = new FakeClothProvider();
            FakeRuntimeObjectProvider runtime = new FakeRuntimeObjectProvider();
            IClothProvider? savedCloth = ClothProvider.Provider;
            IRuntimeObjectProvider? savedRuntime = RuntimeObjectProvider.Current;
            ClothProvider.Provider = cloth;
            RuntimeObjectProvider.Current = runtime;
            try
            {
                GameObject sheet = new GameObject("ClothSheet");
                Cloth component = sheet.AddComponent<Cloth>();
                Check.That("the cloth sheet owns a native entity", sheet.NativeEntityId != 0UL);
                Check.Equal("a fresh cloth creates no native cloth", 0, cloth.CreateCount);

                component.width = 2f;
                Check.Equal("setting the width creates the native cloth", 1, cloth.CreateCount);
                Check.Equal("the created cloth carries the width", 2f, cloth.Width);
                Check.Equal("the created cloth carries the default height", 1f, cloth.Height);
                Check.Equal("the created cloth carries the default resolution x", 5, cloth.ResolutionX);
                Check.Equal("the created cloth carries the default resolution y", 5, cloth.ResolutionY);
                Check.Equal("the created cloth carries the default mass", 1f, cloth.Mass);
                Check.Equal("the created cloth carries the default damping", 0.98f, cloth.Damping);
                Check.Equal("the created cloth carries the default particle radius", 0.05f, cloth.ParticleRadius);
                Check.That(
                    "the created cloth belongs to the entity of its owner",
                    cloth.Entity == sheet.NativeEntityId);

                component.height = 3f;
                component.resolutionX = 4;
                component.resolutionY = 6;
                component.mass = 2.5f;
                component.particleRadius = 0.1f;
                Check.Equal("every description change recreates the native cloth", 6, cloth.CreateCount);
                Check.Equal("the recreated cloth carries the width", 2f, cloth.Width);
                Check.Equal("the recreated cloth carries the height", 3f, cloth.Height);
                Check.Equal("the recreated cloth carries the resolution x", 4, cloth.ResolutionX);
                Check.Equal("the recreated cloth carries the resolution y", 6, cloth.ResolutionY);
                Check.Equal("the recreated cloth carries the mass", 2.5f, cloth.Mass);
                Check.Equal("the recreated cloth carries the particle radius", 0.1f, cloth.ParticleRadius);

                component.damping = 0.5f;
                Check.That("setting the damping tunes the native cloth", cloth.DampingCalls == 1);
                Check.Equal("the tuned cloth carries the damping", 0.5f, cloth.Damping);
                Check.Equal("tuning the damping does not recreate the native cloth", 6, cloth.CreateCount);

                component.capsuleColliders = new ClothCapsuleCollider[]
                {
                    new ClothCapsuleCollider(77UL, 0.5f, 2f, 1),
                };
                Check.That("assigning capsule colliders clears the native colliders", cloth.ClearedColliders == 1);
                Check.Equal("assigning capsule colliders assigns one capsule", 1, cloth.AssignedColliders);
                Check.That(
                    "the assigned capsule carries the entity of its collider",
                    cloth.ColliderEntity == 77UL);
                Check.Equal("the assigned capsule carries its radius", 0.5f, cloth.ColliderRadius);
                Check.Equal("the assigned capsule carries its height", 2f, cloth.ColliderHeight);
                Check.Equal("the assigned capsule carries its direction", 1, cloth.ColliderDirection);

                cloth.Vertices = new Vector3[]
                {
                    new Vector3(1f, 2f, 3f),
                    new Vector3(4f, 5f, 6f),
                };
                Vector3[] vertices = component.vertices;
                Check.Equal("the cloth reads the native particles", 2, vertices.Length);
                Check.Equal("the first particle carries its x", 1f, vertices[0].x);
                Check.Equal("the first particle carries its y", 2f, vertices[0].y);
                Check.Equal("the first particle carries its z", 3f, vertices[0].z);
                Check.Equal("the second particle carries its x", 4f, vertices[1].x);

                cloth.ParticleCount = 25;
                cloth.ContactCount = 3;
                Check.Equal("the cloth reads the native particle count", 25, component.particleCount);
                Check.Equal("the cloth reads the native contact count", 3, component.contactCount);

                component.ClearTransformMotion();
                Check.Equal("clearing the transform motion reaches the native cloth", 1, cloth.ClearedTransformMotion);

                Check.That("releasing the native cloth reaches the native cloth", component.ReleaseNativeCloth());
                Check.Equal("releasing the native cloth destroys the native cloth", 1, cloth.Destroyed);
            }
            finally
            {
                ClothProvider.Provider = savedCloth;
                RuntimeObjectProvider.Current = savedRuntime;
            }
        }

        /// <summary>
        /// A game object whose entity owns a native cloth exposes it as a cloth component.
        /// </summary>
        private static void TestClothBindsToANativeCloth()
        {
            FakeClothProvider cloth = new FakeClothProvider();
            FakeRuntimeObjectProvider runtime = new FakeRuntimeObjectProvider();
            IClothProvider? savedCloth = ClothProvider.Provider;
            IRuntimeObjectProvider? savedRuntime = RuntimeObjectProvider.Current;
            ClothProvider.Provider = cloth;
            RuntimeObjectProvider.Current = runtime;
            try
            {
                GameObject sheet = new GameObject("NativeClothSheet");
                cloth.ParticleCount = 0;
                Cloth.BindNativeCloth(sheet);
                Check.That("an entity without a native cloth binds no cloth component", sheet.GetComponent<Cloth>() == null);

                cloth.ParticleCount = 25;
                Cloth.BindNativeCloth(sheet);
                Cloth? bound = sheet.GetComponent<Cloth>();
                Check.That("an entity with a native cloth binds a cloth component", bound != null);
                Check.Equal("the bound cloth reads the native particle count", 25, bound != null ? bound.particleCount : 0);
                Check.Equal("binding a cloth component creates no native cloth", 0, cloth.CreateCount);
            }
            finally
            {
                ClothProvider.Provider = savedCloth;
                RuntimeObjectProvider.Current = savedRuntime;
            }
        }

        private sealed class FakeClothProvider : IClothProvider
        {
            public readonly List<string> Calls = new List<string>();

            /// <summary>The number of native cloths the component created.</summary>
            public int CreateCount
            {
                get
                {
                    int count = 0;
                    foreach (string call in Calls)
                    {
                        if (call == "create")
                        {
                            count++;
                        }
                    }

                    return count;
                }
            }
            public ulong Entity;
            public float Width;
            public float Height;
            public int ResolutionX;
            public int ResolutionY;
            public float Mass;
            public float Damping;
            public float ParticleRadius;
            public int DampingCalls;
            public int ClearedColliders;
            public int AssignedColliders;
            public ulong ColliderEntity;
            public float ColliderRadius;
            public float ColliderHeight;
            public int ColliderDirection;
            public int ClearedTransformMotion;
            public int Destroyed;
            public int ParticleCount;
            public int ContactCount;
            public Vector3[] Vertices = Array.Empty<Vector3>();

            public bool TryCreateCloth(
                ulong entity,
                float width,
                float height,
                int resolutionX,
                int resolutionY,
                float mass,
                float damping,
                float particleRadius)
            {
                Calls.Add("create");
                Entity = entity;
                Width = width;
                Height = height;
                ResolutionX = resolutionX;
                ResolutionY = resolutionY;
                Mass = mass;
                Damping = damping;
                ParticleRadius = particleRadius;
                return true;
            }

            public bool TrySetClothDamping(ulong entity, float damping)
            {
                Calls.Add("set damping");
                DampingCalls++;
                Damping = damping;
                return true;
            }

            public bool TryAssignClothCapsuleCollider(
                ulong entity,
                ulong colliderEntity,
                float radius,
                float height,
                int direction)
            {
                Calls.Add("assign capsule collider");
                AssignedColliders++;
                ColliderEntity = colliderEntity;
                ColliderRadius = radius;
                ColliderHeight = height;
                ColliderDirection = direction;
                return true;
            }

            public bool TryClearClothColliders(ulong entity)
            {
                Calls.Add("clear colliders");
                ClearedColliders++;
                return true;
            }

            public bool TryClearClothTransformMotion(ulong entity)
            {
                Calls.Add("clear transform motion");
                ClearedTransformMotion++;
                return true;
            }

            public bool TryGetClothParticleCount(ulong entity, out int particleCount)
            {
                Calls.Add("particle count");
                particleCount = ParticleCount;
                return true;
            }

            public bool TryGetClothVertices(ulong entity, out Vector3[] vertices)
            {
                Calls.Add("vertices");
                vertices = Vertices;
                return true;
            }

            public bool TryGetClothContactCount(ulong entity, out int contactCount)
            {
                Calls.Add("contact count");
                contactCount = ContactCount;
                return true;
            }

            public bool TryDestroyCloth(ulong entity)
            {
                Calls.Add("destroy");
                Destroyed++;
                return true;
            }
        }

        private sealed class FakeRuntimeObjectProvider : IRuntimeObjectProvider
        {
            private ulong _nextEntity = 1001UL;

            public ulong CreateRuntimeObject(string name)
            {
                ulong entity = _nextEntity;
                _nextEntity++;
                return entity;
            }

            public Component? CreateRuntimeScript(ulong entity, Type scriptType)
            {
                return null;
            }

            public bool SetRuntimeTransform(ulong entity, Vector3 position, Quaternion rotation, Vector3 scale)
            {
                return true;
            }

            public bool SetRuntimeParent(ulong child, ulong parent)
            {
                return true;
            }

            public ulong GetRuntimeParent(ulong child)
            {
                return 0UL;
            }

            public bool CreateRuntimeBody(
                ulong entity,
                RuntimeColliderShape shape,
                float radius,
                Vector3 halfExtents,
                float height,
                bool isTrigger)
            {
                return true;
            }

            public bool DestroyRuntimeObject(ulong entity)
            {
                return true;
            }
        }
    }
}
