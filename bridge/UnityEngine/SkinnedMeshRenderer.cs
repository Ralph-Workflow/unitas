using System;

namespace UnityEngine
{
    /// <summary>Renders a deformable mesh driven by bones and blend shapes.</summary>
    public sealed class SkinnedMeshRenderer : Behaviour
    {
        /// <summary>Host-supplied provider for native skinned mesh renderer operations.</summary>
        public static ISkinnedMeshRendererProvider? Provider { get; set; }

        /// <summary>The mesh used for skinning.</summary>
        public Mesh? sharedMesh
        {
            get
            {
                ThrowIfDestroyed();
                ISkinnedMeshRendererProvider? provider = Provider;
                return provider != null ? provider.GetSharedMesh(this) : null;
            }

            set
            {
                ThrowIfDestroyed();
                Provider?.SetSharedMesh(this, value);
            }
        }

        /// <summary>The root bone transform of the skeleton.</summary>
        public Transform? rootBone
        {
            get
            {
                ThrowIfDestroyed();
                ISkinnedMeshRendererProvider? provider = Provider;
                return provider != null ? provider.GetRootBone(this) : null;
            }

            set
            {
                ThrowIfDestroyed();
                Provider?.SetRootBone(this, value);
            }
        }

        /// <summary>The bone transforms used to deform the mesh.</summary>
        public Transform[] bones
        {
            get
            {
                ThrowIfDestroyed();
                ISkinnedMeshRendererProvider? provider = Provider;
                return provider != null ? provider.GetBones(this) : Array.Empty<Transform>();
            }

            set
            {
                ThrowIfDestroyed();
                Provider?.SetBones(this, value ?? Array.Empty<Transform>());
            }
        }

        /// <summary>Whether the skinned mesh is updated even when offscreen.</summary>
        public bool updateWhenOffscreen
        {
            get
            {
                ThrowIfDestroyed();
                ISkinnedMeshRendererProvider? provider = Provider;
                return provider != null ? provider.GetUpdateWhenOffscreen(this) : false;
            }

            set
            {
                ThrowIfDestroyed();
                Provider?.SetUpdateWhenOffscreen(this, value);
            }
        }

        /// <summary>Returns the weight of the blend shape at <paramref name="index"/>.</summary>
        public float GetBlendShapeWeight(int index)
        {
            ThrowIfDestroyed();
            if (index < 0)
            {
                throw new ArgumentOutOfRangeException(nameof(index), index, "Blend shape index cannot be negative.");
            }

            ISkinnedMeshRendererProvider? provider = Provider;
            return provider != null ? provider.GetBlendShapeWeight(this, index) : 0f;
        }

        /// <summary>Sets the weight of the blend shape at <paramref name="index"/>.</summary>
        public void SetBlendShapeWeight(int index, float value)
        {
            ThrowIfDestroyed();
            if (index < 0)
            {
                throw new ArgumentOutOfRangeException(nameof(index), index, "Blend shape index cannot be negative.");
            }

            Provider?.SetBlendShapeWeight(this, index, value);
        }

        internal void OnComponentDestroyed()
        {
            Provider?.Destroy(this);
        }
    }
}
