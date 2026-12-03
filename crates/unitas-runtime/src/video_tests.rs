use super::*;

#[test]
fn presented_video_frame_updates_sprite_texture_without_temp_file()
-> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join("unitas_runtime_video_frames"));
    let entity = EntityId::new(7);
    let player_id = runtime.create_video_player(entity);
    let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
    {
        let player_arc = get_player_arc(player_id).ok_or("player missing")?;
        let mut player = player_arc
            .lock()
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
        player.decoded = Some(Arc::new(DecodedVideoClip {
            width: 2,
            height: 1,
            fps_num: 30,
            fps_den: 1,
            duration_micros: 66_666,
            frames_rgba: vec![rgba.clone()],
            audio: None,
        }));
    }
    assert!(runtime.play_video_player(player_id));
    let sprite = runtime
        .render
        .sprites
        .iter()
        .find(|sprite| sprite.entity == entity)
        .ok_or("sprite not created")?;
    let texture = sprite.texture.as_ref().ok_or("sprite has no texture")?;
    assert_eq!(texture.width, 2);
    assert_eq!(texture.height, 1);
    assert_eq!(texture.pixels, vec![[10, 20, 30], [40, 50, 60]]);
    assert_eq!(sprite.size, [0.02, 0.01]);
    assert!(
        !std::env::temp_dir()
            .join("unitas_runtime_video_frames")
            .exists()
    );
    Ok(())
}

#[test]
fn a_video_frame_updates_the_target_material_and_fabricates_no_sprite()
-> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    let owner = EntityId::new(7);
    let target = EntityId::new(11);
    let material = runtime.register_render_material([1.0, 1.0, 1.0, 1.0]);
    let _renderer = runtime.register_render_renderer(Some(target), None, Some(material));
    let player_id = runtime.create_video_player(owner);
    assert!(runtime.set_video_player_target_entity(player_id, target));
    let revision = runtime.material_revision(material);
    let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
    {
        let player_arc = get_player_arc(player_id).ok_or("player missing")?;
        let mut player = player_arc
            .lock()
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
        player.decoded = Some(Arc::new(DecodedVideoClip {
            width: 2,
            height: 1,
            fps_num: 30,
            fps_den: 1,
            duration_micros: 66_666,
            frames_rgba: vec![rgba.clone()],
            audio: None,
        }));
    }
    assert!(runtime.play_video_player(player_id));
    let material_state = runtime
        .render_material(material)
        .ok_or("material missing")?;
    let albedo = material_state.albedo.as_ref().ok_or("albedo missing")?;
    assert_eq!(albedo.width, 2);
    assert_eq!(albedo.height, 1);
    assert_eq!(albedo.pixels, vec![[10, 20, 30], [40, 50, 60]]);
    assert!(
        runtime.material_revision(material) > revision,
        "the written frame bumps the material revision"
    );
    assert!(
        runtime
            .render
            .sprites
            .iter()
            .all(|sprite| sprite.entity != target),
        "a renderer target takes no sprite"
    );
    Ok(())
}

#[test]
fn a_camera_far_plane_video_draws_an_overlay_sized_to_the_camera_frame()
-> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    let camera_entity = EntityId::new(3);
    runtime.register_render_camera(Some(camera_entity));
    let entity = EntityId::new(7);
    let player_id = runtime.create_video_player(entity);
    let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
    {
        let player_arc = get_player_arc(player_id).ok_or("player missing")?;
        let mut player = player_arc
            .lock()
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
        player.decoded = Some(Arc::new(DecodedVideoClip {
            width: 2,
            height: 1,
            fps_num: 30,
            fps_den: 1,
            duration_micros: 66_666,
            frames_rgba: vec![rgba.clone()],
            audio: None,
        }));
    }
    assert!(runtime.play_video_player(player_id));
    let overlay = runtime
        .video_camera_plane_overlay(player_id)
        .ok_or("the camera plane overlay is missing")?;
    assert_eq!(overlay.entity, entity);
    assert_eq!(overlay.camera, Some(camera_entity));
    assert_eq!(overlay.texture.width, 2);
    assert_eq!(overlay.texture.height, 1);
    assert_eq!(overlay.texture.pixels, vec![[10, 20, 30], [40, 50, 60]]);
    // The quad sits on the far plane of the camera and covers the camera
    // frame there.
    let [screen_width, screen_height] = runtime.ui_screen_size();
    let aspect = screen_width / screen_height;
    let expected_height = 2.0 * 1000.0 * (30.0f32.to_radians().tan());
    assert!(
        (overlay.distance - 1000.0).abs() < 1e-3,
        "the quad sits at the far plane, got {}",
        overlay.distance
    );
    assert!(
        (overlay.size[1] - expected_height).abs() < 1e-2,
        "the quad is as tall as the camera frame, got {}",
        overlay.size[1]
    );
    assert!(
        (overlay.size[0] - expected_height * aspect).abs() < 1e-2,
        "the quad is as wide as the camera frame, got {}",
        overlay.size[0]
    );
    assert!(
        runtime
            .render
            .sprites
            .iter()
            .any(|sprite| sprite.entity == entity),
        "the sprite fallback still draws the frame"
    );
    assert!(runtime.destroy_video_player(player_id));
    Ok(())
}

