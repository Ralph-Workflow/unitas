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

        private static readonly ArticulationDrive CreatedDrive = new ArticulationDrive
        {
            lowerLimit = -1f,
            upperLimit = 1f,
            stiffness = 10f,
            damping = 1f,
            target = 0.5f,
        };

        private static readonly ArticulationDrive TunedDrive = new ArticulationDrive
        {
            lowerLimit = -2f,
            upperLimit = 2f,
            stiffness = 40f,
            damping = 4f,
            target = -0.25f,
        };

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

        /// <summary>The managed imports carry the pinned native articulation ABI.</summary>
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

        /// <summary>The managed articulation creates, tunes, queries and destroys its native articulation.</summary>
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

                CheckDescriptionSettersDoNotCreate(articulation, component, parent);
                CheckCreatedArticulationCarriesItsDescription(articulation, component, sheet, parent);
                CheckTuningConfiguresInsteadOfCreating(articulation, component);
                CheckFixedJointDestroysTheNativeArticulation(articulation, component);
                CheckDestroyedArticulationRefusesFurtherWork(articulation, component);
                CheckDestroyedOwnerRefusesFurtherWork(articulation, parent);
            }
            finally
            {
                ArticulationProvider.Provider = savedArticulation;
                RuntimeObjectProvider.Current = savedRuntime;
            }
        }

        private static void CheckDescriptionSettersDoNotCreate(
            FakeArticulationProvider articulation,
            ArticulationBody component,
            GameObject parent)
        {
            component.jointType = ArticulationJointType.FixedJoint;
            Check.That("the fixed joint is refused", !component.Create());
            Check.Equal(
                "the refused fixed joint creates no native articulation",
                0,
                articulation.CreateCount);

            component.jointType = ArticulationJointType.RevoluteJoint;
            component.parentEntity = parent.NativeEntityId;
            component.anchorPosition = new Vector3(0.25f, -0.5f, 0.75f);
            component.anchorAxis = new Vector3(0f, 1f, 0f);
            component.xDrive = CreatedDrive;
            Check.Equal(
                "the description setters create no native articulation",
                0,
                articulation.CreateCount);
            Check.Equal(
                "the description setters configure no native articulation",
                0,
                articulation.ConfigureCount);
            Check.Equal(
                "the description setters destroy no native articulation",
                0,
                articulation.DestroyCount);
        }

        private static void CheckCreatedArticulationCarriesItsDescription(
            FakeArticulationProvider articulation,
            ArticulationBody component,
            GameObject sheet,
            GameObject parent)
        {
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
            Check.Equal("the created articulation carries the anchor x", 0.25f, articulation.Anchor.x);
            Check.Equal("the created articulation carries the anchor y", -0.5f, articulation.Anchor.y);
            Check.Equal("the created articulation carries the anchor z", 0.75f, articulation.Anchor.z);
            Check.Equal("the created articulation carries the axis x", 0f, articulation.Axis.x);
            Check.Equal("the created articulation carries the axis y", 1f, articulation.Axis.y);
            Check.Equal("the created articulation carries the axis z", 0f, articulation.Axis.z);
            Check.Equal("the created articulation carries the lower limit", CreatedDrive.lowerLimit, articulation.Drive.lowerLimit);
            Check.Equal("the created articulation carries the upper limit", CreatedDrive.upperLimit, articulation.Drive.upperLimit);
            Check.Equal("the created articulation carries the drive stiffness", CreatedDrive.stiffness, articulation.Drive.stiffness);
            Check.Equal("the created articulation carries the drive damping", CreatedDrive.damping, articulation.Drive.damping);
            Check.Equal("the created articulation carries the drive target", CreatedDrive.target, articulation.Drive.target);
        }

        private static void CheckTuningConfiguresInsteadOfCreating(
            FakeArticulationProvider articulation,
            ArticulationBody component)
        {
            component.xDrive = TunedDrive;
            Check.Equal(
                "the tuning configures the native articulation once",
                1,
                articulation.ConfigureCount);
            Check.Equal(
                "the tuning creates no native articulation",
                1,
                articulation.CreateCount);
            Check.Equal("the configured articulation carries the lower limit", TunedDrive.lowerLimit, articulation.Drive.lowerLimit);
            Check.Equal("the configured articulation carries the upper limit", TunedDrive.upperLimit, articulation.Drive.upperLimit);
            Check.Equal("the configured articulation carries the drive stiffness", TunedDrive.stiffness, articulation.Drive.stiffness);
            Check.Equal("the configured articulation carries the drive damping", TunedDrive.damping, articulation.Drive.damping);
            Check.Equal("the configured articulation carries the drive target", TunedDrive.target, articulation.Drive.target);
        }

        private static void CheckFixedJointDestroysTheNativeArticulation(
            FakeArticulationProvider articulation,
            ArticulationBody component)
        {
            int stateCalls = articulation.StateCount;
            component.jointType = ArticulationJointType.FixedJoint;
            Check.Equal(
                "the fixed joint destroys the native articulation once",
                1,
                articulation.DestroyCount);
            Check.Equal(
                "the fixed joint creates no native articulation",
                1,
                articulation.CreateCount);
            Check.That(
                "the fixed joint clears the native articulation of the component",
                !component.Configure());
            Check.Equal(
                "the fixed joint leaves the configuration untouched",
                1,
                articulation.ConfigureCount);
            Check.Equal(
                "the fixed joint leaves the articulation without a degree of freedom",
                0,
                component.dofCount);
            Check.Equal(
                "the fixed joint leaves the native state untouched",
                stateCalls,
                articulation.StateCount);
        }

        private static void CheckDestroyedArticulationRefusesFurtherWork(
            FakeArticulationProvider articulation,
            ArticulationBody component)
        {
            int stateCalls = articulation.StateCount;
            Check.That(
                "the destroyed articulation cannot be destroyed again",
                !component.DestroyArticulation());
            Check.That(
                "the destroyed articulation cannot be configured again",
                !component.Configure());
            Check.Equal(
                "the destroyed articulation makes no new destroy call",
                1,
                articulation.DestroyCount);
            Check.Equal(
                "the destroyed articulation makes no new configure call",
                1,
                articulation.ConfigureCount);
            Check.Equal(
                "the destroyed articulation reports no degree of freedom",
                0,
                component.dofCount);
            Check.Equal(
                "the destroyed articulation makes no new state call",
                stateCalls,
                articulation.StateCount);
        }

        private static void CheckDestroyedOwnerRefusesFurtherWork(
            FakeArticulationProvider articulation,
            GameObject parent)
        {
            GameObject sheet = new GameObject("DestroyedArticulationSheet");
            ArticulationBody component = sheet.AddComponent<ArticulationBody>();
            component.jointType = ArticulationJointType.RevoluteJoint;
            component.parentEntity = parent.NativeEntityId;
            component.xDrive = CreatedDrive;
            Check.That("the second articulation is created", component.Create());
            Check.Equal("the second create reaches the native articulation once", 2, articulation.CreateCount);

            UnityEngine.Object.Destroy(sheet);
            int stateCalls = articulation.StateCount;
            Check.That(
                "the destroyed owner refuses configuration",
                !component.Configure());
            Check.Equal(
                "the destroyed owner reports no degree of freedom",
                0,
                component.dofCount);
            Check.Equal(
                "the destroyed owner creates no native articulation",
                2,
                articulation.CreateCount);
            Check.Equal(
                "the destroyed owner makes no new configure call",
                1,
                articulation.ConfigureCount);
            Check.Equal(
                "the destroyed owner makes no new state call",
                stateCalls,
                articulation.StateCount);
        }

        /// <summary>A game object whose entity owns a native articulation exposes it as a component.</summary>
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

                CheckBoundArticulationCanBeTuned(articulation, bound);
                CheckBindingToleratesAMissingState(articulation);
            }
            finally
            {
                ArticulationProvider.Provider = savedArticulation;
                RuntimeObjectProvider.Current = savedRuntime;
            }
        }

        private static void CheckBoundArticulationCanBeTuned(
            FakeArticulationProvider articulation,
            ArticulationBody? bound)
        {
            if (bound == null)
            {
                return;
            }

            bound.xDrive = TunedDrive;
            Check.Equal(
                "the bound articulation configures the native articulation once",
                1,
                articulation.ConfigureCount);
            Check.Equal(
                "the bound articulation creates no native articulation",
                0,
                articulation.CreateCount);
            Check.Equal(
                "the bound articulation carries the tuned drive target",
                TunedDrive.target,
                articulation.Drive.target);
            Check.Equal(
                "the bound articulation carries the tuned drive stiffness",
                TunedDrive.stiffness,
                articulation.Drive.stiffness);
        }

        private static void CheckBindingToleratesAMissingState(FakeArticulationProvider articulation)
        {
            GameObject sheet = new GameObject("UnreadableArticulationSheet");
            articulation.StateAvailable = false;
            bool bound = false;
            try
            {
                sheet.AssignNativeEntityId(NativeArticulationEntity);
                bound = true;
            }
            catch (Exception)
            {
                bound = false;
            }

            Check.That("an unreadable native state binds without throwing", bound);
            Check.That(
                "an unreadable native state binds no articulation component",
                sheet.GetComponent<ArticulationBody>() == null);
            Check.Equal("an unreadable native state creates no native articulation", 0, articulation.CreateCount);
        }

        /// <summary>The live native runtime creates, configures, steps, queries and destroys an articulation.</summary>
        private static void TestNativeArticulationCreatesStepsAndDestroys()
        {
            string? libraryPath = Environment.GetEnvironmentVariable("UNITAS_RUNTIME_LIBRARY");
            bool create = RuntimeLibraryExports(libraryPath, "unitas_runtime_articulation_create");
            bool configure = RuntimeLibraryExports(libraryPath, "unitas_runtime_articulation_configure");
            bool state = RuntimeLibraryExports(libraryPath, "unitas_runtime_articulation_state");
            bool destroy = RuntimeLibraryExports(libraryPath, "unitas_runtime_articulation_destroy");
            Check.That("the runtime library exports the articulation create entry point", create);
            Check.That("the runtime library exports the articulation configure entry point", configure);
            Check.That("the runtime library exports the articulation state entry point", state);
            Check.That("the runtime library exports the articulation destroy entry point", destroy);
            if (!create || !configure || !state || !destroy)
            {
                return;
            }

            using (BridgeHost host = new BridgeHost())
            {
                RunNativeArticulation(host, ArticulationJointType.RevoluteJoint, new Vector3(0f, 1f, 0f));
                RunNativeArticulation(host, ArticulationJointType.PrismaticJoint, new Vector3(1f, 0f, 0f));
                host.Shutdown();
            }
        }

        private static void RunNativeArticulation(BridgeHost host, ArticulationJointType jointType, Vector3 axis)
        {
            GameObject parent = new GameObject("NativeArticulationParent");
            GameObject child = new GameObject("NativeArticulationChild");
            child.transform.position = new Vector3(0f, 0f, 1f);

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
            component.xDrive = NativeDrive(0f);

            Check.That("the native articulation is created", component.Create());
            Check.Equal(
                "the native articulation starts at its rest position",
                0f,
                component.jointPosition.position);
            Check.Equal("the native articulation reports one degree of freedom", 1, component.dofCount);

            component.xDrive = NativeDrive(0.5f);
            Check.That("the native articulation is configured", component.Configure());

            StepNativeArticulation(host, component);

            component.xDrive = NativeDrive(0.75f);
            Check.That(
                "the mid-run tuning keeps the joint value",
                component.jointPosition.position != 0f);

            Check.That("the native articulation is destroyed", component.DestroyArticulation());
            Check.Equal("the destroyed articulation reports no degree of freedom", 0, component.dofCount);
            Check.That("the destroyed articulation cannot be destroyed again", !component.DestroyArticulation());
        }

        private static void StepNativeArticulation(BridgeHost host, ArticulationBody component)
        {
            for (int tick = 0; tick < TickCount; tick++)
            {
                host.Tick(TickSeconds);
            }

            Check.That(
                "the stepped joint value left its rest position",
                component.jointPosition.position > 0.1f);
            Check.That(
                "the stepped joint velocity is finite",
                float.IsFinite(component.jointVelocity.velocity));
            Check.Equal("the stepped articulation still reports one degree of freedom", 1, component.dofCount);
        }

        private static ArticulationDrive NativeDrive(float target)
        {
            return new ArticulationDrive
            {
                lowerLimit = -Mathf.PI,
                upperLimit = Mathf.PI,
                stiffness = 100f,
                damping = 10f,
                target = target,
            };
        }

        private static bool RuntimeLibraryExports(string? libraryPath, string exportName)
        {
            if (!string.IsNullOrEmpty(libraryPath) && NativeLibrary.TryLoad(libraryPath, out IntPtr loaded))
            {
                bool exported = NativeLibrary.TryGetExport(loaded, exportName, out _);
                NativeLibrary.Free(loaded);
                return exported;
            }

            if (NativeLibrary.TryLoad("unitas_runtime", out IntPtr fallback))
            {
                bool exported = NativeLibrary.TryGetExport(fallback, exportName, out _);
                NativeLibrary.Free(fallback);
                return exported;
            }

            return false;
        }

        private sealed class FakeArticulationProvider : IArticulationProvider
        {
            public int CreateCount;
            public int ConfigureCount;
            public int DestroyCount;
            public int StateCount;
            public bool StateAvailable = true;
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
                StateCount++;
                if (!StateAvailable)
                {
                    state = default;
                    return false;
                }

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
