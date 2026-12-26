//! Independent proof that a pre-change v5 cooked scene payload still decodes.
//!
//! The fixture in this file is the byte payload the PRE-CHANGE v5 encoder
//! wrote for a scene whose UI holds Image, Text and Button records only. It
//! was produced by building the pre-change tree (`95e6a92^`) and running its
//! cooker and serializer; the header and the body are frozen literals here and
//! must never be regenerated from the current code, because a regenerated
//! fixture would only prove that the current encoder and the current decoder
//! agree with each other.
//!
//! The second proof is the negative one: the same payload carrying a version
//! other than 5 is still refused with the "recook the scene" error.

use unitas_asset::cooked_scene::{
    checksum_of, CookedMeshRenderer, CookedScene, CookedSceneError, CookedUiElement,
    COOKED_SCENE_MAGIC, COOKED_SCENE_VERSION,
};

/// The 48-byte envelope the pre-change v5 encoder wrote for the legacy scene:
/// the `UCSN` magic, version 5, the body length, and the FNV-1a body digest in
/// the first eight bytes of the 32-byte digest block. Frozen literal: the bytes
/// were copied from the pre-change run and are never recomputed here.
const LEGACY_V5_HEADER: [u8; 48] = [
    0x55, 0x43, 0x53, 0x4e, 0x05, 0x00, 0x00, 0x00, 0x93, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x97, 0xdf, 0xf1, 0x36, 0x7b, 0xcb, 0x4d, 0x37, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// The frozen body the pre-change v5 encoder serialized: the scene graph and the
/// Image / Text / Button UI records only. Never regenerate it from the current
/// encoder - a regenerated fixture would only prove that the current encoder and
/// the current decoder agree with each other.
const LEGACY_V5_BODY: &str = r#"{"scene_name":"Legacy","digest":10653379741635119686,"nodes":[{"id":0,"name":"Panel","translation":[0.0,0.0,0.0],"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0],"parent":null},{"id":1,"name":"Face","translation":[0.0,0.0,0.0],"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0],"parent":null},{"id":2,"name":"Caption","translation":[0.0,0.0,0.0],"rotation":[0.0,0.0,0.0,1.0],"scale":[1.0,1.0,1.0],"parent":null}],"scripts":[{"entity":1,"guid":"fe87c0e1cc204ed48ad3b37840f39efc","fields":{"m_Enabled":"1"}},{"entity":2,"guid":"5f7201a12d95ffc409449d95f23cf332","fields":{"m_Enabled":"1","m_FontSize":"18","m_Text":"Play"}},{"entity":0,"guid":"4e29b1a8efbd4b44bb3f3716e73f07ff","fields":{"m_Enabled":"1","m_Interactable":"1"}}],"bodies":[],"colliders_2d":[],"effectors_2d":[],"rigidbodies_2d":[],"audio":[],"cameras":[],"mesh_renderers":[],"lights":[],"environment":null,"sprites":[],"particles":[],"trails":[],"animators":[],"nav_agents":[],"nav_obstacles":[],"nav_links":[],"nav_surfaces":[],"terrains":[],"canvases":[],"rect_transforms":[{"entity":0,"parent":null,"anchor_min":[0.0,0.0],"anchor_max":[1.0,1.0],"anchored_position":[0.0,0.0],"size_delta":[200.0,100.0],"pivot":[0.5,0.5]},{"entity":1,"parent":0,"anchor_min":[0.0,0.0],"anchor_max":[1.0,1.0],"anchored_position":[0.0,0.0],"size_delta":[200.0,100.0],"pivot":[0.5,0.5]},{"entity":2,"parent":0,"anchor_min":[0.0,0.0],"anchor_max":[1.0,1.0],"anchored_position":[0.0,0.0],"size_delta":[200.0,30.0],"pivot":[0.5,0.5]}],"ui_elements":[{"Image":{"entity":1,"color":[1.0,1.0,1.0,1.0],"sprite":null,"enabled":true,"draw_mode":0,"sprite_border":[0.0,0.0,0.0,0.0]}},{"Text":{"entity":2,"text":"Play","color":[1.0,1.0,1.0,1.0],"font_size":18.0,"enabled":true,"best_fit":null,"rich_text":true}},{"Button":{"entity":0,"target_graphic":1,"interactable":true}}],"layout_groups":[],"content_size_fitters":[],"tilemaps":[],"project_settings":{"fixed_timestep":0.02,"gravity":[0.0,-9.81,0.0],"axes":[],"identity":{"company_name":null,"product_name":null,"bundle_version":null,"active_color_space":0},"physics":null,"physics_2d":null,"quality":{"current_quality":0,"levels":[],"per_platform_default_quality":[]},"graphics":null,"pipeline_assets":[]}}"#;

/// The frozen pre-change payload: two literals, concatenated.
fn legacy_v5_payload() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(LEGACY_V5_HEADER.len() + LEGACY_V5_BODY.len());
    bytes.extend_from_slice(&LEGACY_V5_HEADER);
    bytes.extend_from_slice(LEGACY_V5_BODY.as_bytes());
    bytes
}

