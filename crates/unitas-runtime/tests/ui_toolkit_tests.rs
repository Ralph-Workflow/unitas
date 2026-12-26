use unitas_render::glyphs::{HorizontalAlign, VerticalAlign};
use unitas_render::{CanvasUiItem, TextOverlayItem};

use unitas_runtime::ui_toolkit::{
    Align, DisplayStyle, ElementKind, FlexDirection, Justify, StyleBlock, StyleProperty, StyleRule,
    StyleSelector, StyleSheet, UiToolkitError, UiToolkitWorld, VisualTreeAsset, VisualTreeNode,
};

const VIEWPORT: [f32; 2] = [200.0, 100.0];

fn sheet(rules: Vec<StyleRule>) -> StyleSheet {
    StyleSheet { rules }
}

fn rule(selector: StyleSelector, specificity: u16, declarations: StyleBlock) -> StyleRule {
    StyleRule {
        selector,
        specificity,
        declarations,
    }
}

fn name_rule(name: &str, specificity: u16, declarations: StyleBlock) -> StyleRule {
    rule(
        StyleSelector::Name(name.to_string()),
        specificity,
        declarations,
    )
}

fn rect_colors(items: &[CanvasUiItem]) -> Vec<[f32; 4]> {
    items
        .iter()
        .filter_map(|item| match item {
            CanvasUiItem::Rect(rect) => Some(rect.color),
            CanvasUiItem::Text(_) => None,
        })
        .collect()
}

fn rect_rects(items: &[CanvasUiItem]) -> Vec<[f32; 4]> {
    items
        .iter()
        .filter_map(|item| match item {
            CanvasUiItem::Rect(rect) => Some(rect.rect),
            CanvasUiItem::Text(_) => None,
        })
        .collect()
}

fn item_clips(items: &[CanvasUiItem]) -> Vec<Option<[f32; 4]>> {
    items
        .iter()
        .map(|item| match item {
            CanvasUiItem::Rect(rect) => rect.clip_rect,
            CanvasUiItem::Text(text) => text.clip_rect,
        })
        .collect()
}

fn text_item(items: &[CanvasUiItem]) -> Option<TextOverlayItem> {
    items.iter().find_map(|item| match item {
        CanvasUiItem::Text(text) => Some(text.clone()),
        CanvasUiItem::Rect(_) => None,
    })
}

#[test]
fn row_flex_places_children_left_to_right() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    let second = world.create_element(doc, Some(root), ElementKind::VisualElement, "second");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Row),
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Width, 50.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Height, 20.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(second, StyleProperty::Width, 30.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(second, StyleProperty::Height, 10.0)
            .is_ok()
    );

    assert!(world.emit_canvas_ui_items(VIEWPORT).is_empty());
    assert_eq!(world.element_rect(first), Some([0.0, 0.0, 50.0, 20.0]));
    assert_eq!(world.element_rect(second), Some([50.0, 0.0, 30.0, 10.0]));
}

#[test]
fn column_flex_places_children_top_to_bottom() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    let second = world.create_element(doc, Some(root), ElementKind::VisualElement, "second");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Column),
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Width, 50.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Height, 20.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(second, StyleProperty::Width, 30.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(second, StyleProperty::Height, 10.0)
            .is_ok()
    );

    world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(world.element_rect(first), Some([0.0, 0.0, 50.0, 20.0]));
    assert_eq!(world.element_rect(second), Some([0.0, 20.0, 30.0, 10.0]));
}

#[test]
fn justify_content_center_centers_children_on_the_main_axis() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    let second = world.create_element(doc, Some(root), ElementKind::VisualElement, "second");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Row),
                justify_content: Some(Justify::Center),
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Width, 50.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(second, StyleProperty::Width, 50.0)
            .is_ok()
    );

    world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(world.element_rect(first), Some([50.0, 0.0, 50.0, 100.0]));
    assert_eq!(world.element_rect(second), Some([100.0, 0.0, 50.0, 100.0]));
}

#[test]
fn align_items_center_centers_children_on_the_cross_axis() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Row),
                align_items: Some(Align::Center),
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Width, 50.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Height, 20.0)
            .is_ok()
    );

    world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(world.element_rect(first), Some([0.0, 40.0, 50.0, 20.0]));
}

