using System;
using System.Globalization;
using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_mesh_create", CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_mesh_create(ulong handle, IntPtr positions, uint positionCount, IntPtr normals, uint normalCount, IntPtr indices, uint indexCount);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_mesh_destroy", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_mesh_destroy(ulong handle, ulong mesh);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_material_create", CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_material_create(ulong handle);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_material_set_color", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_material_set_color(ulong handle, ulong material, float r, float g, float b, float a);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_camera_create", CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_camera_create(ulong handle, ulong entity);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_camera_update", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_camera_update(ulong handle, ulong camera, IntPtr blob);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_renderer_create", CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_renderer_create(ulong handle, ulong entity, ulong mesh, ulong material);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_renderer_set_enabled", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_renderer_set_enabled(ulong handle, ulong renderer, byte enabled);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_renderer_set_shadow_casting_mode", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_renderer_set_shadow_casting_mode(ulong handle, ulong renderer, uint mode);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_renderer_get_shadow_casting_mode", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_renderer_get_shadow_casting_mode(ulong handle, ulong renderer);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_quality_set_shadow_cascades", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_quality_set_shadow_cascades(ulong handle, uint cascades);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_quality_get_shadow_cascades", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_quality_get_shadow_cascades(ulong handle);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_quality_set_shadow_distance", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_quality_set_shadow_distance(ulong handle, float distance);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_quality_get_shadow_distance", CallingConvention = CallingConvention.Cdecl)]
        public static extern float unitas_runtime_render_quality_get_shadow_distance(ulong handle);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_quality_set_shadow_cascade2_split", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_quality_set_shadow_cascade2_split(ulong handle, float split);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_quality_get_shadow_cascade2_split", CallingConvention = CallingConvention.Cdecl)]
        public static extern float unitas_runtime_render_quality_get_shadow_cascade2_split(ulong handle);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_quality_set_shadow_cascade4_split", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_quality_set_shadow_cascade4_split(ulong handle, float s0, float s1, float s2);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_quality_get_shadow_cascade4_split", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_quality_get_shadow_cascade4_split(ulong handle, IntPtr outSplits);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light_create", CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_light_create(ulong handle, ulong entity);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light_update", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_light_update(ulong handle, ulong light, uint kind, float directionX, float directionY, float directionZ, float colorR, float colorG, float colorB, float intensity, float range, float spotAngle, float innerSpotAngle);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_frame", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_render_frame(ulong handle, ulong camera, uint width, uint height);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_id_map", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_render_id_map(ulong handle, ulong camera, uint width, uint height);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_camera_world_to_screen_point", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_camera_world_to_screen_point(ulong handle, ulong camera, float x, float y, float z, IntPtr outBuffer);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_camera_screen_point_to_ray", CallingConvention = CallingConvention.Cdecl)]
        internal static extern int unitas_runtime_camera_screen_point_to_ray(ulong handle, ulong camera, float x, float y, float z, IntPtr outBuffer);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_buffer", CallingConvention = CallingConvention.Cdecl)]
        internal static extern ulong unitas_runtime_render_buffer(ulong handle, ulong capacity);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_create", CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_render_light2d_create(ulong handle, ulong entity);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_destroy", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_destroy(ulong handle, ulong light);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_set_kind", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_set_kind(ulong handle, ulong light, uint kind);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_get_kind", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_get_kind(ulong handle, ulong light);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_set_color", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_set_color(ulong handle, ulong light, float r, float g, float b);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_set_intensity", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_set_intensity(ulong handle, ulong light, float intensity);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_set_radii", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_set_radii(ulong handle, ulong light, float innerRadius, float outerRadius);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_set_angles", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_set_angles(ulong handle, ulong light, float innerAngleDeg, float outerAngleDeg);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_set_position", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_set_position(ulong handle, ulong light, float x, float y);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_set_direction", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_set_direction(ulong handle, ulong light, float x, float y);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_set_enabled", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_set_enabled(ulong handle, ulong light, byte enabled);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_light2d_get_state", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_light2d_get_state(ulong handle, ulong light, IntPtr blob);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_sorting_group_set", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_sorting_group_set(ulong handle, ulong entity, int sortingLayer, int sortingOrder, byte enabled);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_sorting_group_clear", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_sorting_group_clear(ulong handle, ulong entity);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_sorting_group_get_state", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_sorting_group_get_state(ulong handle, ulong entity, IntPtr blob);

        private static readonly RuntimeSortingGroupHost SortingGroupHostInstance = CreateSortingGroupHost();

        /// <summary>The sorting-group host the managed factory resolves, null before the bridge initialized it.</summary>
        internal static UnityEngine.Rendering.ISortingGroupProvider? SortingGroupHost =>
            SortingGroupHostInstance.HasActiveRuntime ? SortingGroupHostInstance : null;

        private static RuntimeSortingGroupHost CreateSortingGroupHost()
        {
            RuntimeSortingGroupHost host = new RuntimeSortingGroupHost();
            UnityEngine.Rendering.SortingGroup.RegisterDefaultProviderFactory(
                () => host.HasActiveRuntime ? host : null);
            return host;
        }

        public static void AttachSortingGroupHost(ulong runtime)
        {
            SortingGroupHostInstance.Attach(runtime);
        }

        public static void DetachSortingGroupHost(ulong runtime)
        {
            SortingGroupHostInstance.Detach(runtime);
        }

        public static ulong ActiveSortingGroupRuntime => SortingGroupHostInstance.CurrentRuntime;

        private sealed class RuntimeSortingGroupHost : UnityEngine.Rendering.ISortingGroupProvider
        {
            private ulong _liveRuntime;

            private ulong EffectiveRuntime => _liveRuntime != 0UL ? _liveRuntime : PlayerLoopRuntime;

            internal ulong CurrentRuntime => EffectiveRuntime;

            internal bool HasActiveRuntime => EffectiveRuntime != 0UL;

            public void Attach(ulong runtime)
            {
                _liveRuntime = runtime;
            }

            public void Detach(ulong runtime)
            {
                if (_liveRuntime == runtime)
                {
                    _liveRuntime = 0UL;
                }
            }

            public bool TrySetSortingGroup(ulong entity, int sortingLayerId, int sortingOrder, bool enabled)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || entity == 0UL)
                {
                    return false;
                }

                return unitas_runtime_sorting_group_set(runtime, entity, sortingLayerId, sortingOrder, enabled ? (byte)1 : (byte)0) == 0;
            }

            public bool TryClearSortingGroup(ulong entity)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || entity == 0UL)
                {
                    return false;
                }

                return unitas_runtime_sorting_group_clear(runtime, entity) == 0;
            }

            public bool TryGetSortingGroupState(ulong entity, out UnityEngine.Rendering.SortingGroupState state)
            {
                state = new UnityEngine.Rendering.SortingGroupState(0, 0, false);
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || entity == 0UL)
                {
                    return false;
                }

                IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, 12);
                if (buffer == IntPtr.Zero)
                {
                    return false;
                }

                if (unitas_runtime_sorting_group_get_state(runtime, entity, buffer) != 0)
                {
                    return false;
                }

                // The native state is three little-endian int32 values:
                // sorting layer id, sorting order, enabled.
                state = new UnityEngine.Rendering.SortingGroupState(
                    Marshal.ReadInt32(buffer, 0),
                    Marshal.ReadInt32(buffer, 4),
                    Marshal.ReadInt32(buffer, 8) != 0);
                return true;
            }
        }

        private static readonly RuntimeQualityHost QualityHostInstance = CreateQualityHost();

        private static RuntimeQualityHost CreateQualityHost()
        {
            RuntimeQualityHost host = new RuntimeQualityHost();
            UnityEngine.QualitySettings.RegisterDefaultProviderFactory(() => host.HasActiveRuntime ? host : null);
            return host;
        }

        private sealed class RuntimeQualityHost : UnityEngine.IQualityShadowProvider
        {
            // The native runtime answers -3 when it holds no quality level: the managed
            // defaults stand and the call is not a failure.
            private const int NoQualityLevelResult = -3;

            private const int Cascade4SplitFloats = 3;

            private ulong _liveRuntime;

            private ulong EffectiveRuntime => _liveRuntime != 0UL ? _liveRuntime : PlayerLoopRuntime;

            internal bool HasActiveRuntime => EffectiveRuntime != 0UL;

            public void Attach(ulong runtime)
            {
                _liveRuntime = runtime;
            }

            public void Detach(ulong runtime)
            {
                if (_liveRuntime == runtime)
                {
                    _liveRuntime = 0UL;
                }
            }

            public void SetShadowCascades(int cascades)
            {
                if (cascades < 0)
                {
                    throw new ArgumentOutOfRangeException(nameof(cascades), cascades, "The shadow cascade count must not be negative.");
                }

                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return;
                }

                int result = unitas_runtime_render_quality_set_shadow_cascades(runtime, (uint)cascades);
                ThrowIfQualityFailed(runtime, result, "Failed to set the native shadow cascade count");
            }

            public void SetShadowDistance(float distance)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return;
                }

                int result = unitas_runtime_render_quality_set_shadow_distance(runtime, distance);
                ThrowIfQualityFailed(runtime, result, "Failed to set the native shadow distance");
            }

            public void SetShadowCascade2Split(float split)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return;
                }

                int result = unitas_runtime_render_quality_set_shadow_cascade2_split(runtime, split);
                ThrowIfQualityFailed(runtime, result, "Failed to set the native two cascade split");
            }

            public void SetShadowCascade4Split(UnityEngine.Vector3 split)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return;
                }

                int result = unitas_runtime_render_quality_set_shadow_cascade4_split(runtime, split.x, split.y, split.z);
                ThrowIfQualityFailed(runtime, result, "Failed to set the native four cascade splits");
            }

            public bool TryGetShadowCascades(out int cascades)
            {
                cascades = 0;
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return false;
                }

                int value = unitas_runtime_render_quality_get_shadow_cascades(runtime);
                if (value <= 0)
                {
                    // The native runtime holds no quality level, so the managed defaults stand.
                    return false;
                }

                cascades = value;
                return true;
            }

            public bool TryGetShadowDistance(out float distance)
            {
                distance = 0f;
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || !HasNativeQualityLevel(runtime))
                {
                    return false;
                }

                distance = unitas_runtime_render_quality_get_shadow_distance(runtime);
                return true;
            }

            public bool TryGetShadowCascade2Split(out float split)
            {
                split = 0f;
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || !HasNativeQualityLevel(runtime))
                {
                    return false;
                }

                split = unitas_runtime_render_quality_get_shadow_cascade2_split(runtime);
                return true;
            }

            public bool TryGetShadowCascade4Split(out UnityEngine.Vector3 split)
            {
                split = UnityEngine.Vector3.zero;
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || !HasNativeQualityLevel(runtime))
                {
                    return false;
                }

                IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, Cascade4SplitFloats * sizeof(float));
                if (buffer == IntPtr.Zero)
                {
                    return false;
                }

                if (unitas_runtime_render_quality_get_shadow_cascade4_split(runtime, buffer) != 0)
                {
                    return false;
                }

                float[] values = new float[Cascade4SplitFloats];
                Marshal.Copy(buffer, values, 0, Cascade4SplitFloats);
                split = new UnityEngine.Vector3(values[0], values[1], values[2]);
                return true;
            }

            // A native runtime holds no quality level until a project loads one, and the
            // cascade count answers zero until then, so the managed defaults stand.
            private static bool HasNativeQualityLevel(ulong runtime)
            {
                return unitas_runtime_render_quality_get_shadow_cascades(runtime) > 0;
            }

            private static void ThrowIfQualityFailed(ulong runtime, int result, string message)
            {
                if (result == 0 || result == NoQualityLevelResult)
                {
                    return;
                }

                string code = result.ToString(CultureInfo.InvariantCulture);
                string? error = Marshal.PtrToStringUTF8(RuntimeInterop.unitas_runtime_error_message(runtime));
                if (string.IsNullOrEmpty(error))
                {
                    throw new InvalidOperationException(message + " (error code " + code + ").");
                }

                throw new InvalidOperationException(message + " (error code " + code + "): " + error);
            }
        }

        private static readonly RuntimeLight2DHost Light2DHostInstance = CreateLight2DHost();

        private static RuntimeLight2DHost CreateLight2DHost()
        {
            RuntimeLight2DHost host = new RuntimeLight2DHost();
            UnityEngine.Rendering.Universal.Light2D.RegisterDefaultProviderFactory(
                () => host.HasActiveRuntime ? host : null);
            return host;
        }

        public static void AttachLight2DHost(ulong runtime)
        {
            Light2DHostInstance.Attach(runtime);
        }

        public static void DetachLight2DHost(ulong runtime)
        {
            Light2DHostInstance.Detach(runtime);
        }

        public static ulong ActiveLight2DRuntime => Light2DHostInstance.CurrentRuntime;

        private sealed class RuntimeLight2DHost : UnityEngine.Rendering.Universal.ILight2DProvider
        {
            private ulong _liveRuntime;

            private ulong EffectiveRuntime => _liveRuntime != 0UL ? _liveRuntime : PlayerLoopRuntime;

            internal ulong CurrentRuntime => EffectiveRuntime;

            internal bool HasActiveRuntime => EffectiveRuntime != 0UL;

            public void Attach(ulong runtime)
            {
                _liveRuntime = runtime;
            }

            public void Detach(ulong runtime)
            {
                if (_liveRuntime == runtime)
                {
                    _liveRuntime = 0UL;
                }
            }

            public ulong CreateLight2D(ulong entityId)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return 0UL;
                }

                return unitas_runtime_render_light2d_create(runtime, entityId);
            }

            public void DestroyLight2D(ulong lightHandle)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_destroy(runtime, lightHandle);
            }

            public void SetLight2DKind(ulong lightHandle, UnityEngine.Rendering.Universal.Light2D.LightType kind)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_set_kind(runtime, lightHandle, (uint)kind);
            }

            public void SetLight2DColor(ulong lightHandle, UnityEngine.Color color)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_set_color(runtime, lightHandle, color.r, color.g, color.b);
            }

            public void SetLight2DIntensity(ulong lightHandle, float intensity)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_set_intensity(runtime, lightHandle, intensity);
            }

            public void SetLight2DRadii(ulong lightHandle, float innerRadius, float outerRadius)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_set_radii(runtime, lightHandle, innerRadius, outerRadius);
            }

            public void SetLight2DAngles(ulong lightHandle, float innerAngle, float outerAngle)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_set_angles(runtime, lightHandle, innerAngle, outerAngle);
            }

            public void SetLight2DPosition(ulong lightHandle, UnityEngine.Vector2 position)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_set_position(runtime, lightHandle, position.x, position.y);
            }

            public void SetLight2DDirection(ulong lightHandle, UnityEngine.Vector2 direction)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_set_direction(runtime, lightHandle, direction.x, direction.y);
            }

            public void SetLight2DEnabled(ulong lightHandle, bool enabled)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || lightHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_light2d_set_enabled(runtime, lightHandle, enabled ? (byte)1 : (byte)0);
            }
        }

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_create", CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_render_tilemap_create(ulong handle, ulong entity);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_destroy", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_destroy(ulong handle, ulong tilemap);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_set_mode", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_set_mode(ulong handle, ulong tilemap, uint mode);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_set_sorting_layer", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_set_sorting_layer(ulong handle, ulong tilemap, int sortingLayer);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_set_sorting_order", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_set_sorting_order(ulong handle, ulong tilemap, int sortingOrder);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_get_tile", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_get_tile(ulong handle, ulong tilemap, int x, int y, int z, IntPtr outTile);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_set_tile", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_set_tile(ulong handle, ulong tilemap, int x, int y, int z, ulong tile, ulong pathAddress, ulong pathLength);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_remove_tile", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_remove_tile(ulong handle, ulong tilemap, int x, int y, int z);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_clear_tiles", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_clear_tiles(ulong handle, ulong tilemap);

        [DllImport(LibraryName, EntryPoint = "unitas_runtime_render_tilemap_get_cell_bounds", CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_render_tilemap_get_cell_bounds(ulong handle, ulong tilemap, IntPtr outBounds);

        private static readonly RuntimeTilemapHost TilemapHostInstance = CreateTilemapHost();

        private static RuntimeTilemapHost CreateTilemapHost()
        {
            RuntimeTilemapHost host = new RuntimeTilemapHost();
            UnityEngine.Tilemaps.Tilemap.RegisterDefaultProviderFactory(
                () => host.HasActiveRuntime ? host : null);
            return host;
        }

        public static void AttachTilemapHost(ulong runtime)
        {
            TilemapHostInstance.Attach(runtime);
        }

        public static void DetachTilemapHost(ulong runtime)
        {
            TilemapHostInstance.Detach(runtime);
        }

        public static ulong ActiveTilemapRuntime => TilemapHostInstance.CurrentRuntime;

        private sealed class RuntimeTilemapHost : UnityEngine.Tilemaps.ITilemapProvider
        {
            private const int CellBoundsInts = 6;

            private readonly System.Collections.Generic.Dictionary<ulong, UnityEngine.Tilemaps.TileBase> _tiles =
                new System.Collections.Generic.Dictionary<ulong, UnityEngine.Tilemaps.TileBase>();

            private ulong _liveRuntime;

            private ulong EffectiveRuntime => _liveRuntime != 0UL ? _liveRuntime : PlayerLoopRuntime;

            internal ulong CurrentRuntime => EffectiveRuntime;

            internal bool HasActiveRuntime => EffectiveRuntime != 0UL;

            public void Attach(ulong runtime)
            {
                _liveRuntime = runtime;
            }

            public void Detach(ulong runtime)
            {
                if (_liveRuntime == runtime)
                {
                    _liveRuntime = 0UL;
                }
            }

            public ulong CreateTilemap(ulong entityId)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL)
                {
                    return 0UL;
                }

                return unitas_runtime_render_tilemap_create(runtime, entityId);
            }

            public void DestroyTilemap(ulong tilemapHandle)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_tilemap_destroy(runtime, tilemapHandle);
            }

            public void SetTilemapMode(ulong tilemapHandle, UnityEngine.Tilemaps.TilemapRenderer.Mode mode)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_tilemap_set_mode(runtime, tilemapHandle, (uint)mode);
            }

            public void SetTilemapSortingLayer(ulong tilemapHandle, int sortingLayerId)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_tilemap_set_sorting_layer(runtime, tilemapHandle, sortingLayerId);
            }

            public void SetTilemapSortingOrder(ulong tilemapHandle, int sortingOrder)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_tilemap_set_sorting_order(runtime, tilemapHandle, sortingOrder);
            }

            public UnityEngine.BoundsInt GetTilemapCellBounds(ulong tilemapHandle)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return default;
                }

                int[] values = new int[CellBoundsInts];
                IntPtr buffer = AcquireBuffer(runtime, CellBoundsInts * sizeof(int));
                if (unitas_runtime_render_tilemap_get_cell_bounds(runtime, tilemapHandle, buffer) != 0)
                {
                    return default;
                }

                Marshal.Copy(buffer, values, 0, CellBoundsInts);
                return new UnityEngine.BoundsInt(
                    new UnityEngine.Vector3Int(values[0], values[1], values[2]),
                    new UnityEngine.Vector3Int(
                        values[3] - values[0],
                        values[4] - values[1],
                        values[5] - values[2]));
            }

            public UnityEngine.Tilemaps.TileBase? GetTilemapTile(ulong tilemapHandle, UnityEngine.Vector3Int position)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return null;
                }

                IntPtr buffer = AcquireBuffer(runtime, sizeof(long));
                if (unitas_runtime_render_tilemap_get_tile(runtime, tilemapHandle, position.x, position.y, position.z, buffer) != 0)
                {
                    return null;
                }

                long raw = Marshal.ReadInt64(buffer);
                if (raw <= 0L)
                {
                    return null;
                }

                return _tiles.TryGetValue((ulong)raw, out UnityEngine.Tilemaps.TileBase? tile) ? tile : null;
            }

            public void SetTilemapTile(ulong tilemapHandle, UnityEngine.Vector3Int position, UnityEngine.Tilemaps.TileBase tile)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return;
                }

                ulong tileId = tile.TileId;
                _tiles[tileId] = tile;
                byte[] path = System.Text.Encoding.UTF8.GetBytes(ResolveSpritePath(tile));
                IntPtr buffer = AcquireBuffer(runtime, path.Length);
                Marshal.Copy(path, 0, buffer, path.Length);
                unitas_runtime_render_tilemap_set_tile(
                    runtime,
                    tilemapHandle,
                    position.x,
                    position.y,
                    position.z,
                    tileId,
                    (ulong)buffer,
                    (ulong)path.Length);
            }

            public void RemoveTilemapTile(ulong tilemapHandle, UnityEngine.Vector3Int position)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_tilemap_remove_tile(runtime, tilemapHandle, position.x, position.y, position.z);
            }

            public void ClearTilemapTiles(ulong tilemapHandle)
            {
                ulong runtime = EffectiveRuntime;
                if (runtime == 0UL || tilemapHandle == 0UL)
                {
                    return;
                }

                unitas_runtime_render_tilemap_clear_tiles(runtime, tilemapHandle);
            }

            private static string ResolveSpritePath(UnityEngine.Tilemaps.TileBase tile)
            {
                UnityEngine.Tilemaps.Tile? typed = tile as UnityEngine.Tilemaps.Tile;
                return typed != null ? typed.sprite : string.Empty;
            }

            private static IntPtr AcquireBuffer(ulong runtime, int size)
            {
                IntPtr buffer = RuntimeInterop.unitas_runtime_path_buffer(runtime, (ulong)Math.Max(size, 1));
                if (buffer == IntPtr.Zero)
                {
                    throw new InvalidOperationException("Failed to allocate path buffer in native runtime.");
                }

                return buffer;
            }
        }
    }
}