/// The same frozen payload, carrying a version the player does not speak.
fn legacy_v5_payload_with_version(version: u32) -> Vec<u8> {
    let mut bytes = legacy_v5_payload();
    bytes[4..8].copy_from_slice(&version.to_le_bytes());
    bytes
}

#[test]
fn the_frozen_header_describes_the_frozen_body() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(&LEGACY_V5_HEADER[..4], &COOKED_SCENE_MAGIC);
    assert_eq!(
        u32::from_le_bytes(LEGACY_V5_HEADER[4..8].try_into()?),
        COOKED_SCENE_VERSION
    );
    let length = u64::from_le_bytes(LEGACY_V5_HEADER[8..16].try_into()?);
    assert_eq!(length as usize, LEGACY_V5_BODY.len());
    let digest = u64::from_le_bytes(LEGACY_V5_HEADER[16..24].try_into()?);
    assert_eq!(checksum_of(LEGACY_V5_BODY.as_bytes()), digest);
    assert!(LEGACY_V5_HEADER[24..].iter().all(|byte| *byte == 0));
    Ok(())
}

#[test]
fn the_frozen_body_carries_no_new_control_variant() {
    for variant in [
        "\"Toggle\"",
        "\"Slider\"",
        "\"ScrollRect\"",
        "\"InputField\"",
        "\"CanvasGroup\"",
    ] {
        assert!(
            !LEGACY_V5_BODY.contains(variant),
            "a pre-change payload cannot name {variant}"
        );
    }
}

