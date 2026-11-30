use std::collections::HashMap;
use std::path::Path;

use unitas_core::EntityId;
use unitas_runtime::{
    Runtime, test_read_path_buffer, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_object_create, unitas_runtime_path_buffer, unitas_runtime_sorting_group_clear,
    unitas_runtime_sorting_group_get_state, unitas_runtime_sorting_group_set,
};

const HIERARCHY_SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Main Camera
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: -2}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &102
Camera:
  m_GameObject: {fileID: 100}
  orthographic: 1
  orthographic size: 2
  field of view: 60
  near clip plane: 0.1
  far clip plane: 100
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
--- !u!1 &10
GameObject:
  m_Name: Outer
  m_Layer: 0
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: [{fileID: 21}, {fileID: 31}]
  m_Father: {fileID: 0}
--- !u!1 &20
GameObject:
  m_Name: Inner
  m_Layer: 0
--- !u!4 &21
Transform:
  m_GameObject: {fileID: 20}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: [{fileID: 41}]
  m_Father: {fileID: 11}
--- !u!1 &30
GameObject:
  m_Name: OuterSprite
  m_Layer: 0
--- !u!4 &31
Transform:
  m_GameObject: {fileID: 30}
  m_LocalPosition: {x: -1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &32
SpriteRenderer:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0, g: 0, b: 1, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 7
--- !u!1 &40
GameObject:
  m_Name: InnerSprite
  m_Layer: 0
--- !u!4 &41
Transform:
  m_GameObject: {fileID: 40}
  m_LocalPosition: {x: 1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 21}
--- !u!212 &42
SpriteRenderer:
  m_GameObject: {fileID: 40}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 1, g: 0, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 3
--- !u!1 &50
GameObject:
  m_Name: LooseSprite
  m_Layer: 0
--- !u!4 &51
Transform:
  m_GameObject: {fileID: 50}
  m_LocalPosition: {x: 0, y: 1, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!212 &52
SpriteRenderer:
  m_GameObject: {fileID: 50}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 1, g: 1, b: 1, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 1
";

const OVERLAP_SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Main Camera
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: -2}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &102
Camera:
  m_GameObject: {fileID: 100}
  orthographic: 1
  orthographic size: 2
  field of view: 60
  near clip plane: 0.1
  far clip plane: 100
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
--- !u!1 &10
GameObject:
  m_Name: GroupRoot
  m_Layer: 0
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: [{fileID: 21}]
  m_Father: {fileID: 0}
--- !u!1 &20
GameObject:
  m_Name: BackSprite
  m_Layer: 0
--- !u!4 &21
Transform:
  m_GameObject: {fileID: 20}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &22
SpriteRenderer:
  m_GameObject: {fileID: 20}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0, g: 1, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 0
--- !u!1 &30
GameObject:
  m_Name: FrontSprite
  m_Layer: 0
--- !u!4 &31
Transform:
  m_GameObject: {fileID: 30}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!212 &32
SpriteRenderer:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 1, g: 0, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 1
";

const GROUP_ORDER_SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Main Camera
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: -2}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &102
Camera:
  m_GameObject: {fileID: 100}
  orthographic: 1
  orthographic size: 2
  field of view: 60
  near clip plane: 0.1
  far clip plane: 100
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
--- !u!1 &10
GameObject:
  m_Name: GroupA
  m_Layer: 0
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: [{fileID: 21}, {fileID: 31}]
  m_Father: {fileID: 0}
--- !u!1 &20
GameObject:
  m_Name: AFirst
  m_Layer: 0
