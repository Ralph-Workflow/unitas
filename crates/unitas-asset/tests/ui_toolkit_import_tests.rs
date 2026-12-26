use std::error::Error;

use unitas_asset::ui_toolkit_import::{
    decode_cooked_style_sheet, decode_cooked_visual_tree, encode_cooked_style_sheet,
    encode_cooked_visual_tree, parse_uss, parse_uxml, Align, CookError, CookedStyleSelector,
    CookedVisualNode, CookedVisualTreeAsset, DisplayStyle, FlexDirection, Justify,
    VisualElementKind,
};

type TestResult = Result<(), Box<dyn Error>>;

const UXML_SOURCE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- generated -->
<ui:UXML xmlns:ui="UnityEngine.UIElements">
  <ui:VisualElement name="root" class="panel wide">
    <ui:Label text="Hello" />
    <ui:VisualElement name="row" style="flex-direction: row; width: 100px">
      <ui:Button>Click me</ui:Button>
    </ui:VisualElement>
  </ui:VisualElement>
</ui:UXML>
"#;

const USS_SOURCE: &str = "/* banner */\nVisualElement {\n  flex-direction: column;\n  background-color: #ff8800;\n}\n.panel, #main, Label {\n  padding: 4px 8px;\n  opacity: 0.5;\n}\n";

fn value<T: Copy>(option: Option<T>) -> Result<T, Box<dyn Error>> {
    match option {
        Some(inner) => Ok(inner),
        None => Err("expected a value".into()),
    }
}

fn node(asset: &CookedVisualTreeAsset, id: u32) -> Result<&CookedVisualNode, Box<dyn Error>> {
    match asset.nodes.iter().find(|candidate| candidate.id == id) {
        Some(found) => Ok(found),
        None => Err(format!("node {id} is missing").into()),
    }
}

fn expect_xml_error(source: &str) -> TestResult {
    match parse_uxml(source) {
        Err(CookError::MalformedXml { .. }) => Ok(()),
        Err(other) => Err(format!("expected a malformed xml error, got {other:?}").into()),
        Ok(_) => Err(format!("expected a malformed xml error for {source}").into()),
    }
}

fn expect_sheet_error(source: &str) -> TestResult {
    match parse_uss(source) {
        Err(CookError::MalformedStyleSheet { .. }) => Ok(()),
        Err(other) => Err(format!("expected a malformed uss error, got {other:?}").into()),
        Ok(_) => Err(format!("expected a malformed uss error for {source}").into()),
    }
}

fn expect_cooked_error<T>(result: Result<T, CookError>) -> TestResult {
    match result {
        Err(CookError::MalformedCooked { .. }) => Ok(()),
        Err(other) => Err(format!("expected a malformed cooked error, got {other:?}").into()),
        Ok(_) => Err("expected a malformed cooked error".into()),
    }
}

#[test]
fn uxml_hierarchy_is_cooked() -> TestResult {
    let asset = parse_uxml(UXML_SOURCE)?;
    assert_eq!(asset.nodes.len(), 4);

    let root = node(&asset, 0)?;
    assert_eq!(root.kind, VisualElementKind::VisualElement);
    assert_eq!(root.name, "root");
    assert_eq!(root.classes, vec!["panel".to_owned(), "wide".to_owned()]);
    assert_eq!(root.parent, None);
    assert_eq!(root.text, None);

    let label = node(&asset, 1)?;
    assert_eq!(label.kind, VisualElementKind::Label);
    assert_eq!(label.parent, Some(0));
    assert_eq!(label.classes, Vec::<String>::new());
    assert_eq!(label.text, Some("Hello".to_owned()));

    let row = node(&asset, 2)?;
    assert_eq!(row.kind, VisualElementKind::VisualElement);
    assert_eq!(row.name, "row");
    assert_eq!(row.parent, Some(0));
    assert_eq!(row.text, None);

    let button = node(&asset, 3)?;
    assert_eq!(button.kind, VisualElementKind::Button);
    assert_eq!(button.parent, Some(2));
    assert_eq!(button.text, Some("Click me".to_owned()));
    Ok(())
}

#[test]
fn uxml_inline_style_is_cooked() -> TestResult {
    let asset = parse_uxml(UXML_SOURCE)?;
    let row = node(&asset, 2)?;
    assert_eq!(value(row.inline_style.flex_direction)?, FlexDirection::Row);
    assert_eq!(value(row.inline_style.width)?, 100.0);
    assert_eq!(row.inline_style.height, None);
    let root = node(&asset, 0)?;
    assert_eq!(root.inline_style.display, None);
    assert_eq!(root.inline_style.margin, [None, None, None, None]);
    Ok(())
}

#[test]
fn uxml_element_kinds_are_mapped() -> TestResult {
    let source = "<ui:UXML><ui:VisualElement /><ui:TextElement /><ui:Label /><ui:Button /><ui:ScrollView /></ui:UXML>";
    let asset = parse_uxml(source)?;
    let kinds: Vec<VisualElementKind> = asset.nodes.iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        vec![
            VisualElementKind::VisualElement,
            VisualElementKind::Label,
            VisualElementKind::Label,
            VisualElementKind::Button,
            VisualElementKind::ScrollView,
        ]
    );
    Ok(())
}