#[test]
fn align_items_stretch_fills_the_cross_axis() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Row),
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Width, 50.0)
            .is_ok()
    );

    world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(world.element_rect(first), Some([0.0, 0.0, 50.0, 100.0]));
}

#[test]
fn flex_grow_distributes_the_leftover_space() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    let second = world.create_element(doc, Some(root), ElementKind::VisualElement, "second");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Row),
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Width, 50.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::FlexGrow, 1.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(second, StyleProperty::Width, 50.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(second, StyleProperty::FlexGrow, 1.0)
            .is_ok()
    );

    world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(world.element_rect(first), Some([0.0, 0.0, 100.0, 100.0]));
    assert_eq!(world.element_rect(second), Some([100.0, 0.0, 100.0, 100.0]));
}

#[test]
fn padding_insets_the_content_box() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Column),
                padding: [Some(10.0), None, None, Some(20.0)],
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Width, 30.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Height, 40.0)
            .is_ok()
    );

    world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(world.element_rect(first), Some([20.0, 10.0, 30.0, 40.0]));
}

#[test]
fn margin_offsets_the_child() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "first",
            100,
            StyleBlock {
                margin: [Some(5.0), None, None, Some(10.0)],
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Width, 30.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(first, StyleProperty::Height, 40.0)
            .is_ok()
    );

    world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(world.element_rect(first), Some([10.0, 5.0, 30.0, 40.0]));
}

#[test]
fn display_none_elements_are_skipped() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let hidden = world.create_element(doc, Some(root), ElementKind::VisualElement, "hidden");
    let shown = world.create_element(doc, Some(root), ElementKind::VisualElement, "shown");
    world.add_style_sheet(
        doc,
        &sheet(vec![
            name_rule(
                "root",
                100,
                StyleBlock {
                    flex_direction: Some(FlexDirection::Row),
                    ..StyleBlock::default()
                },
            ),
            name_rule(
                "hidden",
                100,
                StyleBlock {
                    display: Some(DisplayStyle::None),
                    ..StyleBlock::default()
                },
            ),
        ]),
    );
    assert!(
        world
            .set_style_f32(hidden, StyleProperty::Width, 50.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(shown, StyleProperty::Width, 30.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_color(hidden, StyleProperty::BackgroundColor, [1.0, 0.0, 0.0, 1.0])
            .is_ok()
    );

    assert!(world.emit_canvas_ui_items(VIEWPORT).is_empty());
    assert_eq!(world.element_rect(hidden), None);
    assert_eq!(world.element_rect(shown), Some([0.0, 0.0, 30.0, 100.0]));
}

#[test]
fn specificity_prefers_name_over_class_over_type() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let card = world.create_element(doc, Some(root), ElementKind::VisualElement, "card");
    assert!(world.add_class(card, "panel").is_ok());
    world.add_style_sheet(
        doc,
        &sheet(vec![
            rule(
                StyleSelector::Type("VisualElement".to_string()),
                1,
                StyleBlock {
                    background_color: Some([1.0, 0.0, 0.0, 1.0]),
                    ..StyleBlock::default()
                },
            ),
            rule(
                StyleSelector::Class("panel".to_string()),
                10,
                StyleBlock {
                    background_color: Some([0.0, 1.0, 0.0, 1.0]),
                    ..StyleBlock::default()
                },
            ),
            rule(
                StyleSelector::Name("card".to_string()),
                100,
                StyleBlock {
                    background_color: Some([0.0, 0.0, 1.0, 1.0]),
                    ..StyleBlock::default()
                },
            ),
        ]),
    );

    let items = world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(
        rect_colors(&items),
        vec![[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]]
    );
}