--- !u!4 &21
Transform:
  m_GameObject: {fileID: 20}
  m_LocalPosition: {x: -1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &22
SpriteRenderer:
  m_GameObject: {fileID: 20}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 1, g: 0, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 5
  m_SortingOrder: 10
--- !u!1 &60
GameObject:
  m_Name: Loose
  m_Layer: 0
--- !u!4 &61
Transform:
  m_GameObject: {fileID: 60}
  m_LocalPosition: {x: 0, y: 1, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!212 &62
SpriteRenderer:
  m_GameObject: {fileID: 60}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 1, g: 1, b: 1, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 5
  m_SortingOrder: 10
--- !u!1 &30
GameObject:
  m_Name: ASecond
  m_Layer: 0
--- !u!4 &31
Transform:
  m_GameObject: {fileID: 30}
  m_LocalPosition: {x: -1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &32
SpriteRenderer:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0, g: 1, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 5
  m_SortingOrder: 10
--- !u!1 &40
GameObject:
  m_Name: GroupB
  m_Layer: 0
--- !u!4 &41
Transform:
  m_GameObject: {fileID: 40}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: [{fileID: 51}]
  m_Father: {fileID: 0}
--- !u!1 &50
GameObject:
  m_Name: BFirst
  m_Layer: 0
--- !u!4 &51
Transform:
  m_GameObject: {fileID: 50}
  m_LocalPosition: {x: 1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 41}
--- !u!212 &52
SpriteRenderer:
  m_GameObject: {fileID: 50}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0, g: 0, b: 1, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 5
  m_SortingOrder: 10
";

const NESTED_GROUP_SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Main Camera
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: -2}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &102
Camera:
  m_GameObject: {fileID: 100}
  orthographic: 1
  orthographic size: 2
  field of view: 60
  near clip plane: 0.1
  far clip plane: 100
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
--- !u!1 &10
GameObject:
  m_Name: OuterGroup
  m_Layer: 0
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: [{fileID: 21}, {fileID: 31}, {fileID: 41}]
  m_Father: {fileID: 0}
--- !u!1 &20
GameObject:
  m_Name: OuterFirst
  m_Layer: 0
--- !u!4 &21
Transform:
  m_GameObject: {fileID: 20}
  m_LocalPosition: {x: -1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &22
SpriteRenderer:
  m_GameObject: {fileID: 20}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 1, g: 0, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 5
  m_SortingOrder: 10
--- !u!1 &30
GameObject:
  m_Name: InnerGroup
  m_Layer: 0
--- !u!4 &31
Transform:
  m_GameObject: {fileID: 30}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: [{fileID: 51}]
  m_Father: {fileID: 11}
--- !u!1 &40
GameObject:
  m_Name: InnerFirst
  m_Layer: 0
--- !u!4 &41
Transform:
  m_GameObject: {fileID: 40}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 31}
--- !u!212 &42
SpriteRenderer:
  m_GameObject: {fileID: 40}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0, g: 1, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 5
  m_SortingOrder: 10
--- !u!1 &50
GameObject:
  m_Name: OuterSecond
  m_Layer: 0
--- !u!4 &51
Transform:
  m_GameObject: {fileID: 50}
  m_LocalPosition: {x: -1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &52
SpriteRenderer:
  m_GameObject: {fileID: 50}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0, g: 0, b: 1, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 5
  m_SortingOrder: 10
";

const CHILD_ORDER_SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &100
GameObject:
  m_Name: Main Camera
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &101
Transform:
  m_GameObject: {fileID: 100}
  m_LocalPosition: {x: 0, y: 0, z: -2}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!20 &102
Camera:
  m_GameObject: {fileID: 100}
  orthographic: 1
  orthographic size: 2
  field of view: 60
  near clip plane: 0.1
  far clip plane: 100
  m_BackGroundColor: {r: 0, g: 0, b: 0, a: 1}
--- !u!1 &10
GameObject:
  m_Name: Group
  m_Layer: 0
--- !u!4 &11
Transform:
  m_GameObject: {fileID: 10}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: [{fileID: 21}, {fileID: 31}, {fileID: 41}]
  m_Father: {fileID: 0}
--- !u!1 &20
GameObject:
  m_Name: First
  m_Layer: 0
--- !u!4 &21
Transform:
  m_GameObject: {fileID: 20}
  m_LocalPosition: {x: -1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &22
SpriteRenderer:
  m_GameObject: {fileID: 20}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 1, g: 0, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 30
--- !u!1 &30
GameObject:
  m_Name: Second
  m_Layer: 0
--- !u!4 &31
Transform:
  m_GameObject: {fileID: 30}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &32
SpriteRenderer:
  m_GameObject: {fileID: 30}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0, g: 1, b: 0, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 10
--- !u!1 &40
GameObject:
  m_Name: Third
  m_Layer: 0
--- !u!4 &41
Transform:
  m_GameObject: {fileID: 40}
  m_LocalPosition: {x: 1, y: 0, z: 0}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 11}
--- !u!212 &42
SpriteRenderer:
  m_GameObject: {fileID: 40}
  m_Enabled: 1
  m_Sprite: {fileID: 21300000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 3}
  m_Color: {r: 0, g: 0, b: 1, a: 1}
  m_FlipX: 0
  m_FlipY: 0
  m_DrawMode: 0
  m_SortingLayerID: 0
  m_SortingOrder: 20
";

fn write_test_tga(path: &Path, width: u16, height: u16, rgb: [u8; 3]) -> std::io::Result<()> {
    let mut bytes = vec![0u8; 18 + width as usize * height as usize * 3];
    bytes[2] = 2;
    bytes[12..14].copy_from_slice(&width.to_le_bytes());
    bytes[14..16].copy_from_slice(&height.to_le_bytes());
    bytes[16] = 24;
    bytes[17] = 0x20;
    for chunk in bytes[18..].chunks_exact_mut(3) {
        chunk[0] = rgb[2];
        chunk[1] = rgb[1];
        chunk[2] = rgb[0];
    }
    std::fs::write(path, bytes)
}

fn load_scene_runtime(
    tag: &str,
    scene_yaml: &str,
) -> Result<(std::path::PathBuf, Runtime), Box<dyn std::error::Error>> {
    let dir =
        std::env::temp_dir().join(format!("unitas_sorting_group_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let texture = dir.join("sprite.tga");
    write_test_tga(&texture, 100, 100, [255, 255, 255])?;
    std::fs::write(
        texture.with_extension("tga.meta"),
        "fileFormatVersion: 2\nguid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n",
    )?;
    std::fs::write(dir.join("GroupScene.unity"), scene_yaml)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&dir.join("GroupScene.unity"))?;
    Ok((dir, runtime))
}

/// The sorting key of every drawn sprite, keyed by its tint color.
fn sorting_by_color(runtime: &Runtime) -> HashMap<[u8; 3], (i32, i32)> {
    runtime
        .sprite_instances()
        .iter()
        .map(|sprite| {
            (
                [
                    (sprite.color[0] * 255.0) as u8,
                    (sprite.color[1] * 255.0) as u8,
                    (sprite.color[2] * 255.0) as u8,
                ],
                (sprite.sorting_layer, sprite.sorting_order),
            )
        })
        .collect()
}

fn entity_of(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn std::error::Error>> {
    runtime
        .find_entity_by_name(name)
        .ok_or_else(|| format!("the scene must load the {name} entity").into())
}

/// The tint of a drawn sprite.
fn tint_of(sprite: &unitas_render::Sprite) -> [u8; 3] {
    [
        (sprite.color[0] * 255.0) as u8,
        (sprite.color[1] * 255.0) as u8,
        (sprite.color[2] * 255.0) as u8,
    ]
}

/// The tints of the drawn sprites, in the order they draw.
fn draw_order(runtime: &Runtime) -> Vec<[u8; 3]> {
    runtime.sprite_instances().iter().map(tint_of).collect()
}

/// The place of a tint in the draw order.
fn place_of(draw_order: &[[u8; 3]], tint: [u8; 3]) -> Result<usize, Box<dyn std::error::Error>> {
    draw_order
        .iter()
        .position(|drawn| *drawn == tint)
        .ok_or_else(|| format!("the sprite tinted {tint:?} must draw").into())
}

#[test]
fn sorting_group_overrides_the_sorting_of_the_sprites_under_it()
-> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut runtime) = load_scene_runtime("override", HIERARCHY_SCENE_YAML)?;
    let outer = entity_of(&runtime, "Outer")?;

    let initial = sorting_by_color(&runtime);
    assert_eq!(initial[&[0, 0, 255]], (0, 7));
    assert_eq!(initial[&[255, 0, 0]], (0, 3));
    assert_eq!(initial[&[255, 255, 255]], (0, 1));

    assert!(runtime.set_runtime_sorting_group(outer, 2, 9, true));
    let grouped = sorting_by_color(&runtime);
    assert_eq!(
        grouped[&[0, 0, 255]],
        (2, 9),
        "a sprite under the group draws at the group's layer and order"
    );
    assert_eq!(
        grouped[&[255, 0, 0]],
        (2, 9),
        "a sprite under a nested child of the group draws at the group's layer and order"
    );
    assert_eq!(
        grouped[&[255, 255, 255]],
        (0, 1),
        "a sprite outside the group keeps its own sorting"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn nested_sorting_groups_resolve_to_the_nearest_ancestor_group()
-> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut runtime) = load_scene_runtime("nested", HIERARCHY_SCENE_YAML)?;
    let outer = entity_of(&runtime, "Outer")?;
    let inner = entity_of(&runtime, "Inner")?;

    assert!(runtime.set_runtime_sorting_group(outer, 1, 1, true));
    assert!(runtime.set_runtime_sorting_group(inner, 2, 2, true));
    let grouped = sorting_by_color(&runtime);
    assert_eq!(
        grouped[&[255, 0, 0]],
        (2, 2),
        "the nearest ancestor group wins over the outer group"
    );
    assert_eq!(
        grouped[&[0, 0, 255]],
        (1, 1),
        "a sprite outside the inner group draws at the outer group"
    );
    assert_eq!(grouped[&[255, 255, 255]], (0, 1));

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn clearing_or_disabling_a_sorting_group_restores_the_sprite_sorting()
-> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut runtime) = load_scene_runtime("clear", HIERARCHY_SCENE_YAML)?;
    let outer = entity_of(&runtime, "Outer")?;

    assert!(runtime.set_runtime_sorting_group(outer, 2, 9, true));
    assert_eq!(sorting_by_color(&runtime)[&[255, 0, 0]], (2, 9));

    assert!(runtime.set_runtime_sorting_group(outer, 2, 9, false));
    let disabled = sorting_by_color(&runtime);
    assert_eq!(
        disabled[&[255, 0, 0]],
        (0, 3),
        "a disabled group stops overriding the sprite sorting"
    );

    assert!(runtime.set_runtime_sorting_group(outer, 2, 9, true));
    assert!(runtime.clear_runtime_sorting_group(outer));
    let cleared = sorting_by_color(&runtime);
    assert_eq!(cleared[&[255, 0, 0]], (0, 3));
    assert_eq!(cleared[&[0, 0, 255]], (0, 7));
    assert!(
        !runtime.clear_runtime_sorting_group(outer),
        "clearing a group that is not set reports the miss"
    );
    assert!(
        runtime.runtime_sorting_group_state(outer).is_none(),
        "the cleared group leaves no state behind"
    );
    assert_eq!(
        runtime.runtime_sorting_group_state(entity_of(&runtime, "Inner")?),
        None
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn reparenting_under_a_sorting_group_resorts_the_sprite() -> Result<(), Box<dyn std::error::Error>>
{
    let (dir, mut runtime) = load_scene_runtime("reparent", HIERARCHY_SCENE_YAML)?;
    let outer = entity_of(&runtime, "Outer")?;
    let loose = entity_of(&runtime, "LooseSprite")?;

    assert!(runtime.set_runtime_sorting_group(outer, 2, 9, true));
    assert_eq!(sorting_by_color(&runtime)[&[255, 255, 255]], (0, 1));

    runtime
        .scene_graph_mut()
        .ok_or("active scene graph missing")?
        .attach(loose, outer)?;
    assert_eq!(
        sorting_by_color(&runtime)[&[255, 255, 255]],
        (2, 9),
        "a sprite reparented under the group re-sorts from the next frame"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn changing_the_sorting_group_resorts_the_captured_frame() -> Result<(), Box<dyn std::error::Error>>
{
    let (dir, mut runtime) = load_scene_runtime("frame", OVERLAP_SCENE_YAML)?;
    let group_root = entity_of(&runtime, "GroupRoot")?;

    let front_frame = runtime.capture_scene_frame(64, 64)?;
    assert_eq!(
        front_frame.image.get_pixel(32, 32),
        [255, 0, 0, 255],
        "the sprite with the higher order draws in front before any group applies"
    );

    assert!(runtime.set_runtime_sorting_group(group_root, 0, 5, true));
    let grouped_frame = runtime.capture_scene_frame(64, 64)?;
    assert_eq!(
        grouped_frame.image.get_pixel(32, 32),
        [0, 255, 0, 255],
        "the group lifts the back sprite above the front sprite in the captured frame"
    );

    assert!(runtime.clear_runtime_sorting_group(group_root));
    let restored_frame = runtime.capture_scene_frame(64, 64)?;
    assert_eq!(
        restored_frame.image.get_pixel(32, 32),
        [255, 0, 0, 255],
        "clearing the group restores the original draw order in the captured frame"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn sorting_group_ffi_sets_reads_and_clears_the_group_state()
-> Result<(), Box<dyn std::error::Error>> {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);

    assert_eq!(
        unitas_runtime_sorting_group_set(handle, entity, 3, -4, 1),
        0
    );
    let buffer = unitas_runtime_path_buffer(handle, 12);
    assert_ne!(buffer, 0);
    assert_eq!(
        unitas_runtime_sorting_group_get_state(handle, entity, buffer as *mut f32),
        0
    );
    let mut bytes = [0u8; 12];
    test_read_path_buffer(handle, &mut bytes)?;
    let value = |index: usize| {
        i32::from_le_bytes([
            bytes[index * 4],
            bytes[index * 4 + 1],
            bytes[index * 4 + 2],
            bytes[index * 4 + 3],
        ])
    };
    assert_eq!(value(0), 3);
    assert_eq!(value(1), -4);
    assert_eq!(value(2), 1);

    assert_eq!(unitas_runtime_sorting_group_set(handle, 0, 3, -4, 1), -2);
    assert_eq!(unitas_runtime_sorting_group_clear(handle, 0), -2);
    assert_eq!(unitas_runtime_sorting_group_clear(handle, entity), 0);
    assert_eq!(
        unitas_runtime_sorting_group_get_state(handle, entity, buffer as *mut f32),
        -3,
        "a cleared group has no state to read"
    );
    assert_eq!(unitas_runtime_sorting_group_clear(handle, entity), -3);
    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}

#[test]
fn equal_key_groups_draw_their_sprites_as_one_block() -> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut runtime) = load_scene_runtime("equal_key", GROUP_ORDER_SCENE_YAML)?;
    let group_a = entity_of(&runtime, "GroupA")?;
    let group_b = entity_of(&runtime, "GroupB")?;

    assert!(runtime.set_runtime_sorting_group(group_a, 5, 10, true));
    assert!(runtime.set_runtime_sorting_group(group_b, 5, 10, true));

    let draw_order = draw_order(&runtime);
    assert_eq!(draw_order.len(), 4, "every sprite draws");
    let a_first = place_of(&draw_order, [255, 0, 0])?;
    let a_second = place_of(&draw_order, [0, 255, 0])?;
    let b_first = place_of(&draw_order, [0, 0, 255])?;
    let loose = place_of(&draw_order, [255, 255, 255])?;

    assert!(
        a_first < a_second,
        "the children of a group keep their scene order"
    );
    let mut first = a_first;
    let mut last = a_first;
    for place in [a_second, b_first] {
        first = first.min(place);
        last = last.max(place);
    }
    assert_eq!(
        last - first + 1,
        3,
        "the sprites of the two groups draw as one contiguous block"
    );
    assert!(
        loose < first || loose > last,
        "the outsider does not interleave between the grouped sprites"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn nested_groups_draw_as_separate_blocks() -> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut runtime) = load_scene_runtime("nested_blocks", NESTED_GROUP_SCENE_YAML)?;
    let outer = entity_of(&runtime, "OuterGroup")?;
    let inner = entity_of(&runtime, "InnerGroup")?;

    assert!(runtime.set_runtime_sorting_group(outer, 5, 10, true));
    assert!(runtime.set_runtime_sorting_group(inner, 5, 10, true));

    let draw_order = draw_order(&runtime);
    let outer_first = place_of(&draw_order, [255, 0, 0])?;
    let inner_first = place_of(&draw_order, [0, 255, 0])?;
    let outer_second = place_of(&draw_order, [0, 0, 255])?;
    let (first, last) = if outer_first < outer_second {
        (outer_first, outer_second)
    } else {
        (outer_second, outer_first)
    };
    assert_eq!(
        last - first + 1,
        2,
        "the children of the outer group draw as one contiguous block"
    );
    assert!(
        inner_first < first || inner_first > last,
        "the inner group draws as its own block, not inside the outer group's block"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn group_children_keep_their_scene_order() -> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut runtime) = load_scene_runtime("child_order", CHILD_ORDER_SCENE_YAML)?;
    let group = entity_of(&runtime, "Group")?;

    assert!(runtime.set_runtime_sorting_group(group, 7, 7, true));
    let draw_order = draw_order(&runtime);
    assert_eq!(
        draw_order,
        vec![[255, 0, 0], [0, 255, 0], [0, 0, 255]],
        "the children of a group draw in their scene order"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn ungrouped_sprites_keep_their_own_sorting_order() -> Result<(), Box<dyn std::error::Error>> {
    let (dir, runtime) = load_scene_runtime("ungrouped", CHILD_ORDER_SCENE_YAML)?;

    let draw_order = draw_order(&runtime);
    assert_eq!(
        draw_order,
        vec![[0, 255, 0], [0, 0, 255], [255, 0, 0]],
        "without a group the sprites draw by their own sorting order"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn changing_the_group_order_resorts_from_the_next_frame() -> Result<(), Box<dyn std::error::Error>>
{
    let (dir, mut runtime) = load_scene_runtime("mutation", OVERLAP_SCENE_YAML)?;
    let group_root = entity_of(&runtime, "GroupRoot")?;

    assert!(runtime.set_runtime_sorting_group(group_root, 0, 5, true));
    let raised = runtime.capture_scene_frame(64, 64)?;
    assert_eq!(
        raised.image.get_pixel(32, 32),
        [0, 255, 0, 255],
        "the raised group draws in front of the loose sprite"
    );

    assert!(runtime.set_runtime_sorting_group(group_root, 0, -5, true));
    let lowered = runtime.capture_scene_frame(64, 64)?;
    assert_eq!(
        lowered.image.get_pixel(32, 32),
        [255, 0, 0, 255],
        "the lowered group draws behind the loose sprite from the next frame"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn a_large_sorting_layer_id_round_trips_exactly() -> Result<(), Box<dyn std::error::Error>> {
    let (dir, mut runtime) = load_scene_runtime("large_layer", HIERARCHY_SCENE_YAML)?;
    let outer = entity_of(&runtime, "Outer")?;

    assert!(runtime.set_runtime_sorting_group(outer, 100_000_000, -7, true));
    assert_eq!(
        runtime.runtime_sorting_group_state(outer),
        Some([100_000_000, -7, 1]),
        "the group state carries the layer id exactly"
    );
    assert_eq!(
        sorting_by_color(&runtime)[&[0, 0, 255]],
        (100_000_000, -7),
        "the sprite under the group draws in the large layer"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn a_large_sorting_layer_id_round_trips_through_the_ffi() -> Result<(), Box<dyn std::error::Error>>
{
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0);

    assert_eq!(
        unitas_runtime_sorting_group_set(handle, entity, 2_147_483_000, 100_000_000, 1),
        0
    );
    let buffer = unitas_runtime_path_buffer(handle, 12);
    assert_ne!(buffer, 0);
    assert_eq!(
        unitas_runtime_sorting_group_get_state(handle, entity, buffer as *mut f32),
        0
    );
    let mut bytes = [0u8; 12];
    test_read_path_buffer(handle, &mut bytes)?;
    let value = |index: usize| {
        i32::from_le_bytes([
            bytes[index * 4],
            bytes[index * 4 + 1],
            bytes[index * 4 + 2],
            bytes[index * 4 + 3],
        ])
    };
    assert_eq!(value(0), 2_147_483_000);
    assert_eq!(value(1), 100_000_000);
    assert_eq!(value(2), 1);

    assert_eq!(unitas_runtime_destroy(handle), 0);
    Ok(())
}