#[test]
fn uxml_without_wrapper_and_ignored_attributes_are_cooked() -> TestResult {
    let source = "<VisualElement name=\"root\" picking-mode=\"Ignore\" class=\"only\"><Label text=\"x\" /></VisualElement>";
    let asset = parse_uxml(source)?;
    assert_eq!(asset.nodes.len(), 2);
    let root = node(&asset, 0)?;
    assert_eq!(root.name, "root");
    assert_eq!(root.classes, vec!["only".to_owned()]);
    assert_eq!(root.parent, None);
    let label = node(&asset, 1)?;
    assert_eq!(label.kind, VisualElementKind::Label);
    assert_eq!(label.parent, Some(0));
    assert_eq!(label.text, Some("x".to_owned()));
    Ok(())
}

#[test]
fn uxml_unknown_element_is_rejected() -> TestResult {
    match parse_uxml("<ui:UXML><ui:Slider /></ui:UXML>") {
        Err(CookError::UnknownElement { name }) => assert_eq!(name, "Slider"),
        Err(other) => {
            return Err(format!("expected an unknown element error, got {other:?}").into())
        }
        Ok(_) => return Err("expected an unknown element error".into()),
    }
    Ok(())
}

#[test]
fn malformed_uxml_is_rejected() -> TestResult {
    expect_xml_error("<ui:VisualElement name=\"a\">")?;
    expect_xml_error("<ui:VisualElement></ui:Label>")?;
    expect_xml_error("<ui:VisualElement")?;
    expect_xml_error("<ui:VisualElement name=a />")?;
    expect_xml_error("<ui:VisualElement style=\"width: 50%\" />")?;
    Ok(())
}

#[test]
fn uss_selectors_and_specificity_are_cooked() -> TestResult {
    let sheet = parse_uss(USS_SOURCE)?;
    assert_eq!(sheet.rules.len(), 4);

    assert_eq!(
        sheet.rules[0].selector,
        CookedStyleSelector::Type("VisualElement".to_owned())
    );
    assert_eq!(sheet.rules[0].specificity, 1);
    assert_eq!(
        value(sheet.rules[0].declarations.flex_direction)?,
        FlexDirection::Column
    );
    assert_eq!(
        value(sheet.rules[0].declarations.background_color)?,
        [1.0, 136.0 / 255.0, 0.0, 1.0]
    );

    assert_eq!(
        sheet.rules[1].selector,
        CookedStyleSelector::Class("panel".to_owned())
    );
    assert_eq!(sheet.rules[1].specificity, 10);
    assert_eq!(
        sheet.rules[1].declarations.padding,
        [Some(4.0), Some(8.0), Some(4.0), Some(8.0)]
    );
    assert_eq!(value(sheet.rules[1].declarations.opacity)?, 0.5);

    assert_eq!(
        sheet.rules[2].selector,
        CookedStyleSelector::Name("main".to_owned())
    );
    assert_eq!(sheet.rules[2].specificity, 100);

    assert_eq!(
        sheet.rules[3].selector,
        CookedStyleSelector::Type("Label".to_owned())
    );
    assert_eq!(sheet.rules[3].specificity, 1);
    Ok(())
}

#[test]
fn uss_colors_lengths_and_flex_are_cooked() -> TestResult {
    let source = "#a { color: rgba(255, 0, 0, 0.5); background-color: #0f0; border-color: black; }\n.b { width: 10; height: 20px; font-size: 12px; border-width: 2px; }\n.c { margin: 1px 2px 3px 4px; padding: 5px; display: none; justify-content: space-evenly; align-items: stretch; flex-grow: 2; overflow: hidden; }";
    let sheet = parse_uss(source)?;

    assert_eq!(
        value(sheet.rules[0].declarations.color)?,
        [1.0, 0.0, 0.0, 0.5]
    );
    assert_eq!(
        value(sheet.rules[0].declarations.background_color)?,
        [0.0, 1.0, 0.0, 1.0]
    );
    assert_eq!(
        value(sheet.rules[0].declarations.border_color)?,
        [0.0, 0.0, 0.0, 1.0]
    );

    assert_eq!(value(sheet.rules[1].declarations.width)?, 10.0);
    assert_eq!(value(sheet.rules[1].declarations.height)?, 20.0);
    assert_eq!(value(sheet.rules[1].declarations.font_size)?, 12.0);
    assert_eq!(value(sheet.rules[1].declarations.border_width)?, 2.0);

    assert_eq!(
        sheet.rules[2].declarations.margin,
        [Some(1.0), Some(2.0), Some(3.0), Some(4.0)]
    );
    assert_eq!(
        sheet.rules[2].declarations.padding,
        [Some(5.0), Some(5.0), Some(5.0), Some(5.0)]
    );
    assert_eq!(
        value(sheet.rules[2].declarations.display)?,
        DisplayStyle::None
    );
    assert_eq!(
        value(sheet.rules[2].declarations.justify_content)?,
        Justify::SpaceEvenly
    );
    assert_eq!(
        value(sheet.rules[2].declarations.align_items)?,
        Align::Stretch
    );
    assert_eq!(value(sheet.rules[2].declarations.flex_grow)?, 2.0);
    assert!(value(sheet.rules[2].declarations.overflow_hidden)?);
    Ok(())
}

