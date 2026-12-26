namespace UnityEngine.Rendering
{
    /// <summary>How a renderer contributes to the shadow map. The values are Unity's own.</summary>
    public enum ShadowCastingMode
    {
        Off = 0,
        On = 1,
        TwoSided = 2,
        ShadowsOnly = 3,
    }
}
