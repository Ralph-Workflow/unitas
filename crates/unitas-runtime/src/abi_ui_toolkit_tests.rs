use unitas_asset::ui_toolkit_import::{
    CookedStyleBlock, CookedStyleRule, CookedStyleSelector, CookedStyleSheet, CookedVisualNode,
    CookedVisualTreeAsset, VisualElementKind, encode_cooked_style_sheet, encode_cooked_visual_tree,
};

use crate::abi::{
    test_read_path_buffer, test_write_path_buffer, unitas_runtime_path_buffer,
    unitas_runtime_uitk_dispatch_click, unitas_runtime_uitk_document_add_cooked_uss,
    unitas_runtime_uitk_document_create, unitas_runtime_uitk_document_load_cooked_uxml,
    unitas_runtime_uitk_document_root, unitas_runtime_uitk_element_add_class,
    unitas_runtime_uitk_element_create, unitas_runtime_uitk_element_get_text,
    unitas_runtime_uitk_element_layout_rect, unitas_runtime_uitk_element_query,
    unitas_runtime_uitk_element_set_style_f32, unitas_runtime_uitk_element_set_text,
};
use crate::error::RuntimeError;

fn cooked_tree() -> CookedVisualTreeAsset {
    CookedVisualTreeAsset {
        nodes: vec![
            CookedVisualNode {
                id: 0,
                parent: None,
                kind: VisualElementKind::VisualElement,
                name: "root".to_string(),
                classes: vec!["panel".to_string()],
                text: None,
                inline_style: CookedStyleBlock::default(),
            },
            CookedVisualNode {
                id: 1,
                parent: Some(0),
                kind: VisualElementKind::Button,
                name: "ok".to_string(),
                classes: vec!["primary".to_string()],
                text: Some("Hello".to_string()),
                inline_style: CookedStyleBlock {
                    width: Some(80.0),
                    height: Some(30.0),
                    ..CookedStyleBlock::default()
                },
            },
        ],
    }
}

fn cooked_sheet() -> CookedStyleSheet {
    CookedStyleSheet {
        rules: vec![CookedStyleRule {
            selector: CookedStyleSelector::Class("primary".to_string()),
            specificity: 10,
            declarations: CookedStyleBlock {
                background_color: Some([1.0, 0.0, 0.0, 1.0]),
                ..CookedStyleBlock::default()
            },
        }],
    }
}