#[test]
fn a_pre_change_v5_payload_still_decodes() -> Result<(), Box<dyn std::error::Error>> {
    let decoded = CookedScene::decode(&legacy_v5_payload())?;
    assert_eq!(decoded.scene_name, "Legacy");
    assert_eq!(decoded.ui_elements.len(), 3);

    let element = &decoded.ui_elements[0];
    let CookedUiElement::Image {
        entity,
        color,
        sprite,
        enabled,
        draw_mode,
        sprite_border,
    } = element
    else {
        return Err(format!("the first ui element is not an image: {element:?}").into());
    };
    let image = (
        *entity,
        *color,
        sprite.is_none(),
        *enabled,
        *draw_mode,
        *sprite_border,
    );
    assert_eq!(image.0, 1);
    assert_eq!(image.1, [1.0, 1.0, 1.0, 1.0]);
    assert!(image.2, "the legacy image carries no baked sprite");
    assert!(image.3);
    assert_eq!(image.4, 0);
    assert_eq!(image.5, [0.0, 0.0, 0.0, 0.0]);

    let element = &decoded.ui_elements[1];
    let CookedUiElement::Text {
        entity,
        text,
        color,
        font_size,
        enabled,
        best_fit,
        rich_text,
    } = element
    else {
        return Err(format!("the second ui element is not a text: {element:?}").into());
    };
    let text = (
        *entity,
        text.clone(),
        *color,
        *font_size,
        *enabled,
        best_fit.is_none(),
        *rich_text,
    );
    assert_eq!(text.0, 2);
    assert_eq!(text.1, "Play");
    assert_eq!(text.2, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(text.3, 18.0);
    assert!(text.4);
    assert!(text.5);
    assert!(text.6, "Unity legacy text honours rich text by default");

    let element = &decoded.ui_elements[2];
    let CookedUiElement::Button {
        entity,
        target_graphic,
        interactable,
    } = element
    else {
        return Err(format!("the third ui element is not a button: {element:?}").into());
    };
    let button = (*entity, *target_graphic, *interactable);
    assert_eq!(button.0, 0);
    assert_eq!(button.1, Some(1));
    assert!(button.2);

    Ok(())
}

#[test]
fn the_decoded_ui_elements_land_in_the_runtime_facing_structure(
) -> Result<(), Box<dyn std::error::Error>> {
    let decoded = CookedScene::decode(&legacy_v5_payload())?;
    let ids = decoded.entity_ids();
    // Every ui record names an entity the runtime builds a node for.
    for element in &decoded.ui_elements {
        let (CookedUiElement::Image { entity, .. }
        | CookedUiElement::Text { entity, .. }
        | CookedUiElement::Button { entity, .. }) = element
        else {
            return Err(format!("a pre-change payload holds a new variant: {element:?}").into());
        };
        let entity = *entity;
        assert!(
            ids.contains(&entity),
            "ui record names missing entity {entity}"
        );
    }
    // The button still points at the image it drives.
    let element = &decoded.ui_elements[0];
    let CookedUiElement::Image { entity, .. } = element else {
        return Err(format!("the first ui element is not an image: {element:?}").into());
    };
    let image_entity = *entity;
    let element = &decoded.ui_elements[2];
    let CookedUiElement::Button { target_graphic, .. } = element else {
        return Err(format!("the third ui element is not a button: {element:?}").into());
    };
    let target = *target_graphic;
    assert_eq!(target, Some(image_entity));
    Ok(())
}

#[test]
fn the_current_encoder_reproduces_the_frozen_bytes() -> Result<(), Box<dyn std::error::Error>> {
    // The frozen payload is in the canonical v5 layout: re-encoding the scene
    // the decoder read reproduces the very same bytes. This is a check on the
    // wire format, not the proof - the proof is the decode above.
    let decoded = CookedScene::decode(&legacy_v5_payload())?;
    let re_encoded = decoded.encode()?;
    assert_eq!(re_encoded, legacy_v5_payload());
    Ok(())
}

#[test]
fn an_older_payload_version_is_rejected_with_the_recook_error(
) -> Result<(), Box<dyn std::error::Error>> {
    let Err(error) = CookedScene::decode(&legacy_v5_payload_with_version(4)) else {
        return Err("a v4 payload must not decode".into());
    };
    assert!(
        matches!(error, CookedSceneError::UnsupportedVersion(4)),
        "expected the unsupported version error, got {error:?}"
    );
    let message = error.to_string();
    assert!(
        message.contains("version 4 is not supported"),
        "the error names the version: {message}"
    );
    assert!(
        message.contains("recook the scene"),
        "the error tells the player what to do: {message}"
    );
    Ok(())
}

#[test]
fn a_newer_payload_version_is_rejected_with_the_recook_error(
) -> Result<(), Box<dyn std::error::Error>> {
    let Err(error) = CookedScene::decode(&legacy_v5_payload_with_version(6)) else {
        return Err("a v6 payload must not decode".into());
    };
    assert!(
        matches!(error, CookedSceneError::UnsupportedVersion(6)),
        "expected the unsupported version error, got {error:?}"
    );
    assert!(
        error.to_string().contains("recook the scene"),
        "the error tells the player what to do: {error}"
    );
    Ok(())
}

#[test]
fn a_corrupted_legacy_payload_is_rejected_by_the_checksum() -> Result<(), Box<dyn std::error::Error>>
{
    let mut bytes = legacy_v5_payload();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    let Err(error) = CookedScene::decode(&bytes) else {
        return Err("a corrupted payload must not decode".into());
    };
    assert!(
        matches!(error, CookedSceneError::ChecksumMismatch { .. }),
        "expected the checksum error, got {error:?}"
    );
    Ok(())
}

const LEGACY_RENDERER_RECORD: &str = r#"{"entity":7,"mesh":{"Failed":{"diagnostic":"no mesh"}},"material":{"color":[1.0,1.0,1.0,1.0],"metallic":null,"smoothness":null,"emission_color":null,"albedo":null,"normal":null,"emission":null,"diagnostic":null},"enabled":true}"#;

#[test]
fn a_renderer_cooked_before_the_cast_shadows_flag_still_decodes(
) -> Result<(), Box<dyn std::error::Error>> {
    let renderer: CookedMeshRenderer = serde_json::from_str(LEGACY_RENDERER_RECORD)?;
    assert_eq!(
        renderer.cast_shadows, 1,
        "a renderer without a cast shadows flag decodes with shadows cast"
    );
    Ok(())
}
