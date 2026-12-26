using System;
using System.Collections.Generic;
using System.IO;
using Unitas.Bridge.Scripting;
using UnityEngine;
using UnityEngine.Rendering;

namespace Unitas.Bridge.Tests
{
    public sealed class RenderCameraScript : MonoBehaviour
    {
    }

    public sealed class RenderQuadScript : MonoBehaviour
    {
    }

    public sealed class RenderLightScript : MonoBehaviour
    {
    }

    public static class RenderTests
    {
        private const string CameraGuid = "11112222333344445555666677778888";
        private const string QuadGuid = "22222222333344445555666677778888";
        private const string LightGuid = "33332222333344445555666677778888";
        private const int FrameWidth = 64;
        private const int FrameHeight = 48;
        private const float SceneDepth = 5f;
        private const float HalfQuadSize = 0.5f;
        private const float CentreTolerance = 0.05f;
        private const float AxisTolerance = 0.001f;

        private const string RenderSceneYaml = @"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: RenderCamera
  m_Layer: 0
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &102
MonoBehaviour:
  m_GameObject: {fileID: 100}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 11112222333344445555666677778888, type: 3}
--- !u!1 &200
GameObject:
  m_Name: RenderQuad
  m_Layer: 0
--- !u!4 &201
Transform:
  m_GameObject: {fileID: 200}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &202
MonoBehaviour:
  m_GameObject: {fileID: 200}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 22222222333344445555666677778888, type: 3}
--- !u!1 &300
GameObject:
  m_Name: RenderLight
  m_Layer: 0
--- !u!4 &301
Transform:
  m_GameObject: {fileID: 300}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!114 &302
MonoBehaviour:
  m_GameObject: {fileID: 300}
  m_Enabled: 1
  m_Script: {fileID: 11500000, guid: 33332222333344445555666677778888, type: 3}
