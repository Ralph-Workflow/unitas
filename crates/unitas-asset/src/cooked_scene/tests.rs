use super::*;
use crate::cooked_project::default_project;

fn empty_cooked_scene(name: &str) -> CookedScene {
    CookedScene {
        scene_name: name.to_string(),
        digest: 0,
        nodes: Vec::new(),
        scripts: Vec::new(),
        bodies: Vec::new(),
        colliders_2d: Vec::new(),
        effectors_2d: Vec::new(),
        rigidbodies_2d: Vec::new(),
        audio: Vec::new(),
        reverb_zones: Vec::new(),
        cameras: Vec::new(),
        mesh_renderers: Vec::new(),
        lights: Vec::new(),
        lights_2d: Vec::new(),
        environment: None,
        sprites: Vec::new(),
        particles: Vec::new(),
        trails: Vec::new(),
        animators: Vec::new(),
        nav_agents: Vec::new(),
        nav_obstacles: Vec::new(),
        nav_links: Vec::new(),
        nav_surfaces: Vec::new(),
        terrains: Vec::new(),
        canvases: Vec::new(),
        rect_transforms: Vec::new(),
        ui_elements: Vec::new(),
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        tilemaps: Vec::new(),
        volumes: Vec::new(),
        volume_profiles: Vec::new(),
        cloths: Vec::new(),
        entity_layers: BTreeMap::new(),
        project_settings: default_project(),
    }
}

