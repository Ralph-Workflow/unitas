using System.Runtime.InteropServices;

namespace Unitas.Bridge
{
    public static partial class RuntimeInterop
    {
        // BEGIN GENERATED: tools/emit_bindings.py ui-toolkit
        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_uitk_document_create(ulong runtime, ulong entityId, int sortingOrder);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_uitk_document_root(ulong runtime, ulong docId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_document_load_cooked_uxml(ulong runtime, ulong docId, ulong ptr, ulong len);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_document_add_cooked_uss(ulong runtime, ulong docId, ulong ptr, ulong len);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_uitk_element_create(ulong runtime, ulong docId, ulong parentId, uint kind, ulong namePtr, ulong nameLen);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong unitas_runtime_uitk_element_query(
            ulong runtime,
            ulong rootId,
            ulong nameOffset,
            ulong nameLen,
            ulong classOffset,
            ulong classLen,
            uint kindFilter);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_element_set_text(ulong runtime, ulong elemId, ulong ptr, ulong len);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_element_get_text(ulong runtime, ulong elemId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_element_set_style_f32(ulong runtime, ulong elemId, uint propId, float value);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_element_set_style_color(ulong runtime, ulong elemId, uint propId, float r, float g, float b, float a);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_element_add_class(ulong runtime, ulong elemId, ulong ptr, ulong len);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_element_layout_rect(ulong runtime, ulong elemId, ulong outPtr);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_dispatch_click(ulong runtime, float x, float y, ulong outPtr, uint maxIds);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        public static extern int unitas_runtime_uitk_take_clicked(ulong runtime, ulong outPtr, uint maxIds);
        // END GENERATED: tools/emit_bindings.py ui-toolkit
    }
}
