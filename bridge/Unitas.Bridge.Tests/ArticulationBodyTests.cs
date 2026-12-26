using System;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Unitas.Bridge.Tests
{
    public static class ArticulationBodyTests
    {
        private const int TickCount = 60;

        private const double TickSeconds = 0.02;

        private const ulong NativeArticulationEntity = 42UL;

        public static void Run()
        {
            TestManagedAbiDeclarations();
            TestArticulationDrivesTheNativeArticulation();
            TestArticulationBindsToANativeArticulation();
            TestNativeArticulationCreatesStepsAndDestroys();
        }

        private delegate int ArticulationCreate(ulong handle, ulong entity, ulong inBuffer);

        private delegate int ArticulationConfigure(ulong handle, ulong entity, ulong inBuffer);

        private delegate int ArticulationState(ulong handle, ulong entity, ulong outBuffer);

        private delegate int ArticulationDestroy(ulong handle, ulong entity);

        /// <summary>
        /// The managed imports must carry the pinned native articulation ABI: the entry
        /// point name, the parameter widths and the cdecl convention of every call.
        /// </summary>
        private static void TestManagedAbiDeclarations()
        {
            ArticulationCreate create = RuntimeInterop.unitas_runtime_articulation_create;
            ArticulationConfigure configure = RuntimeInterop.unitas_runtime_articulation_configure;
            ArticulationState state = RuntimeInterop.unitas_runtime_articulation_state;
            ArticulationDestroy destroy = RuntimeInterop.unitas_runtime_articulation_destroy;

            CheckAbi(
                "unitas_runtime_articulation_create",
                create,
                typeof(ulong),
                typeof(ulong),
                typeof(ulong));
            CheckAbi(
                "unitas_runtime_articulation_configure",
                configure,
                typeof(ulong),
                typeof(ulong),
                typeof(ulong));
            CheckAbi(
                "unitas_runtime_articulation_state",
                state,
                typeof(ulong),
                typeof(ulong),
                typeof(ulong));
            CheckAbi("unitas_runtime_articulation_destroy", destroy, typeof(ulong), typeof(ulong));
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
        /// The managed articulation creates, tunes, queries and destroys the native
        /// articulation of its owner, and the native solver refuses a fixed joint.
        /// </summary>
        private static void TestArticulationDrivesTheNativeArticulation()
        {
            FakeArticulationProvider articulation = new FakeArticulationProvider();
            FakeRuntimeObjectProvider runtime = new FakeRuntimeObjectProvider();
            IArticulationProvider? savedArticulation = ArticulationProvider.Provider;
            IRuntimeObjectProvider? savedRuntime = RuntimeObjectProvider.Current;
            ArticulationProvider.Provider = articulation;
            RuntimeObjectProvider.Current = runtime;
            try
            {
                GameObject parent = new GameObject("ArticulationParent");
                GameObject sheet = new GameObject("ArticulationSheet");
                ArticulationBody component = sheet.AddComponent<ArticulationBody>();
                Check.That("the articulation sheet owns a native entity", sheet.NativeEntityId != 0UL);
                Check.Equal("a fresh articulation creates no native articulation", 0, articulation.CreateCount);

                component.jointType = ArticulationJointType.FixedJoint;
                Check.That("the fixed joint is refused", !component.Create());
                Check.Equal(
                    "the refused fixed joint creates no native articulation",
                    0,
                    articulation.CreateCount);

                component.jointType = ArticulationJointType.RevoluteJoint;
                component.parentEntity = parent.NativeEntityId;
                component.anchorPosition = new Vector3(0f, 0f, 0f);
                component.anchorAxis = new Vector3(0f, 1f, 0f);
                component.xDrive = new ArticulationDrive
                {
                    lowerLimit = -1f,
                    upperLimit = 1f,
                    stiffness = 10f,
                    damping = 1f,
                    target = 0.5f,
                };

                // Every description change recreates the native articulation, so the
                // count covers only the create that the explicit call performs.
                articulation.CreateCount = 0;
                Check.That("the revolute articulation is created", component.Create());
                Check.Equal("the create reaches the native articulation once", 1, articulation.CreateCount);
                Check.That(
                    "the created articulation belongs to the entity of its owner",
                    articulation.Entity == sheet.NativeEntityId);
                Check.That(
                    "the created articulation carries the revolute joint type",
                    articulation.JointType == ArticulationJointType.RevoluteJoint);
                Check.That(
                    "the created articulation carries the entity of its parent",
                    articulation.ParentEntity == parent.NativeEntityId);
                Check.Equal("the created articulation carries the anchor x", 0f, articulation.Anchor.x);
                Check.Equal("the created articulation carries the anchor y", 0f, articulation.Anchor.y);
                Check.Equal("the created articulation carries the anchor z", 0f, articulation.Anchor.z);
                Check.Equal("the created articulation carries the axis x", 0f, articulation.Axis.x);
                Check.Equal("the created articulation carries the axis y", 1f, articulation.Axis.y);
                Check.Equal("the created articulation carries the axis z", 0f, articulation.Axis.z);
                Check.Equal("the created articulation carries the lower limit", -1f, articulation.Drive.lowerLimit);
                Check.Equal("the created articulation carries the upper limit", 1f, articulation.Drive.upperLimit);
                Check.Equal("the created articulation carries the drive stiffness", 10f, articulation.Drive.stiffness);
                Check.Equal("the created articulation carries the drive damping", 1f, articulation.Drive.damping);
                Check.Equal("the created articulation carries the drive target", 0.5f, articulation.Drive.target);

                Check.That("the articulation is configured", component.Configure());
                Check.Equal("the configure reaches the native articulation once", 1, articulation.ConfigureCount);
                Check.Equal("the configured articulation carries the lower limit", -1f, articulation.Drive.lowerLimit);
                Check.Equal("the configured articulation carries the upper limit", 1f, articulation.Drive.upperLimit);
                Check.Equal("the configured articulation carries the drive stiffness", 10f, articulation.Drive.stiffness);
                Check.Equal("the configured articulation carries the drive damping", 1f, articulation.Drive.damping);
                Check.Equal("the configured articulation carries the drive target", 0.5f, articulation.Drive.target);

                articulation.State = new ArticulationReducedSpace
                {
                    position = 0.25f,
                    velocity = -0.5f,
                    dofCount = 1,
                };
                Check.Equal("the articulation reads the native position", 0.25f, component.jointPosition.position);
                Check.Equal("the articulation reads the native velocity", -0.5f, component.jointVelocity.velocity);
                Check.Equal("the articulation reads the native degree of freedom", 1, component.dofCount);

                Check.That("the articulation is destroyed", component.DestroyArticulation());
                Check.Equal("the destroy reaches the native articulation once", 1, articulation.DestroyCount);
            }
            finally
            {
                ArticulationProvider.Provider = savedArticulation;
                RuntimeObjectProvider.Current = savedRuntime;
            }
        }

        /// <summary>
        /// A game object whose entity owns a native articulation exposes it as an
        /// articulation body component.
        /// </summary>
        private static void TestArticulationBindsToANativeArticulation()
        {
            FakeArticulationProvider articulation = new FakeArticulationProvider();
            FakeRuntimeObjectProvider runtime = new FakeRuntimeObjectProvider();
            IArticulationProvider? savedArticulation = ArticulationProvider.Provider;
            IRuntimeObjectProvider? savedRuntime = RuntimeObjectProvider.Current;
            ArticulationProvider.Provider = articulation;
            RuntimeObjectProvider.Current = runtime;
            try
            {
                GameObject sheet = new GameObject("NativeArticulationSheet");
                articulation.State = new ArticulationReducedSpace
                {
                    position = 0f,
                    velocity = 0f,
                    dofCount = 0,
                };
                sheet.AssignNativeEntityId(NativeArticulationEntity);
                Check.That(
                    "an entity without a native articulation binds no articulation component",
                    sheet.GetComponent<ArticulationBody>() == null);

                articulation.State = new ArticulationReducedSpace
                {
                    position = 0f,
                    velocity = 0f,
                    dofCount = 1,
                };
                sheet.AssignNativeEntityId(NativeArticulationEntity);
                ArticulationBody? bound = sheet.GetComponent<ArticulationBody>();
                Check.That(
                    "an entity with a native articulation binds an articulation component",
                    bound != null);
                Check.Equal(
                    "the bound articulation reads the native degree of freedom",
                    1,
                    bound != null ? bound.dofCount : 0);
                Check.Equal("binding an articulation component creates no native articulation", 0, articulation.CreateCount);
            }
            finally
            {
                ArticulationProvider.Provider = savedArticulation;
                RuntimeObjectProvider.Current = savedRuntime;
            }
        }

        /// <summary>
        /// The live native runtime creates, configures, steps, queries and destroys a
        /// revolute and a prismatic articulation through the managed component.
        /// </summary>
        private static void TestNativeArticulationCreatesStepsAndDestroys()
        {
            string? libraryPath = Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY");
            if (!RuntimeLibraryExports(libraryPath, "unitas_runtime_articulation_create")
                || !RuntimeLibraryExports(libraryPath, "unitas_runtime_articulation_configure")
                || !RuntimeLibraryExports(libraryPath, "unitas_runtime_articulation_state")
                || !RuntimeLibraryExports(libraryPath, "unitas_runtime_articulation_destroy"))
            {
                Console.WriteLine(
                    "DEFERRED: The managed articulation drives the live native solver - the runtime library at "
                    + (libraryPath ?? "<default library search path>")
                    + " does not export the articulation ABI; rebuild it with: cargo build -p unitas-runtime");
                return;
            }

            using (BridgeHost host = new BridgeHost())
            {
                RunNativeArticulation(host, ArticulationJointType.RevoluteJoint, new Vector3(0f, 1f, 0f));
                RunNativeArticulation(host, ArticulationJointType.PrismaticJoint, new Vector3(1f, 0f, 0f));
                host.Shutdown();
            }
        }

        /// <summary>
        /// One joint drives the live native solver: the parent and the child carry a
        /// static body, the drive pulls the joint away from its rest position and the
        /// native articulation is destroyed at the end.
        /// </summary>
        private static void RunNativeArticulation(BridgeHost host, ArticulationJointType jointType, Vector3 axis)
        {
            GameObject parent = new GameObject("NativeArticulationParent");
            GameObject child = new GameObject("NativeArticulationChild");
            child.transform.position = new Vector3(0f, 0f, 1f);

            // The solver drives a joint only when both bodies exist in the 3D world
            // and neither of them carries a simulated body.
            Check.That(
                "the parent carries a native body",
                host.CreateRuntimeBody(parent.NativeEntityId, RuntimeColliderShape.Sphere, 0.5f, Vector3.zero, 0f, false));
            Check.That(
                "the child carries a native body",
                host.CreateRuntimeBody(child.NativeEntityId, RuntimeColliderShape.Sphere, 0.5f, Vector3.zero, 0f, false));

            ArticulationBody component = child.AddComponent<ArticulationBody>();
            component.jointType = jointType;
            component.parentEntity = parent.NativeEntityId;
            component.anchorPosition = new Vector3(0f, 0f, 0f);
            component.anchorAxis = axis;
            component.xDrive = new ArticulationDrive
            {
                lowerLimit = -Mathf.PI,
                upperLimit = Mathf.PI,
                stiffness = 100f,
                damping = 10f,
                target = 0.5f,
            };

            Check.That("the native articulation is created", component.Create());
            Check.That("the native articulation is configured", component.Configure());
            Check.Equal("the native articulation reports one degree of freedom", 1, component.dofCount);

            for (int tick = 0; tick < TickCount; tick++)
            {
                host.Tick(TickSeconds);
            }

            Check.Equal("the stepped articulation still reports one degree of freedom", 1, component.dofCount);
            Check.That(
                "the stepped joint value left its rest position",
                component.jointPosition.position > 0.01f);
            Check.That(
                "the stepped joint velocity is finite",
                float.IsFinite(component.jointVelocity.velocity));
            Check.That("the native articulation is destroyed", component.DestroyArticulation());
        }

        private static bool RuntimeLibraryExports(string? libraryPath, string exportName)
        {
            if (!string.IsNullOrEmpty(libraryPath) && NativeLibrary.TryLoad(libraryPath, out IntPtr loaded))
            {
                return NativeLibrary.TryGetExport(loaded, exportName, out _);
            }

            return NativeLibrary.TryLoad("unitas_runtime", out IntPtr fallback)
                && NativeLibrary.TryGetExport(fallback, exportName, out _);
        }

        private sealed class FakeArticulationProvider : IArticulationProvider
        {
            public int CreateCount;
            public int ConfigureCount;
            public int DestroyCount;
            public ulong Entity;
            public ArticulationJointType JointType;
            public ulong ParentEntity;
            public Vector3 Anchor;
            public Vector3 Axis;
            public ArticulationDrive Drive;
            public ArticulationReducedSpace State;

            public bool TryCreateArticulation(
                ulong entity,
                ArticulationJointType jointType,
                ulong parentEntity,
                Vector3 anchor,
                Vector3 axis,
                ArticulationDrive drive)
            {
                CreateCount++;
                Entity = entity;
                JointType = jointType;
                ParentEntity = parentEntity;
                Anchor = anchor;
                Axis = axis;
                Drive = drive;
                return true;
            }

            public bool TryConfigureArticulation(ulong entity, ArticulationDrive drive)
            {
                ConfigureCount++;
                Entity = entity;
                Drive = drive;
                return true;
            }

            public bool TryGetArticulationState(ulong entity, out ArticulationReducedSpace state)
            {
                state = State;
                return true;
            }

            public bool TryDestroyArticulation(ulong entity)
            {
                DestroyCount++;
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
