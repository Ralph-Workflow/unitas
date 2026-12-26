using System;

namespace UnityEngine
{
    public sealed class MeshRenderer : Behaviour
    {
        private Material? _sharedMaterial;
        private ulong _nativeRendererHandle;
        private Rendering.ShadowCastingMode _shadowCastingMode = Rendering.ShadowCastingMode.On;
        private readonly MaterialPropertyBlock _appliedBlock = new MaterialPropertyBlock();

        public static IRenderProvider? Provider { get; set; }

        public Material? sharedMaterial
        {
            get => _sharedMaterial;
            set
            {
                _sharedMaterial = value;
                TryBind();
            }
        }

        internal ulong NativeRendererHandle => EnsureNativeRenderer();

        /// <summary>How this renderer contributes to the shadow map.</summary>
        public Rendering.ShadowCastingMode shadowCastingMode
        {
            get => _shadowCastingMode;
            set
            {
                _shadowCastingMode = value;
                TryBind();
            }
        }

        public void SetPropertyBlock(MaterialPropertyBlock? properties)
        {
            _appliedBlock.CopyFrom(properties);
            PushPropertyBlock();
        }

        public void GetPropertyBlock(MaterialPropertyBlock properties)
        {
            if (properties == null)
            {
                throw new ArgumentNullException(nameof(properties));
            }

            _appliedBlock.CopyColorTo(properties);
        }

        public void ClearPropertyBlock()
        {
            _appliedBlock.Clear();
            PushPropertyBlock();
        }

        internal void TryBind()
        {
            IRenderProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            ulong rendererHandle = EnsureNativeRenderer();
            if (rendererHandle == 0UL)
            {
                return;
            }

            provider.SetRendererEnabled(rendererHandle, enabled);
            provider.SetRendererShadowCastingMode(rendererHandle, _shadowCastingMode);
            if (_appliedBlock.TryGetColor(out _))
            {
                PushPropertyBlock(rendererHandle, provider);
            }
        }

        internal override void OnEnabledChanged(bool isEnabled)
        {
            IRenderProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            ulong rendererHandle = EnsureNativeRenderer();
            if (rendererHandle == 0UL)
            {
                return;
            }

            provider.SetRendererEnabled(rendererHandle, isEnabled);
        }

        private void PushPropertyBlock()
        {
            IRenderProvider? provider = Provider;
            if (provider == null)
            {
                return;
            }

            ulong rendererHandle = EnsureNativeRenderer();
            if (rendererHandle == 0UL)
            {
                return;
            }

            PushPropertyBlock(rendererHandle, provider);
        }

        private void PushPropertyBlock(ulong rendererHandle, IRenderProvider provider)
        {
            if (_appliedBlock.TryGetColor(out Color color))
            {
                provider.SetRendererPropertyBlockColor(rendererHandle, color, true);
                return;
            }

            provider.SetRendererPropertyBlockColor(rendererHandle, Color.clear, false);
        }

        private ulong EnsureNativeRenderer()
        {
            if (_nativeRendererHandle != 0UL)
            {
                return _nativeRendererHandle;
            }

            IRenderProvider? provider = Provider;
            if (provider == null)
            {
                return 0UL;
            }

            MeshFilter? filter = GetComponent<MeshFilter>();
            Mesh? mesh = filter != null ? filter.sharedMesh : null;
            ulong meshHandle = mesh != null ? mesh.NativeMeshHandle : 0UL;
            ulong materialHandle = _sharedMaterial != null ? _sharedMaterial.NativeMaterialHandle : 0UL;
            if (meshHandle == 0UL || materialHandle == 0UL)
            {
                return 0UL;
            }

            GameObject? owner = gameObject;
            ulong entityId = owner != null && !owner.IsDestroyed ? owner.NativeEntityId : 0UL;
            _nativeRendererHandle = provider.CreateRenderer(entityId, meshHandle, materialHandle);
            return _nativeRendererHandle;
        }
    }
}