#[test]
fn inline_style_wins_over_the_cascade() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let card = world.create_element(doc, Some(root), ElementKind::VisualElement, "card");
    assert!(world.add_class(card, "panel").is_ok());
    world.add_style_sheet(
        doc,
        &sheet(vec![
            rule(
                StyleSelector::Type("VisualElement".to_string()),
                1,
                StyleBlock {
                    background_color: Some([1.0, 0.0, 0.0, 1.0]),
                    ..StyleBlock::default()
                },
            ),
            rule(
                StyleSelector::Class("panel".to_string()),
                10,
                StyleBlock {
                    background_color: Some([0.0, 1.0, 0.0, 1.0]),
                    ..StyleBlock::default()
                },
            ),
            rule(
                StyleSelector::Name("card".to_string()),
                100,
                StyleBlock {
                    background_color: Some([0.0, 0.0, 1.0, 1.0]),
                    ..StyleBlock::default()
                },
            ),
        ]),
    );
    assert!(
        world
            .set_style_color(card, StyleProperty::BackgroundColor, [1.0, 1.0, 0.0, 1.0])
            .is_ok()
    );

    let items = world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(
        rect_colors(&items),
        vec![[1.0, 0.0, 0.0, 1.0], [1.0, 1.0, 0.0, 1.0]]
    );
}

#[test]
fn emit_produces_background_border_and_text_items() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let label = world.create_element(doc, Some(root), ElementKind::Label, "label");
    world.add_style_sheet(
        doc,
        &sheet(vec![
            name_rule(
                "root",
                100,
                StyleBlock {
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(Align::FlexStart),
                    ..StyleBlock::default()
                },
            ),
            name_rule(
                "label",
                100,
                StyleBlock {
                    font_size: Some(20.0),
                    color: Some([0.0, 0.0, 1.0, 1.0]),
                    ..StyleBlock::default()
                },
            ),
        ]),
    );
    assert!(world.set_text(label, "Hello").is_ok());
    assert!(
        world
            .set_style_color(root, StyleProperty::BackgroundColor, [1.0, 0.0, 0.0, 1.0])
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(root, StyleProperty::BorderWidth, 2.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_color(root, StyleProperty::BorderColor, [0.0, 1.0, 0.0, 1.0])
            .is_ok()
    );

    let items = world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(
        rect_rects(&items),
        vec![
            [0.0, 0.0, 200.0, 100.0],
            [0.0, 0.0, 200.0, 2.0],
            [198.0, 0.0, 2.0, 100.0],
            [0.0, 98.0, 200.0, 2.0],
            [0.0, 0.0, 2.0, 100.0],
        ]
    );
    assert_eq!(
        rect_colors(&items),
        vec![
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
        ]
    );
    assert_eq!(
        text_item(&items).map(|text| text.text),
        Some("Hello".to_string())
    );
    assert_eq!(text_item(&items).map(|text| text.size_px), Some(20.0));
    assert_eq!(
        text_item(&items).map(|text| text.color),
        Some([0.0, 0.0, 1.0, 1.0])
    );
    assert_eq!(
        text_item(&items).map(|text| text.rect),
        Some([0.0, 0.0, 50.0, 20.0])
    );
    assert_eq!(
        text_item(&items).map(|text| text.horizontal_align),
        Some(HorizontalAlign::Left)
    );
    assert_eq!(
        text_item(&items).map(|text| text.vertical_align),
        Some(VerticalAlign::Top)
    );
}

#[test]
fn opacity_scales_the_emitted_alpha() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    assert!(
        world
            .set_style_color(root, StyleProperty::BackgroundColor, [1.0, 0.0, 0.0, 1.0])
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(root, StyleProperty::Opacity, 0.5)
            .is_ok()
    );

    let items = world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(rect_colors(&items), vec![[1.0, 0.0, 0.0, 0.5]]);
}

#[test]
fn clip_rect_propagates_from_the_overflow_hidden_ancestor() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let label = world.create_element(doc, Some(root), ElementKind::Label, "label");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                overflow_hidden: Some(true),
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(world.set_text(label, "Hi").is_ok());
    assert!(
        world
            .set_style_color(root, StyleProperty::BackgroundColor, [1.0, 0.0, 0.0, 1.0])
            .is_ok()
    );

    let items = world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(
        item_clips(&items),
        vec![
            Some([0.0, 0.0, 200.0, 100.0]),
            Some([0.0, 0.0, 200.0, 100.0])
        ]
    );
}