#[test]
fn the_cooked_document_answers_the_element_queries() -> Result<(), RuntimeError> {
    let handle = crate::unitas_runtime_new();
    assert_ne!(handle, 0);
    let document = unitas_runtime_uitk_document_create(handle, 7, 3);
    assert_ne!(document, 0);

    let bytes = encode_cooked_visual_tree(&cooked_tree());
    let base = unitas_runtime_path_buffer(handle, bytes.len() as u64);
    assert_ne!(base, 0);
    test_write_path_buffer(handle, &bytes)?;
    assert_eq!(
        unitas_runtime_uitk_document_load_cooked_uxml(
            handle,
            document,
            base as u64,
            bytes.len() as u64
        ),
        0
    );

    let root = unitas_runtime_uitk_document_root(handle, document);
    assert_ne!(root, 0);

    let base = unitas_runtime_path_buffer(handle, 32);
    assert_ne!(base, 0);
    test_write_path_buffer(handle, b"ok\0\0\0\0primary")?;

    let button =
        unitas_runtime_uitk_element_query(handle, root, base as u64, 2, base as u64 + 6, 7, 2);
    assert_ne!(button, 0);
    assert_ne!(button, root);
    assert_eq!(
        unitas_runtime_uitk_element_query(handle, root, base as u64, 2, base as u64 + 6, 7, 1),
        0
    );
    assert_eq!(
        unitas_runtime_uitk_element_query(handle, root, base as u64, 2, base as u64 + 6, 0, 4),
        button
    );

    test_write_path_buffer(handle, b"Bye")?;
    assert_eq!(
        unitas_runtime_uitk_element_set_text(handle, button, base as u64, 3),
        0
    );
    assert_eq!(unitas_runtime_uitk_element_get_text(handle, button), 3);
    let mut readback = [0u8; 8];
    test_read_path_buffer(handle, &mut readback)?;
    assert_eq!(&readback[..3], b"Bye");

    test_write_path_buffer(handle, b"danger")?;
    assert_eq!(
        unitas_runtime_uitk_element_add_class(handle, button, base as u64, 6),
        0
    );
    assert_eq!(
        unitas_runtime_uitk_element_query(handle, root, base as u64, 0, base as u64, 6, 4),
        button
    );

    assert_eq!(
        unitas_runtime_uitk_element_set_style_f32(handle, button, 0, 120.0),
        0
    );
    assert_eq!(
        unitas_runtime_uitk_element_set_style_f32(handle, button, 6, 1.0),
        -2
    );

    let mut rect = [0.0f32; 4];
    let pointer = rect.as_mut_ptr();
    assert_eq!(
        unitas_runtime_uitk_element_layout_rect(handle, button, pointer as u64),
        0
    );
    assert_eq!(rect[2], 120.0);
    assert_eq!(rect[3], 30.0);

    let mut ids = [0u64; 4];
    let pointer = ids.as_mut_ptr();
    assert_eq!(
        unitas_runtime_uitk_dispatch_click(handle, 10.0, 10.0, pointer as u64, 4),
        2
    );
    assert_eq!(ids[0], button);
    assert_eq!(ids[1], root);
    assert_eq!(
        unitas_runtime_uitk_dispatch_click(handle, 10.0, 10.0, pointer as u64, 1),
        1
    );
    assert_eq!(ids[0], button);

    assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn the_cooked_style_sheet_reaches_the_document() -> Result<(), RuntimeError> {
    let handle = crate::unitas_runtime_new();
    assert_ne!(handle, 0);
    let document = unitas_runtime_uitk_document_create(handle, 0, 0);
    assert_ne!(document, 0);

    let bytes = encode_cooked_style_sheet(&cooked_sheet());
    let base = unitas_runtime_path_buffer(handle, bytes.len() as u64);
    assert_ne!(base, 0);
    test_write_path_buffer(handle, &bytes)?;
    assert_eq!(
        unitas_runtime_uitk_document_add_cooked_uss(
            handle,
            document,
            base as u64,
            bytes.len() as u64
        ),
        0
    );

    assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn a_broken_cooked_payload_reports_an_error() -> Result<(), RuntimeError> {
    let handle = crate::unitas_runtime_new();
    assert_ne!(handle, 0);
    let document = unitas_runtime_uitk_document_create(handle, 0, 0);
    assert_ne!(document, 0);

    let base = unitas_runtime_path_buffer(handle, 16);
    assert_ne!(base, 0);
    test_write_path_buffer(handle, b"not-a-tree")?;
    assert_eq!(
        unitas_runtime_uitk_document_load_cooked_uxml(handle, document, base as u64, 10),
        -4
    );
    assert_eq!(
        unitas_runtime_uitk_document_add_cooked_uss(handle, document, base as u64, 10),
        -4
    );
    assert_eq!(
        unitas_runtime_uitk_document_load_cooked_uxml(handle, document, 0, 10),
        -2
    );

    assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn a_created_element_answers_the_element_queries() -> Result<(), RuntimeError> {
    let handle = crate::unitas_runtime_new();
    assert_ne!(handle, 0);
    let document = unitas_runtime_uitk_document_create(handle, 0, 0);
    assert_ne!(document, 0);

    let base = unitas_runtime_path_buffer(handle, 16);
    assert_ne!(base, 0);
    test_write_path_buffer(handle, b"root")?;
    let root = unitas_runtime_uitk_element_create(handle, document, 0, 0, base as u64, 4);
    assert_ne!(root, 0);
    assert_eq!(unitas_runtime_uitk_document_root(handle, document), root);

    test_write_path_buffer(handle, b"close")?;
    let label = unitas_runtime_uitk_element_create(handle, document, root, 1, base as u64, 5);
    assert_ne!(label, 0);

    assert_eq!(
        unitas_runtime_uitk_element_query(handle, root, base as u64, 5, base as u64, 0, 1),
        label
    );
    test_write_path_buffer(handle, b"root")?;
    assert_eq!(
        unitas_runtime_uitk_element_query(handle, root, base as u64, 4, base as u64, 0, 0),
        root
    );

    assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    Ok(())
}
