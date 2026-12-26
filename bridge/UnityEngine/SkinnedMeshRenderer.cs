using System;
using System.Collections.Generic;

namespace UnityEngine
{
    /// <summary>Renders a deformable mesh driven by bones and blend shapes.</summary>
    public sealed class SkinnedMeshRenderer : Behaviour
    {
        private Mesh? _sharedMesh;
        private Transform? _rootBone;
        private Transform[] _bones = Array.Empty<Transform>();
        private bool _updateWhenOffscreen;
        private readonly Dictionary<int, float> _blendShapeWeights = new Dictionary<int, float>();

        /// <summary>Host-supplied provider for native skinned mesh renderer operations.</summary>
        public static ISkinnedMeshRendererProvider? Provider { get; set; }

        /// <summary>The mesh used for skinning.</summary>
        public Mesh? sharedMesh
        {
            get => _sharedMesh;
            set
            {
                _sharedMesh = value;
                Provider?.SetSharedMesh(this, value);
            }
        }

        /// <summary>The root bone transform of the skeleton.</summary>
        public Transform? rootBone
        {
            get => _rootBone;
            set
            {
                _rootBone = value;
                Provider?.SetRootBone(this, value);
            }
        }

        /// <summary>The bone transforms used to deform the mesh.</summary>
        public Transform[] bones
        {
            get => _bones;
            set
            {
                _bones = value ?? Array.Empty<Transform>();
                Provider?.SetBones(this, _bones);
            }
        }

        /// <summary>Whether the skinned mesh is updated even when offscreen.</summary>
        public bool updateWhenOffscreen
        {
            get
            {
                ISkinnedMeshRendererProvider? provider = Provider;
                return provider != null ? provider.GetUpdateWhenOffscreen(this) : _updateWhenOffscreen;
            }

            set
            {
                _updateWhenOffscreen = value;
                Provider?.SetUpdateWhenOffscreen(this, value);
            }
        }

        /// <summary>Returns the weight of the blend shape at <paramref name="index"/>.</summary>
        public float GetBlendShapeWeight(int index)
        {
            if (index < 0)
            {
                throw new ArgumentOutOfRangeException(nameof(index), index, "Blend shape index cannot be negative.");
            }

            if (Provider != null)
            {
                return Provider.GetBlendShapeWeight(this, index);
            }

            return _blendShapeWeights.TryGetValue(index, out float weight) ? weight : 0f;
        }

        /// <summary>Sets the weight of the blend shape at <paramref name="index"/>.</summary>
        public void SetBlendShapeWeight(int index, float value)
        {
            if (index < 0)
            {
                throw new ArgumentOutOfRangeException(nameof(index), index, "Blend shape index cannot be negative.");
            }

            _blendShapeWeights[index] = value;
            Provider?.SetBlendShapeWeight(this, index, value);
        }
    }
}
