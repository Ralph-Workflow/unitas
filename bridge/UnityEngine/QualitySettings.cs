using System;

namespace UnityEngine
{
    /// <summary>The native quality settings the managed shadow properties push to.</summary>
    public interface IQualityShadowProvider
    {
        void SetShadowCascades(int cascades);

        void SetShadowDistance(float distance);

        void SetShadowCascade2Split(float split);

        void SetShadowCascade4Split(Vector3 split);
    }

    public static class QualitySettings
    {
        private const int DefaultShadowCascades = 1;
        private const float DefaultShadowDistance = 50f;
        private const float DefaultShadowCascade2Split = 0.33333334f;

        private static readonly string[] DefaultNames = new[]
        {
            "Very Low",
            "Low",
            "Medium",
            "High",
            "Very High",
            "Ultra",
        };

        private static string[] _names = (string[])DefaultNames.Clone();
        private static int _qualityLevel = 2;
        private static int _vSyncCount = 1;
        private static int _shadowCascades = DefaultShadowCascades;
        private static float _shadowDistance = DefaultShadowDistance;
        private static float _shadowCascade2Split = DefaultShadowCascade2Split;
        private static Vector3 _shadowCascade4Split = new Vector3(0.06666667f, 0.2f, 0.46666667f);

        private static IQualityShadowProvider? s_provider;
        private static Func<IQualityShadowProvider?>? s_defaultProviderFactory;

        public static Action<int>? VSyncCountChangeHandler { get; set; }

        public static Action<int>? QualityLevelChangeHandler { get; set; }

        /// <summary>The native quality settings the shadow properties push to. Assigning takes precedence over the registered factory.</summary>
        public static IQualityShadowProvider? Provider
        {
            get => s_provider ?? s_defaultProviderFactory?.Invoke();
            set => s_provider = value;
        }

        /// <summary>Registers the provider factory the bridge installs at startup.</summary>
        public static void RegisterDefaultProviderFactory(Func<IQualityShadowProvider?>? factory)
        {
            s_defaultProviderFactory = factory;
        }

        /// <summary>The number of shadow cascades the renderer draws: one, two or four.</summary>
        public static int shadowCascades
        {
            get => _shadowCascades;
            set
            {
                _shadowCascades = value;
                Provider?.SetShadowCascades(value);
            }
        }

        /// <summary>The distance in world units the shadows reach.</summary>
        public static float shadowDistance
        {
            get => _shadowDistance;
            set
            {
                _shadowDistance = value;
                Provider?.SetShadowDistance(value);
            }
        }

        /// <summary>The distance split between the two cascades of a two cascade setup.</summary>
        public static float shadowCascade2Split
        {
            get => _shadowCascade2Split;
            set
            {
                _shadowCascade2Split = value;
                Provider?.SetShadowCascade2Split(value);
            }
        }

        /// <summary>The distance splits between the four cascades of a four cascade setup.</summary>
        public static Vector3 shadowCascade4Split
        {
            get => _shadowCascade4Split;
            set
            {
                _shadowCascade4Split = value;
                Provider?.SetShadowCascade4Split(value);
            }
        }

        public static string[] names
        {
            get => (string[])_names.Clone();
            set
            {
                if (value != null && value.Length > 0)
                {
                    _names = (string[])value.Clone();
                    if (_qualityLevel >= _names.Length)
                    {
                        _qualityLevel = _names.Length - 1;
                    }
                }
            }
        }

        public static int vSyncCount
        {
            get => _vSyncCount;
            set
            {
                int clamped = value < 0 ? 0 : (value > 4 ? 4 : value);
                _vSyncCount = clamped;
                VSyncCountChangeHandler?.Invoke(clamped);
            }
        }

        public static int GetQualityLevel() => _qualityLevel;

        public static void SetQualityLevel(int index, bool applyExpensiveChanges = true)
        {
            _ = applyExpensiveChanges;
            if (index < 0)
            {
                return;
            }

            if (_names.Length > 0 && index >= _names.Length)
            {
                index = _names.Length - 1;
            }

            _qualityLevel = index;
            QualityLevelChangeHandler?.Invoke(index);
        }

        public static void IncreaseLevel(bool applyExpensiveChanges = false)
        {
            if (_qualityLevel + 1 < _names.Length)
            {
                SetQualityLevel(_qualityLevel + 1, applyExpensiveChanges);
            }
        }

        public static void DecreaseLevel(bool applyExpensiveChanges = false)
        {
            if (_qualityLevel > 0)
            {
                SetQualityLevel(_qualityLevel - 1, applyExpensiveChanges);
            }
        }

        public static void ResetToDefaults()
        {
            _names = (string[])DefaultNames.Clone();
            _qualityLevel = 2;
            _vSyncCount = 1;
            _shadowCascades = DefaultShadowCascades;
            _shadowDistance = DefaultShadowDistance;
            _shadowCascade2Split = DefaultShadowCascade2Split;
            _shadowCascade4Split = new Vector3(0.06666667f, 0.2f, 0.46666667f);
            Provider?.SetShadowCascades(_shadowCascades);
            Provider?.SetShadowDistance(_shadowDistance);
            Provider?.SetShadowCascade2Split(_shadowCascade2Split);
            Provider?.SetShadowCascade4Split(_shadowCascade4Split);
        }
    }
}
