using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Unitas.Bridge;
using UnityEngine;

namespace Unitas.PlayerHost.Web
{
    /// <summary>
    /// Mirrors the desktop host's per-frame transform sync for the browser host: the
    /// scripts' rigid bodies live in the simulated world, and their owners read the
    /// simulated position instead of the position the scene authored.
    /// </summary>
    public sealed class HostSceneSync
    {
        private const uint BodyKindKinematic = 2;
        private const uint BodyKindDynamic = 3;
        private const float MotionEpsilon = 1e-4f;
        private readonly ScriptLifecycleHost _lifecycle;
        private readonly ulong _runtime;

        public HostSceneSync(ScriptLifecycleHost lifecycle, ulong runtime)
        {
            _lifecycle = lifecycle;
            _runtime = runtime;
        }

        /// <summary>
        /// The frames a bound body moved further than the motion epsilon.
        /// </summary>
        public int BodyMotionFrames { get; private set; }

        /// <summary>
        /// Materializes the managed rigid body of a bound entity. The native world holds
        /// the body; the managed component is the handle the script reads and writes.
        /// </summary>
        public void MaterializePhysicsComponent(ulong entity)
        {
            if (entity == 0UL || _runtime == 0UL)
            {
                return;
            }
            if (!_lifecycle.TryGetScriptOwner(entity, out GameObject owner))
            {
                return;
            }
            uint kind = BodyKind(_runtime, entity);
            if (kind != BodyKindKinematic && kind != BodyKindDynamic)
            {
                return;
            }
            Rigidbody? body = owner.GetComponent<Rigidbody>();
            if (body == null)
            {
                body = owner.AddComponent<Rigidbody>();
            }
            if (body == null)
            {
                return;
            }
            body.isKinematic = kind == BodyKindKinematic;
            _lifecycle.SeedTransformFromBody(owner, entity);
        }

        /// <summary>
        /// Seeds the bound owners' transforms from the simulated bodies and counts the
        /// frames a body moved.
        /// </summary>
        public void SyncSimulatedTransforms()
        {
            IPhysicsProvider? provider = Physics.Provider;
            if (provider == null)
            {
                return;
            }
            List<KeyValuePair<ulong, GameObject>> owners = _lifecycle.GetBoundOwners();
            for (int i = 0; i < owners.Count; i++)
            {
                ulong entity = owners[i].Key;
                GameObject owner = owners[i].Value;
                Rigidbody? body = owner.GetComponent<Rigidbody>();
                if (body == null || body.isKinematic)
                {
                    continue;
                }
                if (!provider.TryGetBodyPosition(entity, out Vector3 position))
                {
                    continue;
                }
                Vector3 previous = owner.transform.position;
                if (!_lifecycle.SeedTransformFromBody(owner, entity))
                {
                    continue;
                }
                if ((position - previous).magnitude > MotionEpsilon)
                {
                    BodyMotionFrames++;
                }
            }
        }

        [DllImport(RuntimeInterop.LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern uint unitas_runtime_body_kind(ulong handle, ulong entity);

        private static uint BodyKind(ulong runtime, ulong entity)
        {
            try
            {
                return unitas_runtime_body_kind(runtime, entity);
            }
            catch (DllNotFoundException)
            {
                return 0U;
            }
            catch (EntryPointNotFoundException)
            {
                return 0U;
            }
        }
    }
}