#[test]
fn uss_unknown_property_is_ignored() -> TestResult {
    let sheet = parse_uss("VisualElement { -unity-font-style: bold; color: red; }")?;
    assert_eq!(
        value(sheet.rules[0].declarations.color)?,
        [1.0, 0.0, 0.0, 1.0]
    );
    Ok(())
}

#[test]
fn malformed_uss_is_rejected() -> TestResult {
    expect_sheet_error("VisualElement { flex-direction }")?;
    expect_sheet_error("VisualElement { flex-direction: sideways; }")?;
    expect_sheet_error("VisualElement { color: #gg0000; }")?;
    expect_sheet_error("VisualElement { width: 50%; }")?;
    expect_sheet_error("VisualElement { color: red;")?;
    expect_sheet_error("VisualElement { margin: 1px 2px 3px 4px 5px; }")?;
    Ok(())
}

#[test]
fn cooked_visual_tree_round_trips() -> TestResult {
    let asset = parse_uxml(UXML_SOURCE)?;
    let bytes = encode_cooked_visual_tree(&asset);
    assert_eq!(&bytes[..8], b"UITKVT01");
    let decoded = decode_cooked_visual_tree(&bytes)?;
    assert_eq!(decoded, asset);
    assert_eq!(encode_cooked_visual_tree(&decoded), bytes);
    Ok(())
}

#[test]
fn cooked_style_sheet_round_trips() -> TestResult {
    let sheet = parse_uss(USS_SOURCE)?;
    let bytes = encode_cooked_style_sheet(&sheet);
    assert_eq!(&bytes[..8], b"UITKSS01");
    let decoded = decode_cooked_style_sheet(&bytes)?;
    assert_eq!(decoded, sheet);
    assert_eq!(encode_cooked_style_sheet(&decoded), bytes);
    Ok(())
}

#[test]
fn cooked_style_block_round_trips_every_field() -> TestResult {
    let source = ".all { display: flex; flex-direction: column-reverse; justify-content: flex-start; align-items: flex-end; flex-grow: 1.5; width: 10; height: 20px; margin: 1px; padding: 2px 3px; background-color: #010203; color: #ffffff80; font-size: 14px; border-width: 3px; border-color: rgb(1, 2, 3); overflow: visible; opacity: 0.25; }";
    let sheet = parse_uss(source)?;
    let bytes = encode_cooked_style_sheet(&sheet);
    let decoded = decode_cooked_style_sheet(&bytes)?;
    assert_eq!(decoded, sheet);

    let declarations = &decoded.rules[0].declarations;
    assert_eq!(value(declarations.display)?, DisplayStyle::Flex);
    assert_eq!(
        value(declarations.flex_direction)?,
        FlexDirection::ColumnReverse
    );
    assert_eq!(value(declarations.justify_content)?, Justify::FlexStart);
    assert_eq!(value(declarations.align_items)?, Align::FlexEnd);
    assert_eq!(value(declarations.flex_grow)?, 1.5);
    assert_eq!(value(declarations.width)?, 10.0);
    assert_eq!(value(declarations.height)?, 20.0);
    assert_eq!(
        declarations.margin,
        [Some(1.0), Some(1.0), Some(1.0), Some(1.0)]
    );
    assert_eq!(
        declarations.padding,
        [Some(2.0), Some(3.0), Some(2.0), Some(3.0)]
    );
    assert_eq!(
        value(declarations.background_color)?,
        [1.0 / 255.0, 2.0 / 255.0, 3.0 / 255.0, 1.0]
    );
    assert_eq!(value(declarations.color)?, [1.0, 1.0, 1.0, 128.0 / 255.0]);
    assert_eq!(value(declarations.font_size)?, 14.0);
    assert_eq!(value(declarations.border_width)?, 3.0);
    assert_eq!(
        value(declarations.border_color)?,
        [1.0 / 255.0, 2.0 / 255.0, 3.0 / 255.0, 1.0]
    );
    assert!(!value(declarations.overflow_hidden)?);
    assert_eq!(value(declarations.opacity)?, 0.25);
    Ok(())
}

#[test]
fn cooked_bytes_reject_wrong_magic_and_truncation() -> TestResult {
    let sheet = parse_uss(USS_SOURCE)?;
    let bytes = encode_cooked_style_sheet(&sheet);
    expect_cooked_error(decode_cooked_visual_tree(&bytes))?;
    expect_cooked_error(decode_cooked_style_sheet(&bytes[..bytes.len() - 5]))?;
    expect_cooked_error(decode_cooked_style_sheet(&[]))?;
    expect_cooked_error(decode_cooked_visual_tree(b"NOTMAGIC"))?;
    Ok(())
}