";

        public static void Run()
        {
            TestNullProviderSafety();
            TestSharedMaterialAliasing();
            TestMaterialPropertyBlockSharedMaterialDivergence();
            TestLightTypeRangeAndSpotAngle();
            TestEndToEndRender();
            TestNativeShadowCastingModeRoundTrip();
            TestNativeQualityShadowSettings();
        }

        /// <summary>The shadow surface without a native runtime: a providerless pass and a recording provider.</summary>
        public static void RunManaged()
        {
            TestShadowCastingModeWithoutProvider();
            TestShadowCastingModeReachesTheProvider();
            TestShadowCastingModeReadsTheProvider();
            TestShadowCastingModeRejectsAnUnknownMode();
            TestQualitySettingsShadowProperties();
            TestQualitySettingsWithoutProvider();
            TestQualitySettingsFallsBackWithoutNativeAuthority();
        }

        private static void TestShadowCastingModeWithoutProvider()
        {
            IRenderProvider? savedRenderer = MeshRenderer.Provider;
            MeshRenderer.Provider = null;
            try
            {
                GameObject owner = new GameObject("ShadowlessQuad");
                MeshRenderer renderer = owner.AddComponent<MeshRenderer>();
                Check.That("Mesh renderer starts in the on mode", renderer.shadowCastingMode == ShadowCastingMode.On);

                renderer.shadowCastingMode = ShadowCastingMode.Off;
                Check.That("Mesh renderer keeps the off mode without a provider", renderer.shadowCastingMode == ShadowCastingMode.Off);

                renderer.shadowCastingMode = ShadowCastingMode.TwoSided;
                Check.That("Mesh renderer keeps the two sided mode without a provider", renderer.shadowCastingMode == ShadowCastingMode.TwoSided);

                renderer.shadowCastingMode = ShadowCastingMode.ShadowsOnly;
                Check.That("Mesh renderer keeps the shadows only mode without a provider", renderer.shadowCastingMode == ShadowCastingMode.ShadowsOnly);
            }
            finally
            {
                MeshRenderer.Provider = savedRenderer;
            }
        }

        private static void TestShadowCastingModeReachesTheProvider()
        {
            IRenderProvider? savedMesh = Mesh.Provider;
            IRenderProvider? savedFilter = MeshFilter.Provider;
            IRenderProvider? savedRenderer = MeshRenderer.Provider;
            IRenderProvider? savedMaterial = Material.Provider;
            RecordingRenderProvider provider = new RecordingRenderProvider();
            Mesh.Provider = provider;
            MeshFilter.Provider = provider;
            MeshRenderer.Provider = provider;
            Material.Provider = provider;
            try
            {
                GameObject owner = new GameObject("ShadowQuad");
                MeshRenderer renderer = owner.AddComponent<MeshRenderer>();
                renderer.shadowCastingMode = ShadowCastingMode.ShadowsOnly;

                Mesh mesh = new Mesh();
                mesh.SetVertices(new Vector3[] { Vector3.zero, Vector3.up });
                mesh.SetNormals(new Vector3[] { Vector3.up, Vector3.up });
                mesh.SetTriangles(new int[] { 0, 1, 0 });
                Material material = new Material();

                MeshFilter filter = owner.AddComponent<MeshFilter>();
                filter.sharedMesh = mesh;
                renderer.sharedMaterial = material;

                Check.Equal("The pre-bind shadow mode reaches the provider once", 1, provider.ShadowCastingModes.Count);
                Check.Equal("The pre-bind shadow mode reaches the provider", (int)ShadowCastingMode.ShadowsOnly, provider.ShadowCastingModes[0]);
                Check.That("The shadow mode reaches a renderer handle", provider.ShadowCastingRendererHandles[0] != 0UL);

                renderer.shadowCastingMode = ShadowCastingMode.Off;
                Check.Equal("A shadow mode change reaches the provider", 2, provider.ShadowCastingModes.Count);
                Check.Equal("A shadow mode change carries the new mode", (int)ShadowCastingMode.Off, provider.ShadowCastingModes[1]);
                Check.That("A shadow mode change keeps the renderer handle", provider.ShadowCastingRendererHandles[1] == provider.ShadowCastingRendererHandles[0]);
            }
            finally
            {
                Mesh.Provider = savedMesh;
                MeshFilter.Provider = savedFilter;
                MeshRenderer.Provider = savedRenderer;
                Material.Provider = savedMaterial;
            }
        }

        private static void TestShadowCastingModeReadsTheProvider()
        {
            IRenderProvider? savedMesh = Mesh.Provider;
            IRenderProvider? savedFilter = MeshFilter.Provider;
            IRenderProvider? savedRenderer = MeshRenderer.Provider;
            IRenderProvider? savedMaterial = Material.Provider;
            RecordingRenderProvider provider = new RecordingRenderProvider();
            Mesh.Provider = provider;
            MeshFilter.Provider = provider;
            MeshRenderer.Provider = provider;
            Material.Provider = provider;
            try
            {
                GameObject owner = new GameObject("ShadowReadQuad");
                MeshRenderer renderer = owner.AddComponent<MeshRenderer>();
                Mesh mesh = new Mesh();
                mesh.SetVertices(new Vector3[] { Vector3.zero, Vector3.up });
                mesh.SetNormals(new Vector3[] { Vector3.up, Vector3.up });
                mesh.SetTriangles(new int[] { 0, 1, 0 });
                Material material = new Material();

                MeshFilter filter = owner.AddComponent<MeshFilter>();
                filter.sharedMesh = mesh;
                renderer.sharedMaterial = material;

                renderer.shadowCastingMode = ShadowCastingMode.Off;
                Check.Equal("The managed shadow mode is the off mode", (int)ShadowCastingMode.Off, (int)renderer.shadowCastingMode);

                // The native side changes the mode behind the managed surface.
                provider.SetRendererShadowCastingMode(renderer.NativeRendererHandle, ShadowCastingMode.TwoSided);
                Check.Equal("The mesh renderer reads the native shadow mode", (int)ShadowCastingMode.TwoSided, (int)renderer.shadowCastingMode);
            }
            finally
            {
                Mesh.Provider = savedMesh;
                MeshFilter.Provider = savedFilter;
                MeshRenderer.Provider = savedRenderer;
                Material.Provider = savedMaterial;
            }
        }

        private static void TestShadowCastingModeRejectsAnUnknownMode()
        {
            IRenderProvider? savedRenderer = MeshRenderer.Provider;
            MeshRenderer.Provider = null;
            try
            {
                GameObject owner = new GameObject("UnknownShadowMode");
                MeshRenderer renderer = owner.AddComponent<MeshRenderer>();
                bool refused = false;
                try
                {
                    renderer.shadowCastingMode = (ShadowCastingMode)7;
                }
                catch (ArgumentOutOfRangeException)
                {
                    refused = true;
                }

                Check.That("An unknown shadow casting mode is refused", refused);
                Check.That("A refused shadow casting mode leaves the renderer on its mode", renderer.shadowCastingMode == ShadowCastingMode.On);
            }
            finally
            {
                MeshRenderer.Provider = savedRenderer;
            }
        }

        private static void TestQualitySettingsShadowProperties()
        {
            RecordingQualityProvider provider = new RecordingQualityProvider();
            WithQualityProvider(provider, () =>
            {
                Check.Equal("Quality settings start with one shadow cascade", 1, QualitySettings.shadowCascades);
                Check.Equal("Quality settings start with a fifty unit shadow distance", 50f, QualitySettings.shadowDistance);
                Check.Equal("Quality settings start with the two cascade split", 0.33333334f, QualitySettings.shadowCascade2Split);
                Check.Equal("Quality settings start with the first four cascade split", 0.06666667f, QualitySettings.shadowCascade4Split.x);
                Check.Equal("Quality settings start with the second four cascade split", 0.2f, QualitySettings.shadowCascade4Split.y);
                Check.Equal("Quality settings start with the third four cascade split", 0.46666667f, QualitySettings.shadowCascade4Split.z);

                QualitySettings.shadowCascades = 4;
                QualitySettings.shadowDistance = 120f;
                QualitySettings.shadowCascade2Split = 0.25f;
                QualitySettings.shadowCascade4Split = new Vector3(0.1f, 0.3f, 0.6f);

                Check.Equal("The cascade count reaches the provider", 4, provider.ShadowCascades);
                Check.Equal("The shadow distance reaches the provider", 120f, provider.ShadowDistance);
                Check.Equal("The two cascade split reaches the provider", 0.25f, provider.ShadowCascade2Split);
                Check.Equal("The first four cascade split reaches the provider", 0.1f, provider.ShadowCascade4Split.x);
                Check.Equal("Quality settings read back the cascade count", 4, QualitySettings.shadowCascades);
                Check.Equal("Quality settings read back the shadow distance", 120f, QualitySettings.shadowDistance);
                Check.Equal("Quality settings read back the two cascade split", 0.25f, QualitySettings.shadowCascade2Split);
                Check.Equal("Quality settings read back the first four cascade split", 0.1f, QualitySettings.shadowCascade4Split.x);

                QualitySettings.ResetToDefaults();
                Check.Equal("The reset restores the cascade count", 1, QualitySettings.shadowCascades);
                Check.Equal("The reset restores the shadow distance", 50f, QualitySettings.shadowDistance);
                Check.Equal("The reset restores the two cascade split", 0.33333334f, QualitySettings.shadowCascade2Split);
                Check.Equal("The reset restores the first four cascade split", 0.06666667f, QualitySettings.shadowCascade4Split.x);
                Check.Equal("The reset restores the second four cascade split", 0.2f, QualitySettings.shadowCascade4Split.y);
                Check.Equal("The reset restores the third four cascade split", 0.46666667f, QualitySettings.shadowCascade4Split.z);
                Check.Equal("The reset pushes the cascade count to the provider", 1, provider.ShadowCascades);
                Check.Equal("The reset pushes the shadow distance to the provider", 50f, provider.ShadowDistance);
            });
        }

        private static void TestQualitySettingsWithoutProvider()
        {
            WithQualityProvider(null, () =>
            {
                QualitySettings.shadowCascades = 2;
                QualitySettings.shadowDistance = 75f;
                Check.Equal("Quality settings keep the cascade count without a provider", 2, QualitySettings.shadowCascades);
                Check.Equal("Quality settings keep the shadow distance without a provider", 75f, QualitySettings.shadowDistance);

                QualitySettings.ResetToDefaults();
                Check.Equal("Quality settings restore the cascade count without a provider", 1, QualitySettings.shadowCascades);
                Check.Equal("Quality settings restore the shadow distance without a provider", 50f, QualitySettings.shadowDistance);
            });
        }

        private static void TestQualitySettingsFallsBackWithoutNativeAuthority()
        {
            RecordingQualityProvider provider = new RecordingQualityProvider();
            provider.AnswersReads = false;
            WithQualityProvider(provider, () =>
            {
                QualitySettings.shadowCascades = 4;
                QualitySettings.shadowDistance = 120f;
                QualitySettings.shadowCascade2Split = 0.25f;
                QualitySettings.shadowCascade4Split = new Vector3(0.1f, 0.3f, 0.6f);

                Check.Equal("The cascade count reaches the provider", 4, provider.ShadowCascades);
                Check.Equal("The cascade count stays managed without native authority", 4, QualitySettings.shadowCascades);
                Check.Equal("The shadow distance stays managed without native authority", 120f, QualitySettings.shadowDistance);
                Check.Equal("The two cascade split stays managed without native authority", 0.25f, QualitySettings.shadowCascade2Split);
                Check.Equal("The four cascade split stays managed without native authority", 0.1f, QualitySettings.shadowCascade4Split.x);

                QualitySettings.ResetToDefaults();
            });
        }

        /// <summary>
        /// Runs a quality check with the given provider assigned. The provider factory is
        /// suppressed while the check runs, so the test restores the provider the caller
        /// assigned instead of pinning the provider the factory resolves.
        /// </summary>
        private static void WithQualityProvider(IQualityShadowProvider? provider, Action check)
        {
            Func<IQualityShadowProvider?>? savedFactory = QualitySettings.DefaultProviderFactory;
            QualitySettings.RegisterDefaultProviderFactory(null);
            IQualityShadowProvider? savedProvider = QualitySettings.Provider;
            QualitySettings.Provider = provider;
            try
            {
                check();
            }
            finally
            {
                QualitySettings.Provider = savedProvider;
                QualitySettings.RegisterDefaultProviderFactory(savedFactory);
            }
        }

        private static void TestNullProviderSafety()
        {
            IRenderProvider? savedCamera = Camera.Provider;
            IRenderProvider? savedMesh = Mesh.Provider;
            IRenderProvider? savedMaterial = Material.Provider;
            IRenderProvider? savedFilter = MeshFilter.Provider;
            IRenderProvider? savedRenderer = MeshRenderer.Provider;
            IRenderProvider? savedLight = Light.Provider;
            Camera.Provider = null;
            Mesh.Provider = null;
            Material.Provider = null;
            MeshFilter.Provider = null;
            MeshRenderer.Provider = null;
            Light.Provider = null;
            try
            {
                GameObject cameraObject = new GameObject("ProviderlessCamera");
                Camera camera = cameraObject.AddComponent<Camera>();
                Check.Equal("Camera keeps its default field of view without a provider", 60f, camera.fieldOfView);
                camera.fieldOfView = 45f;
                Check.Equal("Camera caches the field of view without a provider", 45f, camera.fieldOfView);
                camera.backgroundColor = new Color(0.25f, 0.5f, 0.75f, 1f);
                Check.Equal("Camera caches the background colour without a provider", 0.25f, camera.backgroundColor.r);
                Check.That("Camera projection is zero without a provider", camera.WorldToScreenPoint(new Vector3(1f, 2f, 3f)) == Vector3.zero);
                Ray ray = camera.ScreenPointToRay(new Vector3(1f, 2f, 3f));
                Check.That("Camera ray is empty without a provider", ray.origin == Vector3.zero && ray.direction == Vector3.zero);
                Check.That("Camera viewport point is zero without a provider", camera.ViewportToWorldPoint(new Vector3(0.5f, 0.5f, 1f)) == Vector3.zero);

                Mesh mesh = new Mesh();
                Vector3[] meshVertices = { Vector3.zero, Vector3.up };
                Vector3[] meshNormals = { Vector3.up, Vector3.up };
                int[] meshTriangles = { 0, 1, 0 };
                mesh.SetVertices(meshVertices);
                mesh.SetNormals(meshNormals);
                mesh.SetTriangles(meshTriangles);
                Check.Equal("Mesh caches vertices without a provider", 2, mesh.vertices.Length);
                Check.Equal("Mesh caches normals without a provider", 2, mesh.normals.Length);
                Check.Equal("Mesh caches triangles without a provider", 3, mesh.triangles.Length);

                Material material = new Material();
                material.SetColor(new Color(1f, 0f, 0f, 1f));
                Check.Equal("Material caches the colour without a provider", 1f, material.color.r);
                Check.Equal("Material caches the shader without a provider", "Unitas/Standard", material.shader);

                GameObject quadObject = new GameObject("ProviderlessQuad");
                MeshFilter filter = quadObject.AddComponent<MeshFilter>();
                MeshRenderer renderer = quadObject.AddComponent<MeshRenderer>();
                filter.sharedMesh = mesh;
                renderer.sharedMaterial = material;
                renderer.enabled = false;
                Check.That("Mesh filter keeps the mesh without a provider", filter.sharedMesh == mesh);
                Check.That("Mesh renderer keeps the material without a provider", renderer.sharedMaterial == material);
                Check.Equal("Mesh renderer keeps the disabled state without a provider", false, renderer.enabled);

                GameObject lightObject = new GameObject("ProviderlessLight");
                Light light = lightObject.AddComponent<Light>();
                light.intensity = 2f;
                light.color = new Color(0f, 1f, 0f, 1f);
                Check.Equal("Light caches the intensity without a provider", 2f, light.intensity);
                Check.Equal("Light caches the colour without a provider", 1f, light.color.g);
                Check.That("Light keeps the directional type without a provider", light.type == LightType.Directional);

                string path = Path.Combine(Path.GetTempPath(), "unitas-render-no-provider.bmp");
                if (File.Exists(path))
                {
                    File.Delete(path);
                }

                camera.CaptureToFile(path);
                Check.That("Capture without a provider writes no file", !File.Exists(path));
                Check.Equal("CaptureIdMap without a provider returns an empty array", 0, camera.CaptureIdMap().Length);
            }
            finally
            {
                Camera.Provider = savedCamera;
                Mesh.Provider = savedMesh;
                Material.Provider = savedMaterial;
                MeshFilter.Provider = savedFilter;
                MeshRenderer.Provider = savedRenderer;
                Light.Provider = savedLight;
            }
        }

        private static void TestSharedMaterialAliasing()
        {
            IRenderProvider? savedCamera = Camera.Provider;
            IRenderProvider? savedMesh = Mesh.Provider;
            IRenderProvider? savedMaterial = Material.Provider;
            IRenderProvider? savedFilter = MeshFilter.Provider;
            IRenderProvider? savedRenderer = MeshRenderer.Provider;
            IRenderProvider? savedLight = Light.Provider;
            RecordingRenderProvider provider = new RecordingRenderProvider();
            Camera.Provider = provider;
            Mesh.Provider = provider;
            Material.Provider = provider;
            MeshFilter.Provider = provider;
            MeshRenderer.Provider = provider;
            Light.Provider = provider;
            try
            {
                Material material = new Material();
                material.SetColor(new Color(1f, 0f, 0f, 1f));

                Mesh mesh = new Mesh();
                Vector3[] meshVertices = { Vector3.zero, Vector3.up };
                Vector3[] meshNormals = { Vector3.up, Vector3.up };
                int[] meshTriangles = { 0, 1, 0 };
                mesh.SetVertices(meshVertices);
                mesh.SetNormals(meshNormals);
                mesh.SetTriangles(meshTriangles);

                GameObject firstObject = new GameObject("FirstQuad");
                MeshFilter firstFilter = firstObject.AddComponent<MeshFilter>();
                MeshRenderer firstRenderer = firstObject.AddComponent<MeshRenderer>();
                firstFilter.sharedMesh = mesh;
                firstRenderer.sharedMaterial = material;

                GameObject secondObject = new GameObject("SecondQuad");
                MeshFilter secondFilter = secondObject.AddComponent<MeshFilter>();
                MeshRenderer secondRenderer = secondObject.AddComponent<MeshRenderer>();
                secondFilter.sharedMesh = mesh;
                secondRenderer.sharedMaterial = material;

                Check.Equal("Both renderers bind the shared material", 2, provider.RendererMaterialHandles.Count);
                Check.That("Shared material resolves to one native handle", provider.RendererMaterialHandles[0] == provider.RendererMaterialHandles[1]);
                Check.That("Shared material handle is valid", provider.RendererMaterialHandles[0] != 0UL);
                Check.That("Both renderers bind the shared mesh", provider.RendererMeshHandles[0] == provider.RendererMeshHandles[1]);

                Check.Equal("Shared material colour reaches the provider once", 1, provider.MaterialColorHandles.Count);
                Check.Equal("Shared material colour is the first colour", 0f, provider.MaterialColors[0].g);

                material.SetColor(new Color(0f, 1f, 0f, 1f));
                Check.Equal("Shared material colour update reaches the provider", 2, provider.MaterialColorHandles.Count);
                Check.That("Shared material colour updates the shared handle", provider.MaterialColorHandles[1] == provider.RendererMaterialHandles[0]);
                Check.Equal("Shared material colour is the new colour", 1f, provider.MaterialColors[1].g);
            }
            finally
            {
                Camera.Provider = savedCamera;
                Mesh.Provider = savedMesh;
                Material.Provider = savedMaterial;
                MeshFilter.Provider = savedFilter;
                MeshRenderer.Provider = savedRenderer;
                Light.Provider = savedLight;
            }
        }

        private static void TestMaterialPropertyBlockSharedMaterialDivergence()
        {
            IRenderProvider? savedCamera = Camera.Provider;
            IRenderProvider? savedMesh = Mesh.Provider;
            IRenderProvider? savedMaterial = Material.Provider;
            IRenderProvider? savedFilter = MeshFilter.Provider;
            IRenderProvider? savedRenderer = MeshRenderer.Provider;
            IRenderProvider? savedLight = Light.Provider;
            RecordingRenderProvider provider = new RecordingRenderProvider();
            Camera.Provider = provider;
            Mesh.Provider = provider;
            Material.Provider = provider;
            MeshFilter.Provider = provider;
            MeshRenderer.Provider = provider;
            Light.Provider = provider;
            try
            {
                Material material = new Material();
                material.SetColor(new Color(1f, 0f, 0f, 1f));

                Mesh mesh = new Mesh();
                Vector3[] meshVertices = { Vector3.zero, Vector3.up };
                Vector3[] meshNormals = { Vector3.up, Vector3.up };
                int[] meshTriangles = { 0, 1, 0 };
                mesh.SetVertices(meshVertices);
                mesh.SetNormals(meshNormals);
                mesh.SetTriangles(meshTriangles);

                GameObject firstObject = new GameObject("MpbFirstQuad");
                MeshFilter firstFilter = firstObject.AddComponent<MeshFilter>();
                MeshRenderer firstRenderer = firstObject.AddComponent<MeshRenderer>();
                firstFilter.sharedMesh = mesh;
                firstRenderer.sharedMaterial = material;

                GameObject secondObject = new GameObject("MpbSecondQuad");
                MeshFilter secondFilter = secondObject.AddComponent<MeshFilter>();
                MeshRenderer secondRenderer = secondObject.AddComponent<MeshRenderer>();
                secondFilter.sharedMesh = mesh;
                secondRenderer.sharedMaterial = material;

                Check.That("Both renderers share one native material handle", provider.RendererMaterialHandles[0] == provider.RendererMaterialHandles[1]);
                Check.Equal("Shared material colour was set once before the property block", 1, provider.MaterialColorHandles.Count);
                Check.Equal("Shared material stays red before the property block", 1f, material.color.r);
                Check.Equal("Shared material green channel stays zero before the property block", 0f, material.color.g);

                MaterialPropertyBlock block = new MaterialPropertyBlock();
                block.SetColor("_Color", new Color(0f, 1f, 0f, 1f));
                firstRenderer.SetPropertyBlock(block);

                Check.Equal("Property block colour reaches the first renderer only", 1, provider.PropertyBlockRendererHandles.Count);
                Check.That("Property block targets the first renderer handle", provider.PropertyBlockRendererHandles[0] == 17UL);
                Check.That("Property block marks the override as present", provider.PropertyBlockHasColor[0]);
                Check.Equal("Property block colour is green", 1f, provider.PropertyBlockColors[0].g);
                Check.Equal("Shared material colour is unchanged after SetPropertyBlock", 1f, material.color.r);
                Check.Equal("Shared material green channel stays zero after SetPropertyBlock", 0f, material.color.g);
                Check.Equal("Shared material SetColor was not called again by SetPropertyBlock", 1, provider.MaterialColorHandles.Count);

                MaterialPropertyBlock readBack = new MaterialPropertyBlock();
                firstRenderer.GetPropertyBlock(readBack);
                Check.Equal("GetPropertyBlock returns the override red channel", 0f, readBack.GetColor("_Color").r);
                Check.Equal("GetPropertyBlock returns the override green channel", 1f, readBack.GetColor("_Color").g);

                MaterialPropertyBlock empty = new MaterialPropertyBlock();
                secondRenderer.GetPropertyBlock(empty);
                Check.Equal("Second renderer has no property block colour", 0f, empty.GetColor("_Color").a);

                firstRenderer.SetPropertyBlock(null);
                Check.Equal("Clearing the property block reaches the provider", 2, provider.PropertyBlockRendererHandles.Count);
                Check.That("Cleared property block marks the override as absent", !provider.PropertyBlockHasColor[1]);
                Check.Equal("Shared material colour remains red after clear", 1f, material.color.r);
            }
            finally
            {
                Camera.Provider = savedCamera;
                Mesh.Provider = savedMesh;
                Material.Provider = savedMaterial;
                MeshFilter.Provider = savedFilter;
                MeshRenderer.Provider = savedRenderer;
                Light.Provider = savedLight;
            }
        }

        private static void TestLightTypeRangeAndSpotAngle()
        {
            IRenderProvider? savedLight = Light.Provider;
            RecordingRenderProvider provider = new RecordingRenderProvider();
            Light.Provider = provider;
            try
            {
                GameObject lightObject = new GameObject("PointLight");
                Light light = lightObject.AddComponent<Light>();
                light.type = LightType.Point;
                Check.That("Point light type is accepted", light.type == LightType.Point);
                Check.Equal("Point light kind reaches the provider", (int)LightType.Point, provider.LastLightKind);
                Check.Equal("Point light range reaches the provider", 10f, provider.LastLightRange);
                Check.Equal("Point light spot angle reaches the provider", 30f, provider.LastLightSpotAngle);

                light.type = LightType.Spot;
                Check.That("Spot light type is accepted", light.type == LightType.Spot);
                Check.Equal("Spot light kind reaches the provider", (int)LightType.Spot, provider.LastLightKind);

                light.range = 25f;
                Check.Equal("Light range reaches the provider", 25f, provider.LastLightRange);
                light.spotAngle = 45f;
                Check.Equal("Light spot angle reaches the provider", 45f, provider.LastLightSpotAngle);
                light.innerSpotAngle = 20f;
                Check.Equal("Light inner spot angle reaches the provider", 20f, provider.LastLightInnerSpotAngle);

                try
                {
                    light.type = LightType.Area;
                    Check.That("Area light type is rejected", false);
                }
                catch (NotSupportedException exception)
                {
                    Check.That("Unsupported light message names the type", exception.Message.Contains("Area", StringComparison.Ordinal));
                    Check.That("Unsupported light message names the renderer", exception.Message.Contains("not supported", StringComparison.Ordinal));
                }

                Check.That("Light keeps the spot type after a rejected change", light.type == LightType.Spot);

                try
                {
                    light.range = -1f;
                    Check.That("Negative light range is rejected", false);
                }
                catch (ArgumentOutOfRangeException)
                {
                    Check.That("Negative light range is rejected", true);
                }

                try
                {
                    light.spotAngle = 181f;
                    Check.That("Out of range spot angle is rejected", false);
                }
                catch (ArgumentOutOfRangeException)
                {
                    Check.That("Out of range spot angle is rejected", true);
                }
            }
            finally
            {
                Light.Provider = savedLight;
            }
        }

        /// <summary>The shadow mode round trip through the native runtime: the managed
        /// setter reaches the native renderer and the native getter reads it back.</summary>
        private static void TestNativeShadowCastingModeRoundTrip()
        {
            using (BridgeHost host = new BridgeHost())
            {
                IRenderProvider? provider = MeshRenderer.Provider;
                Check.That("The native render provider is attached", provider != null);
                if (provider == null)
                {
                    return;
                }

                GameObject owner = new GameObject("NativeShadowQuad");
                MeshRenderer renderer = owner.AddComponent<MeshRenderer>();
                Mesh mesh = new Mesh();
                mesh.SetVertices(new Vector3[] { Vector3.zero, Vector3.up });
                mesh.SetNormals(new Vector3[] { Vector3.up, Vector3.up });
                mesh.SetTriangles(new int[] { 0, 1, 0 });
                MeshFilter filter = owner.AddComponent<MeshFilter>();
                filter.sharedMesh = mesh;
                renderer.sharedMaterial = new Material();

                renderer.shadowCastingMode = ShadowCastingMode.TwoSided;
                Check.Equal("The managed shadow mode is the two sided mode", (int)ShadowCastingMode.TwoSided, (int)renderer.shadowCastingMode);

                ulong handle = renderer.NativeRendererHandle;
                if (handle != 0UL)
                {
                    Check.That("The native runtime reports the shadow mode", provider.TryGetRendererShadowCastingMode(handle, out ShadowCastingMode nativeMode));
                    Check.Equal("The native runtime reports the two sided shadow mode", (int)ShadowCastingMode.TwoSided, (int)nativeMode);
                }
            }
        }

        /// <summary>The quality shadow settings round trip through the native runtime:
        /// the managed setters reach the native quality host and the getters read it back.</summary>
        private static void TestNativeQualityShadowSettings()
        {
            using (BridgeHost host = new BridgeHost())
            {
                IQualityShadowProvider? provider = QualitySettings.Provider;
                Check.That("The native quality host is attached", provider != null);

                QualitySettings.ResetToDefaults();
                Check.Equal("The default cascade count is one", 1, QualitySettings.shadowCascades);
                Check.Equal("The default cascade distance is fifty", 50f, QualitySettings.shadowDistance);
                Check.Equal("The default two cascade split is a third", 0.33333334f, QualitySettings.shadowCascade2Split);

                QualitySettings.shadowCascades = 2;
                Check.Equal("The cascade count reads the two cascades back", 2, QualitySettings.shadowCascades);
                QualitySettings.shadowDistance = 120f;
                Check.Equal("The cascade distance reads the distance back", 120f, QualitySettings.shadowDistance);
                QualitySettings.shadowCascade2Split = 0.25f;
                Check.Equal("The two cascade split reads the split back", 0.25f, QualitySettings.shadowCascade2Split);
                QualitySettings.shadowCascade4Split = new Vector3(0.1f, 0.25f, 0.5f);
                Vector3 split = QualitySettings.shadowCascade4Split;
                Check.That("The four cascade split reads the split back", Math.Abs(split.x - 0.1f) < 0.001f && Math.Abs(split.y - 0.25f) < 0.001f && Math.Abs(split.z - 0.5f) < 0.001f);

                QualitySettings.ResetToDefaults();
                Check.Equal("The reset restores the single cascade", 1, QualitySettings.shadowCascades);
            }
        }

        private static void TestEndToEndRender()
        {
            string tempDir = Path.Combine(
                Path.GetTempPath(),
                "unitas_bridge_render_" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(tempDir);
            string scenePath = Path.Combine(tempDir, "render.unity");
            File.WriteAllText(scenePath, RenderSceneYaml);
            ScriptGlueRegistry.Clear();
            RenderCameraScript? cameraScript = null;
            RenderQuadScript? quadScript = null;
            RenderLightScript? lightScript = null;
            ScriptGlueRegistry.Register(CameraGuid, () => cameraScript = new RenderCameraScript());
            ScriptGlueRegistry.Register(QuadGuid, () => quadScript = new RenderQuadScript());
            ScriptGlueRegistry.Register(LightGuid, () => lightScript = new RenderLightScript());
            try
            {
                using (BridgeHost host = new BridgeHost())
                {
                    host.LoadScene(scenePath);
                    host.Tick(0.0);
                    Check.That("Render camera script is created", cameraScript != null);
                    Check.That("Render quad script is created", quadScript != null);
                    Check.That("Render light script is created", lightScript != null);
                    if (cameraScript == null || quadScript == null || lightScript == null)
                    {
                        return;
                    }

                    GameObject cameraObject = cameraScript.gameObject;
                    GameObject quadObject = quadScript.gameObject;
                    GameObject lightObject = lightScript.gameObject;

                    Camera camera = cameraObject.AddComponent<Camera>();
                    camera.orthographic = false;
                    camera.fieldOfView = 60f;
                    camera.nearClipPlane = 0.3f;
                    camera.farClipPlane = 100f;
                    camera.backgroundColor = new Color(0f, 0f, 0f, 1f);
                    camera.pixelWidth = FrameWidth;
                    camera.pixelHeight = FrameHeight;

                    string capturePath = Path.Combine(tempDir, "capture.bmp");
                    camera.CaptureToFile(capturePath);

                    Vector3 cameraPosition = cameraObject.transform.position;
                    Ray centreRay = camera.ScreenPointToRay(new Vector3(FrameWidth / 2f, FrameHeight / 2f, 0f));
                    Check.That("Screen point ray is normalised", Math.Abs(centreRay.direction.magnitude - 1f) < AxisTolerance);
                    Check.That("Screen point ray starts at the camera position", Vector3.Distance(centreRay.origin, cameraPosition) < AxisTolerance);
                    Check.That(
                        "Screen point ray follows the camera axis",
                        Math.Abs(centreRay.direction.z) > 1f - AxisTolerance
                            && Math.Abs(centreRay.direction.x) < AxisTolerance
                            && Math.Abs(centreRay.direction.y) < AxisTolerance);

                    Vector3 forward = centreRay.direction.normalized;
                    Vector3 toCamera = -forward;
                    Vector3 right = Vector3.Cross(forward, Vector3.up).normalized;
                    Vector3 quadCentre = cameraPosition + (forward * SceneDepth);

                    Mesh mesh = new Mesh();
                    Vector3[] quadVertices =
                    {
                        quadCentre + (right * -HalfQuadSize) + (Vector3.up * -HalfQuadSize),
                        quadCentre + (right * HalfQuadSize) + (Vector3.up * -HalfQuadSize),
                        quadCentre + (right * HalfQuadSize) + (Vector3.up * HalfQuadSize),
                        quadCentre + (right * -HalfQuadSize) + (Vector3.up * HalfQuadSize),
                    };
                    Vector3[] quadNormals = { toCamera, toCamera, toCamera, toCamera };
                    int[] quadTriangles = { 0, 1, 2, 0, 2, 3 };
                    mesh.SetVertices(quadVertices);
                    mesh.SetNormals(quadNormals);
                    mesh.SetTriangles(quadTriangles);

                    Material material = new Material();
                    material.SetColor(new Color(1f, 1f, 1f, 1f));

                    MeshFilter filter = quadObject.AddComponent<MeshFilter>();
                    MeshRenderer renderer = quadObject.AddComponent<MeshRenderer>();
                    filter.sharedMesh = mesh;
                    renderer.sharedMaterial = material;

                    Light light = lightObject.AddComponent<Light>();
                    light.direction = toCamera;
                    light.color = new Color(1f, 1f, 1f, 1f);
                    light.intensity = 1f;

                    camera.CaptureToFile(capturePath);
                    Check.That("Capture writes a file", File.Exists(capturePath));
                    if (!File.Exists(capturePath))
                    {
                        return;
                    }

                    byte[] frame = File.ReadAllBytes(capturePath);
                    Check.That("Capture is a BMP file", frame.Length > 54 && frame[0] == (byte)'B' && frame[1] == (byte)'M');
                    Check.Equal("Capture header carries the requested width", FrameWidth, ReadBmpDimension(frame, 18));
                    Check.Equal("Capture header carries the requested height", FrameHeight, ReadBmpDimension(frame, 22));

                    Vector3 screenPoint = camera.WorldToScreenPoint(quadCentre);
                    Check.That(
                        "Point on the camera axis projects to the frame centre",
                        Math.Abs(screenPoint.x - (FrameWidth / 2f)) < CentreTolerance
                            && Math.Abs(screenPoint.y - (FrameHeight / 2f)) < CentreTolerance);

                    Vector3 viewportPoint = new Vector3(screenPoint.x / FrameWidth, screenPoint.y / FrameHeight, screenPoint.z);
                    Vector3 roundTrip = camera.ViewportToWorldPoint(viewportPoint);
                    Check.That("Viewport round trip returns the world point", Vector3.Distance(roundTrip, quadCentre) < 0.01f);

                    int foreground = FindForegroundBounds(frame, FrameWidth, FrameHeight, out float minX, out float maxX, out float minY, out float maxY);
                    Check.That("Capture contains a pixel that is not the background colour", foreground > 0);
                    Check.That(
                        "Projected point falls inside the rendered object",
                        screenPoint.x >= minX - 1f && screenPoint.x <= maxX + 1f && screenPoint.y >= minY - 1f && screenPoint.y <= maxY + 1f);

                    int[] before = ReadPixel(frame, FrameWidth, FrameHeight, screenPoint.x, screenPoint.y);
                    uint[] idMap = camera.CaptureIdMap();
                    Check.Equal("CaptureIdMap returns width * height entries", FrameWidth * FrameHeight, idMap.Length);
                    int idCol = Math.Max(0, Math.Min(FrameWidth - 1, (int)Math.Floor(screenPoint.x)));
                    int idRow = Math.Max(0, Math.Min(FrameHeight - 1, (int)Math.Floor((FrameHeight - 1f) - screenPoint.y)));
                    Check.That("CaptureIdMap resolves the rendered object at the projected centre", idMap[(idRow * FrameWidth) + idCol] > 0U);
                    material.SetColor(new Color(1f, 0f, 0f, 1f));
                    camera.CaptureToFile(capturePath);
                    byte[] recoloured = File.ReadAllBytes(capturePath);
                    int[] after = ReadPixel(recoloured, FrameWidth, FrameHeight, screenPoint.x, screenPoint.y);
                    Check.That(
                        "Shared material colour reaches the rendered frame",
                        before[0] != after[0] || before[1] != after[1] || before[2] != after[2]);
                }
            }
            finally
            {
                ScriptGlueRegistry.Clear();
                if (Directory.Exists(tempDir))
                {
                    Directory.Delete(tempDir, true);
                }
            }
        }

        private static int ReadBmpDimension(byte[] frame, int offset)
        {
            return BitConverter.ToInt32(frame, offset);
        }

        private static int FindForegroundBounds(byte[] frame, int width, int height, out float minX, out float maxX, out float minY, out float maxY)
        {
            int stride = (width * 3 + 3) & ~3;
            int minColumn = width;
            int maxColumn = -1;
            int minRow = height;
            int maxRow = -1;
            int count = 0;
            for (int row = 0; row < height; row++)
            {
                int offset = 54 + (row * stride);
                for (int column = 0; column < width; column++)
                {
                    int pixel = offset + (column * 3);
                    if (frame[pixel] == 0 && frame[pixel + 1] == 0 && frame[pixel + 2] == 0)
                    {
                        continue;
                    }

                    count++;
                    if (column < minColumn)
                    {
                        minColumn = column;
                    }

                    if (column > maxColumn)
                    {
                        maxColumn = column;
                    }

                    if (row < minRow)
                    {
                        minRow = row;
                    }

                    if (row > maxRow)
                    {
                        maxRow = row;
                    }
                }
            }

            minX = minColumn + 0.5f;
            maxX = maxColumn + 0.5f;
            minY = minRow + 0.5f;
            maxY = maxRow + 0.5f;
            return count;
        }

        private static int[] ReadPixel(byte[] frame, int width, int height, float screenX, float screenY)
        {
            int stride = (width * 3 + 3) & ~3;
            int column = Math.Max(0, Math.Min(width - 1, (int)Math.Floor(screenX - 0.5f)));
            int row = Math.Max(0, Math.Min(height - 1, (int)Math.Floor(screenY - 0.5f)));
            int offset = 54 + (row * stride) + (column * 3);
            return new int[] { frame[offset + 2], frame[offset + 1], frame[offset] };
        }

        private sealed class RecordingRenderProvider : IRenderProvider
        {
            public List<ulong> RendererMeshHandles { get; } = new List<ulong>();

            public List<ulong> RendererMaterialHandles { get; } = new List<ulong>();

            public List<ulong> MaterialColorHandles { get; } = new List<ulong>();

            public List<Color> MaterialColors { get; } = new List<Color>();

            public List<ulong> PropertyBlockRendererHandles { get; } = new List<ulong>();

            public List<bool> PropertyBlockHasColor { get; } = new List<bool>();

            public List<Color> PropertyBlockColors { get; } = new List<Color>();

            public List<int> LightKinds { get; } = new List<int>();

            public List<float> LightRanges { get; } = new List<float>();

            public List<float> LightSpotAngles { get; } = new List<float>();

            public List<float> LightInnerSpotAngles { get; } = new List<float>();

            public List<int> ShadowCastingModes { get; } = new List<int>();

            public List<ulong> ShadowCastingRendererHandles { get; } = new List<ulong>();

            public int LastLightKind => LightKinds.Count > 0 ? LightKinds[LightKinds.Count - 1] : -1;

            public float LastLightRange => LightRanges.Count > 0 ? LightRanges[LightRanges.Count - 1] : -1f;

            public float LastLightSpotAngle => LightSpotAngles.Count > 0 ? LightSpotAngles[LightSpotAngles.Count - 1] : -1f;

            public float LastLightInnerSpotAngle => LightInnerSpotAngles.Count > 0 ? LightInnerSpotAngles[LightInnerSpotAngles.Count - 1] : -1f;

            private ulong _nextRendererHandle = 17UL;

            public ulong CreateMesh(Vector3[] vertices, Vector3[] normals, int[] triangles, Vector2[] uvs, IndexFormat indexFormat)
            {
                return 7UL;
            }

            public void DestroyMesh(ulong meshHandle)
            {
            }

            public ulong CreateMaterial()
            {
                return 11UL;
            }

            public void SetMaterialColor(ulong materialHandle, Color color)
            {
                MaterialColorHandles.Add(materialHandle);
                MaterialColors.Add(color);
            }

            public ulong CreateCamera(ulong entityId)
            {
                return 13UL;
            }

            public void UpdateCamera(ulong cameraHandle, float orthographicSize, float fieldOfView, float nearClipPlane, float farClipPlane, Color backgroundColor, float depth, Rect rect, CameraClearFlags clearFlags, int cullingMask)
            {
            }

            public Vector3 WorldToScreenPoint(ulong cameraHandle, Vector3 worldPoint)
            {
                return Vector3.zero;
            }

            public Ray ScreenPointToRay(ulong cameraHandle, Vector3 screenPoint)
            {
                return default;
            }

            public ulong CreateRenderer(ulong entityId, ulong meshHandle, ulong materialHandle)
            {
                RendererMeshHandles.Add(meshHandle);
                RendererMaterialHandles.Add(materialHandle);
                ulong handle = _nextRendererHandle;
                _nextRendererHandle++;
                return handle;
            }

            public void SetRendererEnabled(ulong rendererHandle, bool enabled)
            {
            }

            public void SetRendererPropertyBlockColor(ulong rendererHandle, Color color, bool hasColor)
            {
                PropertyBlockRendererHandles.Add(rendererHandle);
                PropertyBlockHasColor.Add(hasColor);
                PropertyBlockColors.Add(color);
            }

            public void SetRendererShadowCastingMode(ulong rendererHandle, ShadowCastingMode mode)
            {
                ShadowCastingRendererHandles.Add(rendererHandle);
                ShadowCastingModes.Add((int)mode);
            }

            public bool TryGetRendererShadowCastingMode(ulong rendererHandle, out ShadowCastingMode mode)
            {
                // The renderer holds the mode it was last given, the way the native
                // renderer holds its own shadow casting mode.
                for (int index = ShadowCastingRendererHandles.Count - 1; index >= 0; index--)
                {
                    if (ShadowCastingRendererHandles[index] == rendererHandle)
                    {
                        mode = (ShadowCastingMode)ShadowCastingModes[index];
                        return true;
                    }
                }

                mode = ShadowCastingMode.On;
                return false;
            }

            public ulong CreateLight(ulong entityId)
            {
                return 19UL;
            }

            public void UpdateLight(ulong lightHandle, LightType kind, Vector3 direction, Color color, float intensity, float range, float spotAngle, float innerSpotAngle)
            {
                LightKinds.Add((int)kind);
                LightRanges.Add(range);
                LightSpotAngles.Add(spotAngle);
                LightInnerSpotAngles.Add(innerSpotAngle);
            }

            public byte[] RenderFrame(ulong cameraHandle, uint width, uint height)
            {
                return Array.Empty<byte>();
            }

            public uint[] RenderIdMap(ulong cameraHandle, uint width, uint height)
            {
                return Array.Empty<uint>();
            }
        }

        private sealed class RecordingQualityProvider : IQualityShadowProvider
        {
            public int ShadowCascades { get; private set; } = -1;

            public float ShadowDistance { get; private set; } = -1f;

            public float ShadowCascade2Split { get; private set; } = -1f;

            public Vector3 ShadowCascade4Split { get; private set; } = Vector3.zero;

            /// <summary>Whether the provider answers reads, the way a native runtime with a quality level does.</summary>
            public bool AnswersReads { get; set; } = true;

            private bool _hasShadowCascade4Split;

            public void SetShadowCascades(int cascades)
            {
                ShadowCascades = cascades;
            }

            public void SetShadowDistance(float distance)
            {
                ShadowDistance = distance;
            }

            public void SetShadowCascade2Split(float split)
            {
                ShadowCascade2Split = split;
            }

            public void SetShadowCascade4Split(Vector3 split)
            {
                ShadowCascade4Split = split;
                _hasShadowCascade4Split = true;
            }

            public bool TryGetShadowCascades(out int cascades)
            {
                cascades = ShadowCascades;
                return AnswersReads && ShadowCascades >= 0;
            }

            public bool TryGetShadowDistance(out float distance)
            {
                distance = ShadowDistance;
                return AnswersReads && ShadowDistance >= 0f;
            }

            public bool TryGetShadowCascade2Split(out float split)
            {
                split = ShadowCascade2Split;
                return AnswersReads && ShadowCascade2Split >= 0f;
            }

            public bool TryGetShadowCascade4Split(out Vector3 split)
            {
                split = ShadowCascade4Split;
                return AnswersReads && _hasShadowCascade4Split;
            }
        }
    }
}