#[test]
fn cooks_the_full_control_set() -> Result<(), Box<dyn std::error::Error>> {
    let root =
        std::env::temp_dir().join(format!("unitas_cooked_control_set_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene_path = root.join("Assets/Controls.unity");
    std::fs::write(&scene_path, CONTROL_SCENE)?;
    let cooked = cook_scene_file(&scene_path, None)?;
    let toggle = cooked
        .ui_elements
        .iter()
        .find_map(|element| match element {
            CookedUiElement::Toggle {
                is_on,
                interactable,
                enabled,
                graphic,
                group,
                ..
            } => Some((*is_on, *interactable, *enabled, *graphic, *group)),
            _ => None,
        })
        .ok_or("the cooked scene has no toggle")?;
    assert!(toggle.0);
    assert!(toggle.1);
    assert!(toggle.2);
    assert!(toggle.3.is_some());
    assert_eq!(toggle.4, None);
    let slider = cooked
        .ui_elements
        .iter()
        .find_map(|element| match element {
            CookedUiElement::Slider {
                value,
                min_value,
                max_value,
                whole_numbers,
                direction,
                fill_rect,
                handle_rect,
                ..
            } => Some((
                *value,
                *min_value,
                *max_value,
                *whole_numbers,
                *direction,
                *fill_rect,
                *handle_rect,
            )),
            _ => None,
        })
        .ok_or("the cooked scene has no slider")?;
    assert_eq!(slider.0, 0.25);
    assert_eq!(slider.1, 0.0);
    assert_eq!(slider.2, 1.0);
    assert!(!slider.3);
    assert_eq!(slider.4, 0);
    assert!(slider.5.is_some() && slider.6.is_some());
    let scroll = cooked
        .ui_elements
        .iter()
        .find_map(|element| match element {
            CookedUiElement::ScrollRect {
                content,
                viewport,
                horizontal,
                vertical,
                scroll_sensitivity,
                ..
            } => Some((
                *content,
                *viewport,
                *horizontal,
                *vertical,
                *scroll_sensitivity,
            )),
            _ => None,
        })
        .ok_or("the cooked scene has no scroll rect")?;
    assert!(scroll.0.is_some() && scroll.1.is_some());
    assert!(scroll.2);
    assert!(!scroll.3);
    assert_eq!(scroll.4, 20.0);
    let field = cooked
        .ui_elements
        .iter()
        .find_map(|element| match element {
            CookedUiElement::InputField {
                text,
                placeholder,
                character_limit,
                interactable,
                ..
            } => Some((
                text.clone(),
                placeholder.clone(),
                *character_limit,
                *interactable,
            )),
            _ => None,
        })
        .ok_or("the cooked scene has no input field")?;
    assert_eq!(field.0, "Ada");
    assert_eq!(field.1, "Name");
    assert_eq!(field.2, 12);
    assert!(field.3);
    let group = cooked
        .ui_elements
        .iter()
        .find_map(|element| match element {
            CookedUiElement::CanvasGroup {
                alpha,
                interactable,
                blocks_raycasts,
                ignore_parent_groups,
                ..
            } => Some((
                *alpha,
                *interactable,
                *blocks_raycasts,
                *ignore_parent_groups,
            )),
            _ => None,
        })
        .ok_or("the cooked scene has no canvas group")?;
    assert_eq!(group.0, 0.5);
    assert!(group.1);
    assert!(group.2);
    assert!(!group.3);
    let bytes = cooked.encode()?;
    let decoded = CookedScene::decode(&bytes)?;
    assert_eq!(decoded.ui_elements.len(), cooked.ui_elements.len());
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn a_v5_payload_that_holds_only_image_text_and_button_still_decodes(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!(
        "unitas_cooked_old_v5_payload_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene_path = root.join("Assets/Legacy.unity");
    std::fs::write(&scene_path, LEGACY_SCENE)?;
    let cooked = cook_scene_file(&scene_path, None)?;
    let body = serde_json::to_string(&cooked)?;
    assert!(
        !body.contains("\"Toggle\"")
            && !body.contains("\"Slider\"")
            && !body.contains("\"ScrollRect\"")
            && !body.contains("\"InputField\"")
            && !body.contains("\"CanvasGroup\""),
        "an old payload must not carry the new control variants"
    );
    let bytes = cooked.encode()?;
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into()?),
        COOKED_SCENE_VERSION,
        "the payload keeps the v5 envelope"
    );
    let decoded = CookedScene::decode(&bytes)?;
    assert_eq!(decoded.ui_elements.len(), 3);
    assert!(matches!(
        decoded.ui_elements[0],
        CookedUiElement::Image { .. }
    ));
    assert!(matches!(
        decoded.ui_elements[1],
        CookedUiElement::Text { .. }
    ));
    assert!(matches!(
        decoded.ui_elements[2],
        CookedUiElement::Button { .. }
    ));
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

const LEGACY_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Panel, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_SizeDelta: {x: 200, y: 100}}
--- !u!1 &3
GameObject: {m_Name: Face, m_Layer: 5}
--- !u!224 &4
RectTransform: {m_GameObject: {fileID: 3}, m_Father: {fileID: 2}, m_SizeDelta: {x: 200, y: 100}}
--- !u!114 &5
MonoBehaviour: {m_GameObject: {fileID: 3}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!1 &6
GameObject: {m_Name: Caption, m_Layer: 5}
--- !u!224 &7
RectTransform: {m_GameObject: {fileID: 6}, m_Father: {fileID: 2}, m_SizeDelta: {x: 200, y: 30}}
--- !u!114 &8
MonoBehaviour: {m_GameObject: {fileID: 6}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Play\", m_FontSize: 18, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!114 &9
MonoBehaviour: {m_GameObject: {fileID: 1}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 4e29b1a8efbd4b44bb3f3716e73f07ff, type: 3}, m_TargetGraphic: {fileID: 5}, m_Interactable: 1}
";

const CONTROL_SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject: {m_Name: Hud, m_Layer: 5}
--- !u!224 &2
RectTransform: {m_GameObject: {fileID: 1}, m_Father: {fileID: 0}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!223 &3
Canvas: {m_GameObject: {fileID: 1}, m_RenderMode: 0, m_SortingOrder: 0}
--- !u!1 &4
GameObject: {m_Name: SoundToggle, m_Layer: 5}
--- !u!224 &5
RectTransform: {m_GameObject: {fileID: 4}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -20}, m_SizeDelta: {x: 40, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &6
GameObject: {m_Name: CheckMark, m_Layer: 5}
--- !u!224 &7
RectTransform: {m_GameObject: {fileID: 6}, m_Father: {fileID: 5}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 20, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &8
MonoBehaviour: {m_GameObject: {fileID: 6}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 0, g: 1, b: 0, a: 1}}
--- !u!114 &9
MonoBehaviour: {m_GameObject: {fileID: 4}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 9085046f02f69544eb97fd06b6048fe2, type: 3}, m_IsOn: 1, m_Interactable: 1, m_Graphic: {fileID: 8}}
--- !u!1 &10
GameObject: {m_Name: VolumeSlider, m_Layer: 5}
--- !u!224 &11
RectTransform: {m_GameObject: {fileID: 10}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -80}, m_SizeDelta: {x: 200, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &12
GameObject: {m_Name: Fill, m_Layer: 5}
--- !u!224 &13
RectTransform: {m_GameObject: {fileID: 12}, m_Father: {fileID: 11}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 200, y: 0}, m_Pivot: {x: 0, y: 0.5}}
--- !u!114 &14
MonoBehaviour: {m_GameObject: {fileID: 12}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 0, g: 0, b: 1, a: 1}}
--- !u!1 &15
GameObject: {m_Name: Handle, m_Layer: 5}
--- !u!224 &16
RectTransform: {m_GameObject: {fileID: 15}, m_Father: {fileID: 11}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 20, y: 20}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &17
MonoBehaviour: {m_GameObject: {fileID: 15}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 1, b: 0, a: 1}}
--- !u!114 &18
MonoBehaviour: {m_GameObject: {fileID: 10}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 67db9e8f0e2ae9c40bc1e2b64352a6b4, type: 3}, m_Value: 0.25, m_MinValue: 0, m_MaxValue: 1, m_WholeNumbers: 0, m_Interactable: 1, m_Direction: 0, m_FillRect: {fileID: 13}, m_HandleRect: {fileID: 16}}
--- !u!1 &19
GameObject: {m_Name: LogView, m_Layer: 5}
--- !u!224 &20
RectTransform: {m_GameObject: {fileID: 19}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -120}, m_SizeDelta: {x: 300, y: 120}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &21
GameObject: {m_Name: Viewport, m_Layer: 5}
--- !u!224 &22
RectTransform: {m_GameObject: {fileID: 21}, m_Father: {fileID: 20}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 300, y: 120}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &23
GameObject: {m_Name: Content, m_Layer: 5}
--- !u!224 &24
RectTransform: {m_GameObject: {fileID: 23}, m_Father: {fileID: 22}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 0, y: 1}, m_SizeDelta: {x: 300, y: 400}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &25
MonoBehaviour: {m_GameObject: {fileID: 19}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 1aa08ab6e0800fa44ae55d278d1423e3, type: 3}, m_Content: {fileID: 24}, m_Viewport: {fileID: 22}, m_Horizontal: 1, m_Vertical: 0, m_ScrollSensitivity: 20}
--- !u!1 &26
GameObject: {m_Name: NameField, m_Layer: 5}
--- !u!224 &27
RectTransform: {m_GameObject: {fileID: 26}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_AnchoredPosition: {x: 20, y: -260}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &28
GameObject: {m_Name: FieldText, m_Layer: 5}
--- !u!224 &29
RectTransform: {m_GameObject: {fileID: 28}, m_Father: {fileID: 27}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &30
MonoBehaviour: {m_GameObject: {fileID: 28}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Ada\", m_FontSize: 16, m_Color: {r: 1, g: 1, b: 1, a: 1}}
--- !u!1 &31
GameObject: {m_Name: Placeholder, m_Layer: 5}
--- !u!224 &32
RectTransform: {m_GameObject: {fileID: 31}, m_Father: {fileID: 27}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 200, y: 24}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &33
MonoBehaviour: {m_GameObject: {fileID: 31}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}, m_Text: \"Name\", m_FontSize: 16, m_Color: {r: 0.6, g: 0.6, b: 0.6, a: 0.85}}
--- !u!114 &34
MonoBehaviour: {m_GameObject: {fileID: 26}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 2da0c512f12947e489f739169773d7ca, type: 3}, m_Text: {fileID: 30}, m_Placeholder: {fileID: 33}, m_CharacterLimit: 12, m_Interactable: 1}
--- !u!1 &35
GameObject: {m_Name: Dimmed, m_Layer: 5}
--- !u!224 &36
RectTransform: {m_GameObject: {fileID: 35}, m_Father: {fileID: 2}, m_AnchorMin: {x: 0, y: 0.5}, m_AnchorMax: {x: 0, y: 0.5}, m_SizeDelta: {x: 100, y: 40}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!1 &37
GameObject: {m_Name: DimmedImage, m_Layer: 5}
--- !u!224 &38
RectTransform: {m_GameObject: {fileID: 37}, m_Father: {fileID: 36}, m_AnchorMin: {x: 0, y: 0}, m_AnchorMax: {x: 1, y: 1}, m_SizeDelta: {x: 0, y: 0}, m_Pivot: {x: 0.5, y: 0.5}}
--- !u!114 &39
MonoBehaviour: {m_GameObject: {fileID: 37}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}, m_Color: {r: 1, g: 0, b: 1, a: 1}}
--- !u!114 &40
MonoBehaviour: {m_GameObject: {fileID: 35}, m_Enabled: 1, m_Script: {fileID: 11500000, guid: 0dc44c1031e13a943bb63640046fad76, type: 3}, m_Alpha: 0.5, m_Interactable: 1, m_BlocksRaycasts: 1, m_IgnoreParentGroups: 0}
";

#[test]
fn validate_rejects_cell_naming_tile_beyond_baked_tiles() {
    let mut scene = empty_cooked_scene("probe");
    scene.nodes.push(CookedNode {
        id: 1,
        name: "Root".to_string(),
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        parent: None,
    });
    scene.tilemaps.push(CookedTilemap {
        ordinal: 0,
        sorting_layer: 0,
        sorting_order: 0,
        tile_anchor: [0.5, 0.5],
        tiles: Vec::new(),
        cells: vec![CookedTileCell {
            position: [0, 0, 0],
            tile_index: 0,
        }],
    });
    let validated = scene.validate();
    assert!(
        validated.is_err(),
        "a cell naming tile 0 with zero tiles must fail validation"
    );
    if let Err(error) = validated {
        assert!(
            error
                .to_string()
                .contains("cell names tile 0 beyond 0 tiles"),
            "unexpected validation error: {error}"
        );
    }
}

#[test]
fn cooks_empty_tile_asset_array_without_invalid_cell_indices(
) -> Result<(), Box<dyn std::error::Error>> {
    const SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &600
GameObject:
  m_Name: InlineTilemapObj
--- !u!4 &601
Transform:
  m_GameObject: {fileID: 600}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
--- !u!1839735485 &602
Tilemap:
  m_GameObject: {fileID: 600}
  m_Tiles:
  - m_X: 0
    m_Y: 0
    m_Z: 0
    m_TileIndex: 0
  m_TileAssetArray: []
";
    let root = std::env::temp_dir().join(format!(
        "unitas_cooked_empty_tile_asset_array_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene_path = root.join("Assets/Inline.unity");
    std::fs::write(&scene_path, SCENE)?;

    let cooked = cook_scene_file(&scene_path, None)?;
    assert_eq!(cooked.tilemaps.len(), 1);
    let tilemap = &cooked.tilemaps[0];
    assert!(tilemap.tiles.is_empty());
    assert!(
        tilemap
            .cells
            .iter()
            .all(|cell| cell.tile_index < 0 || (cell.tile_index as usize) < tilemap.tiles.len()),
        "cook must not emit a cell index it did not bake: {:?}",
        tilemap.cells
    );
    assert!(
        tilemap.cells.is_empty(),
        "empty m_TileAssetArray leaves no resolvable tile; out-of-range cell 0 is dropped"
    );
    cooked.encode()?;
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn terrain_splat_tree_detail_payload_round_trips_on_v5() -> Result<(), String> {
    let terrain = CookedTerrain {
        entity: 7,
        enabled: true,
        heightmap_resolution: 2,
        size: [64.0, 16.0, 64.0],
        heights: vec![0.0, 0.25, 0.5, 1.0],
        diagnostics: Vec::new(),
        terrain_layers: vec![
            CookedTerrainLayer {
                name: String::from("Grass"),
                layer_guid: Some(String::from("layer-a")),
                diffuse_texture_guid: Some(String::from("diff-a")),
            },
            CookedTerrainLayer {
                name: String::from("Dirt"),
                layer_guid: Some(String::from("layer-b")),
                diffuse_texture_guid: None,
            },
            CookedTerrainLayer {
                name: String::from("Rock"),
                layer_guid: None,
                diffuse_texture_guid: Some(String::from("diff-c")),
            },
        ],
        tree_prototypes: vec![
            CookedTreePrototype {
                prefab_guid: Some(String::from("tree-oak")),
                bend_factor: 0.25,
                has_collider: None,
            },
            CookedTreePrototype {
                prefab_guid: Some(String::from("tree-fir")),
                bend_factor: 0.0,
                has_collider: None,
            },
        ],
        tree_instances: vec![
            CookedTreeInstance {
                prototype_index: 0,
                position: [0.25, 0.0, 0.75],
                width_scale: 1.0,
                height_scale: 1.2,
                rotation: 0.5,
                color: [1.0, 1.0, 1.0, 1.0],
            },
            CookedTreeInstance {
                prototype_index: 1,
                position: [0.8, 0.0, 0.2],
                width_scale: 1.5,
                height_scale: 2.0,
                rotation: 1.0,
                color: [0.9, 0.8, 0.7, 1.0],
            },
        ],
        detail_prototypes: vec![CookedDetailPrototype {
            prototype_guid: None,
            prototype_texture_guid: Some(String::from("grass-tex")),
            density: 0.8,
            min_width: 0.5,
            max_width: 1.5,
            min_height: 0.4,
            max_height: 1.2,
            noise_spread: 0.2,
            healthy_color: [0.2, 0.9, 0.1, 1.0],
            dry_color: [0.8, 0.7, 0.2, 1.0],
            render_mode: 2,
            use_prototype_mesh: false,
        }],
        detail_patches: vec![CookedDetailPatch {
            center: [8.0, 0.0, 8.0],
            extent: [8.0, 1.0, 8.0],
            layer_indices: vec![0, 0],
            number_of_objects: vec![3, 1],
        }],
    };
    let mut scene = empty_cooked_scene("terrain-roundtrip");
    scene.nodes.push(CookedNode {
        id: 7,
        name: String::from("Ground"),
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        parent: None,
    });
    scene.terrains.push(terrain.clone());
    scene.digest = scene_digest(&scene);
    let encoded = scene.encode().map_err(|err| err.to_string())?;
    assert_eq!(
        u32::from_le_bytes(
            TryInto::<[u8; 4]>::try_into(&encoded[4..8]).map_err(|err| err.to_string())?
        ),
        COOKED_SCENE_VERSION
    );
    assert_eq!(COOKED_SCENE_VERSION, 5);
    let decoded = CookedScene::decode(&encoded).map_err(|err| err.to_string())?;
    assert_eq!(decoded.terrains, scene.terrains);
    assert_eq!(decoded.terrains[0].terrain_layers.len(), 3);
    assert_eq!(decoded.terrains[0].tree_instances.len(), 2);
    assert_eq!(decoded.terrains[0].detail_patches.len(), 1);
    assert_eq!(
        decoded.terrains[0].detail_patches[0].number_of_objects,
        vec![3, 1]
    );
    Ok(())
}

#[test]
fn a_payload_cooked_before_the_2d_sections_existed_still_decodes(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene = empty_cooked_scene("legacy-2d-sections");
    let mut body = serde_json::to_value(&scene)?;
    let object = body
        .as_object_mut()
        .ok_or("the cooked body is not a JSON object")?;
    assert!(object.contains_key("colliders_2d"));
    assert!(object.contains_key("effectors_2d"));
    object.retain(|key, _| key != "colliders_2d" && key != "effectors_2d");
    assert!(!object.contains_key("colliders_2d"));
    assert!(!object.contains_key("effectors_2d"));
    let payload = serde_json::to_vec(&body)?;
    let mut bytes = Vec::with_capacity(HEADER_SIZE + payload.len());
    bytes.extend_from_slice(&COOKED_SCENE_MAGIC);
    bytes.extend_from_slice(&COOKED_SCENE_VERSION.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    let mut digest = [0u8; 32];
    digest[..8].copy_from_slice(&checksum_of(&payload).to_le_bytes());
    bytes.extend_from_slice(&digest);
    bytes.extend_from_slice(&payload);
    let decoded = CookedScene::decode(&bytes)?;
    assert_eq!(decoded.scene_name, "legacy-2d-sections");
    assert!(
        decoded.colliders_2d.is_empty(),
        "a payload without the 2D colliders section decodes with no colliders"
    );
    assert!(
        decoded.effectors_2d.is_empty(),
        "a payload without the 2D effectors section decodes with no effectors"
    );
    Ok(())
}

#[test]
fn a_camera_cooked_before_the_contract_existed_still_decodes(
) -> Result<(), Box<dyn std::error::Error>> {
    let camera: CookedCamera = serde_json::from_str(
        r#"{"entity":7,"orthographic":false,"orthographic_size":5.0,"field_of_view":60.0,"near_clip_plane":0.3,"far_clip_plane":1000.0,"background_color":[0.0,0.0,0.0]}"#,
    )?;
    assert_eq!(
        camera.depth, 0.0,
        "a camera without a depth decodes at depth zero"
    );
    assert_eq!(
        camera.viewport_rect,
        [0.0, 0.0, 1.0, 1.0],
        "a camera without a viewport rectangle decodes with the whole frame"
    );
    assert_eq!(
        camera.clear_flags, 1,
        "a camera without a clear mode decodes with the skybox"
    );
    assert_eq!(
        camera.culling_mask,
        u32::MAX,
        "a camera without a layer mask decodes with every layer"
    );
    Ok(())
}

#[test]
fn entity_layers_round_trip_preserves_nonzero_layers() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = "\
%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_ObjectHideFlags: 0
  m_Name: LayeredObj
  m_Layer: 8
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 100}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
";
    let root = std::env::temp_dir().join(format!("unitas_cooked_layers_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Assets"))?;
    let scene_path = root.join("Assets/LayerRoundTrip.unity");
    std::fs::write(&scene_path, yaml)?;
    let cooked = cook_scene_file(&scene_path, None)?;
    let _ = std::fs::remove_dir_all(&root);
    let node_id = cooked
        .nodes
        .iter()
        .find(|n| n.name == "LayeredObj")
        .map(|n| n.id)
        .ok_or("missing LayeredObj node")?;
    assert_eq!(cooked.entity_layers.get(&node_id), Some(&8));

    let bytes = cooked.encode()?;
    let decoded = CookedScene::decode(&bytes)?;
    assert_eq!(decoded.entity_layers, cooked.entity_layers);
    assert_eq!(decoded.entity_layers.get(&node_id), Some(&8));
    assert_eq!(decoded.digest, cooked.digest);
    Ok(())
}