#[test]
fn hit_test_returns_the_target_and_its_ancestors() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let button = world.create_element(doc, Some(root), ElementKind::Button, "button");
    let label = world.create_element(doc, Some(button), ElementKind::Label, "label");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Row),
                ..StyleBlock::default()
            },
        )]),
    );
    assert!(
        world
            .set_style_f32(button, StyleProperty::Width, 100.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(button, StyleProperty::Height, 50.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(label, StyleProperty::Width, 20.0)
            .is_ok()
    );
    assert!(
        world
            .set_style_f32(label, StyleProperty::Height, 20.0)
            .is_ok()
    );

    assert_eq!(
        world.dispatch_pointer_click(VIEWPORT, [5.0, 5.0]),
        vec![label, button, root]
    );
    assert_eq!(
        world.dispatch_pointer_click(VIEWPORT, [50.0, 25.0]),
        vec![button, root]
    );
    assert_eq!(
        world.dispatch_pointer_click(VIEWPORT, [150.0, 80.0]),
        vec![root]
    );
    assert!(
        world
            .dispatch_pointer_click(VIEWPORT, [250.0, 250.0])
            .is_empty()
    );
}

#[test]
fn hit_test_ignores_clipped_children() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let root = world.create_element(doc, None, ElementKind::VisualElement, "root");
    let first = world.create_element(doc, Some(root), ElementKind::VisualElement, "first");
    let second = world.create_element(doc, Some(root), ElementKind::VisualElement, "second");
    let third = world.create_element(doc, Some(root), ElementKind::VisualElement, "third");
    world.add_style_sheet(
        doc,
        &sheet(vec![name_rule(
            "root",
            100,
            StyleBlock {
                flex_direction: Some(FlexDirection::Row),
                overflow_hidden: Some(true),
                ..StyleBlock::default()
            },
        )]),
    );
    for child in [first, second, third] {
        assert!(
            world
                .set_style_f32(child, StyleProperty::Width, 100.0)
                .is_ok()
        );
    }

    assert_eq!(
        world.dispatch_pointer_click(VIEWPORT, [150.0, 10.0]),
        vec![second, root]
    );
    assert!(
        world
            .dispatch_pointer_click(VIEWPORT, [250.0, 10.0])
            .is_empty()
    );
}

#[test]
fn load_visual_tree_builds_the_hierarchy() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    let tree = VisualTreeAsset {
        nodes: vec![
            VisualTreeNode {
                id: 1,
                parent: None,
                kind: ElementKind::VisualElement,
                name: "root".to_string(),
                classes: Vec::new(),
                text: None,
                inline_style: StyleBlock::default(),
            },
            VisualTreeNode {
                id: 2,
                parent: Some(1),
                kind: ElementKind::Label,
                name: "label".to_string(),
                classes: Vec::new(),
                text: Some("Hi".to_string()),
                inline_style: StyleBlock::default(),
            },
        ],
    };
    assert!(world.load_visual_tree(doc, &tree).is_ok());

    let items = world.emit_canvas_ui_items(VIEWPORT);
    assert_eq!(
        text_item(&items).map(|text| text.text),
        Some("Hi".to_string())
    );
    assert!(world.element_for_node(doc, 2).is_some());
}

#[test]
fn operations_on_missing_handles_report_errors() {
    let mut world = UiToolkitWorld::new();
    let doc = world.create_document(1, 100, 0);
    assert_eq!(world.document_root(doc), None);
    assert_eq!(
        world.set_text(999, "Hi"),
        Err(UiToolkitError::MissingElement(999))
    );
    assert_eq!(
        world.add_class(999, "panel"),
        Err(UiToolkitError::MissingElement(999))
    );
    assert_eq!(
        world.set_style_f32(999, StyleProperty::Width, 10.0),
        Err(UiToolkitError::MissingElement(999))
    );
    assert_eq!(
        world.set_style_color(999, StyleProperty::Color, [1.0, 1.0, 1.0, 1.0]),
        Err(UiToolkitError::MissingElement(999))
    );
    assert_eq!(
        world.load_visual_tree(4242, &VisualTreeAsset::default()),
        Err(UiToolkitError::MissingDocument(4242))
    );
}