#[test]
fn a_camera_plane_overlay_stays_with_the_runtime_that_owns_the_player()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = Runtime::new()?;
    owner.register_render_camera(Some(EntityId::new(3)));
    let entity = EntityId::new(7);
    let player_id = owner.create_video_player(entity);
    let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
    {
        let player_arc = get_player_arc(player_id).ok_or("player missing")?;
        let mut player = player_arc
            .lock()
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
        player.decoded = Some(Arc::new(DecodedVideoClip {
            width: 2,
            height: 1,
            fps_num: 30,
            fps_den: 1,
            duration_micros: 66_666,
            frames_rgba: vec![rgba.clone()],
            audio: None,
        }));
    }
    assert!(owner.play_video_player(player_id));
    let other = Runtime::new()?;
    assert!(
        !other
            .video_camera_plane_overlays()
            .iter()
            .any(|overlay| overlay.entity == entity),
        "a runtime must not draw another runtime's camera plane overlay"
    );
    assert!(
        owner
            .video_camera_plane_overlays()
            .iter()
            .any(|overlay| overlay.entity == entity),
        "the runtime that owns the player draws its camera plane overlay"
    );
    assert!(owner.destroy_video_player(player_id));
    Ok(())
}

#[test]
fn a_camera_plane_overlay_belongs_to_the_runtime_that_owns_its_player()
-> Result<(), Box<dyn std::error::Error>> {
    let mut owner = Runtime::new()?;
    let stranger = Runtime::new()?;
    owner.register_render_camera(Some(EntityId::new(3)));
    let entity = EntityId::new(7);
    let player_id = owner.create_video_player(entity);
    let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
    {
        let player_arc = get_player_arc(player_id).ok_or("player missing")?;
        let mut player = player_arc
            .lock()
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
        player.decoded = Some(Arc::new(DecodedVideoClip {
            width: 2,
            height: 1,
            fps_num: 30,
            fps_den: 1,
            duration_micros: 66_666,
            frames_rgba: vec![rgba.clone()],
            audio: None,
        }));
    }
    assert!(owner.play_video_player(player_id));
    assert_eq!(
        owner.video_camera_plane_overlays().len(),
        1,
        "the runtime that owns the player stages its overlay"
    );
    assert!(
        stranger.video_camera_plane_overlays().is_empty(),
        "a runtime never stages another runtime's camera-plane overlay"
    );
    Ok(())
}

#[test]
fn a_material_override_video_keeps_the_albedo_and_takes_no_camera_plane_overlay()
-> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    runtime.register_render_camera(Some(EntityId::new(3)));
    let owner = EntityId::new(7);
    let target = EntityId::new(11);
    let material = runtime.register_render_material([1.0, 1.0, 1.0, 1.0]);
    let _renderer = runtime.register_render_renderer(Some(target), None, Some(material));
    let player_id = runtime.create_video_player(owner);
    assert!(runtime.set_video_player_target_entity(player_id, target));
    let rgba: Vec<u8> = vec![10, 20, 30, 255, 40, 50, 60, 255];
    {
        let player_arc = get_player_arc(player_id).ok_or("player missing")?;
        let mut player = player_arc
            .lock()
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::Other))?;
        player.decoded = Some(Arc::new(DecodedVideoClip {
            width: 2,
            height: 1,
            fps_num: 30,
            fps_den: 1,
            duration_micros: 66_666,
            frames_rgba: vec![rgba.clone()],
            audio: None,
        }));
    }
    assert!(runtime.play_video_player(player_id));
    let albedo = runtime
        .render_material(material)
        .ok_or("material missing")?
        .albedo
        .as_ref()
        .ok_or("albedo missing")?;
    assert_eq!(albedo.width, 2);
    assert_eq!(albedo.pixels, vec![[10, 20, 30], [40, 50, 60]]);
    assert!(
        runtime.video_camera_plane_overlay(player_id).is_none(),
        "a material override video takes no camera plane overlay"
    );
    Ok(())
}
