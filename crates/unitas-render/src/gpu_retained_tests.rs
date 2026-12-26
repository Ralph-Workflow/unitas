use super::tests::{BACKGROUND, camera, light, model, renderer_or_skip, view};
use super::*;
use crate::mesh::cube;

#[test]
fn identical_sprite_frames_reuse_retained_run_buffers() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let texture = Arc::new(Image::new(2, 2));
    let make = |x: f32| Sprite {
        texture: Arc::clone(&texture),
        model: model(Vec3::new(x, 0.0, 0.0), 1.0),
        color: [1.0, 1.0, 1.0, 1.0],
        sorting_layer: 0,
        sorting_order: 0,
    };
    let sprites = vec![make(0.0), make(1.0), make(2.0)];
    renderer.set_sprites(sprites.clone());
    let first = renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    let after_first = renderer.sprite_run_upload_count();
    assert_eq!(after_first, 1, "one run uploaded on the first frame");
    for _ in 0..2 {
        renderer.set_sprites(sprites.clone());
        let again = renderer.render_offscreen(
            &[],
            &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
            view(),
            &light(),
            BACKGROUND,
            (64, 64),
        )?;
        assert_eq!(first, again, "identical frames must render identically");
    }
    assert_eq!(
        renderer.sprite_run_upload_count(),
        after_first,
        "unchanged frames must upload no new run geometry"
    );
    Ok(())
}

#[test]
fn changed_sprite_reuploads_only_its_own_run() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let texture = Arc::new(Image::new(2, 2));
    let make = |x: f32, color: [f32; 4]| Sprite {
        texture: Arc::clone(&texture),
        model: model(Vec3::new(x, 0.0, 0.0), 1.0),
        color,
        sorting_layer: 0,
        sorting_order: 0,
    };
    let red = [1.0, 0.0, 0.0, 1.0];
    let base = vec![make(0.0, red), make(1.0, red), make(2.0, red)];
    renderer.set_sprites(base.clone());
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(renderer.sprite_run_upload_count(), 1);

    // One color change inside the single run: the run key changes, so that
    // run alone re-uploads (delta 1).
    let mut changed = base.clone();
    changed[1].color = [0.0, 1.0, 0.0, 1.0];
    renderer.set_sprites(changed);
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        2,
        "the changed run re-uploads exactly once"
    );

    // Two separate runs (textures split), one sprite moves: only that run
    // re-uploads; the sibling run keeps its buffers.
    let a = Arc::new(Image::new(2, 2));
    let b = Arc::new(Image::new(2, 2));
    let split = vec![
        Sprite {
            texture: Arc::clone(&a),
            ..make(0.0, red)
        },
        Sprite {
            texture: Arc::clone(&a),
            ..make(1.0, red)
        },
        Sprite {
            texture: Arc::clone(&b),
            ..make(2.0, red)
        },
    ];
    renderer.set_sprites(split.clone());
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        4,
        "both split runs upload once"
    );
    let untouched = {
        let cache = lock(&renderer.cache);
        cache.sprite_runs.get(&sprite_run_key(&split[2..])).cloned()
    };
    let mut moved = split.clone();
    moved[1].model = model(Vec3::new(1.5, 0.0, 0.0), 1.0);
    renderer.set_sprites(moved);
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        5,
        "only the run containing the moved sprite re-uploads"
    );
    let retained = {
        let cache = lock(&renderer.cache);
        cache.sprite_runs.get(&sprite_run_key(&split[2..])).cloned()
    };
    assert_eq!(
        untouched.as_ref().map(|b| b.index_count),
        retained.as_ref().map(|b| b.index_count),
        "untouched run keeps its geometry"
    );
    assert!(
        untouched
            .zip(retained)
            .is_some_and(|(a, b)| a.vertices == b.vertices),
        "untouched run keeps the same GPU buffer"
    );
    Ok(())
}

#[test]
fn invalidating_the_resource_cache_uploads_retained_runs_again()
-> Result<(), Box<dyn std::error::Error>> {
    let renderer = match renderer_or_skip() {
        Some(renderer) => renderer,
        None => return Ok(()),
    };
    let texture = Arc::new(Image::new(2, 2));
    let make = |x: f32| Sprite {
        texture: Arc::clone(&texture),
        model: model(Vec3::new(x, 0.0, 0.0), 1.0),
        color: [1.0, 1.0, 1.0, 1.0],
        sorting_layer: 0,
        sorting_order: 0,
    };
    let sprites = vec![make(0.0), make(1.0)];
    renderer.set_sprites(sprites.clone());
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(renderer.sprite_run_upload_count(), 1);
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        1,
        "second frame reuses the retained run"
    );
    renderer.invalidate_resource_cache();
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(
        renderer.sprite_run_upload_count(),
        2,
        "invalidate clears retained runs so the next frame re-uploads"
    );
    assert!(
        !lock(&renderer.cache).sprite_runs.is_empty(),
        "the rendering frame re-inserts its runs after invalidation"
    );
    // A destroyed sprite frees its retained buffers on the next prepare.
    renderer.set_sprites(vec![make(0.0)]);
    renderer.render_offscreen(
        &[],
        &Camera::orthographic(4.0, 4.0, 0.1, 100.0),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    let retained = lock(&renderer.cache).sprite_runs.len();
    assert_eq!(retained, 1, "runs of destroyed sprites are dropped");
    Ok(())
}

fn retained_model(translation: f32) -> Mat4 {
    Mat4::from_cols_array([
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        translation,
        0.0,
        0.0,
        1.0,
    ])
}

fn retained_constants(slot: u32, translation: f32) -> [f32; retained::CONSTANT_FLOATS] {
    retained::object_constants(
        retained_model(translation),
        [1.0, 1.0, 1.0],
        1.0,
        slot + 1,
        FULL_UV_RECT,
    )
}

fn flush_pending(slots: &mut retained::RetainedSlots) {
    for range in slots.pending_ranges() {
        slots.clear_pending(range);
    }
}

#[test]
fn retained_slots_upload_every_object_range_for_the_initial_scene() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        assert!(slots.set_constants(slot as usize, &retained_constants(slot, slot as f32)));
    }
    let ranges = slots.pending_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].first, 0);
    assert_eq!(ranges[0].count, 3);
}

#[test]
fn retained_slots_upload_no_ranges_for_an_unchanged_scene() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    for slot in 0..3u32 {
        assert!(!slots.set_constants(slot as usize, &retained_constants(slot, slot as f32)));
    }
    assert!(slots.pending_ranges().is_empty());
}

#[test]
fn retained_slots_upload_one_aligned_range_for_a_single_change() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.set_constants(1, &retained_constants(1, 9.0)));
    let ranges = slots.pending_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].first, 1);
    assert_eq!(ranges[0].count, 1);
    let byte_offset = GLOBAL_SLOT + UNIFORM_SLOT * u64::from(ranges[0].first);
    assert_eq!(byte_offset % UNIFORM_SLOT, 0);
    assert_eq!(UNIFORM_SLOT * u64::from(ranges[0].count) % UNIFORM_SLOT, 0);
}

#[test]
fn retained_slots_clear_removed_slots_and_rewrite_reused_slots() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.remove_slot(1));
    let start = retained::SLOT_FLOATS;
    let staged = slots.staging();
    assert!(
        staged[start..start + retained::CONSTANT_FLOATS]
            .iter()
            .all(|value| *value == 0.0)
    );
    let ranges = slots.pending_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].first, 1);
    assert_eq!(ranges[0].count, 1);
    flush_pending(&mut slots);
    assert!(slots.set_constants(1, &retained_constants(1, 42.0)));
    let staged = slots.staging();
    assert_eq!(staged[start + 12], 42.0);
    assert_eq!(staged[start + 20], 2.0);
}

#[test]
fn retained_slots_repopulate_once_after_a_gpu_reset() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.pending_ranges().is_empty());
    slots.invalidate_gpu();
    let ranges = slots.pending_ranges();
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].first, 0);
    assert_eq!(ranges[0].count, 3);
    flush_pending(&mut slots);
    assert!(slots.pending_ranges().is_empty());
}

fn retained_slot_constants(slots: &retained::RetainedSlots, slot: usize) -> &[f32] {
    let start = slot * retained::SLOT_FLOATS;
    &slots.staging()[start..start + retained::CONSTANT_FLOATS]
}

#[test]
fn retained_initial_population_plans_one_aligned_write_per_live_slot() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        assert!(slots.set_constants(slot as usize, &retained_constants(slot, slot as f32)));
    }
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 0);
    assert_eq!(writes[0].range.count, 3);
    assert_eq!(writes[0].byte_offset, object_slot_byte_offset(0));
    assert_eq!(writes[0].byte_offset % UNIFORM_SLOT, 0);
    let bytes = UNIFORM_SLOT * u64::from(writes[0].range.count);
    assert_eq!(
        bytes,
        (writes[0].range.count as usize * retained::SLOT_FLOATS * 4) as u64
    );
    assert_eq!(bytes % UNIFORM_SLOT, 0);
    for slot in 0..3usize {
        assert_eq!(
            retained_slot_constants(&slots, slot),
            &retained_constants(slot as u32, slot as f32)[..]
        );
    }
}

#[test]
fn retained_settled_frame_plans_no_object_writes() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    for slot in 0..3u32 {
        assert!(!slots.set_constants(slot as usize, &retained_constants(slot, slot as f32)));
    }
    assert!(planned_object_writes(&slots).is_empty());
}

#[test]
fn retained_single_mutation_plans_exactly_one_aligned_write() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.set_constants(1, &retained_constants(1, 9.0)));
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 1);
    assert_eq!(writes[0].range.count, 1);
    assert_eq!(writes[0].byte_offset, object_slot_byte_offset(1));
    assert_eq!(writes[0].byte_offset % UNIFORM_SLOT, 0);
    assert_eq!(
        retained_slot_constants(&slots, 1),
        &retained_constants(1, 9.0)[..]
    );
}

#[test]
fn retained_removal_and_slot_reuse_plan_only_the_new_constants() {
    let mut slots = retained::RetainedSlots::new(4);
    for slot in 0..3u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    assert!(slots.remove_slot(1));
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 1);
    assert_eq!(writes[0].range.count, 1);
    assert!(
        retained_slot_constants(&slots, 1)
            .iter()
            .all(|value| *value == 0.0)
    );
    flush_pending(&mut slots);
    let reused =
        retained::object_constants(retained_model(42.0), [1.0, 1.0, 1.0], 1.0, 99, FULL_UV_RECT);
    assert!(slots.set_constants(1, &reused));
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 1);
    assert_eq!(writes[0].range.count, 1);
    assert_eq!(retained_slot_constants(&slots, 1), &reused[..]);
    assert_eq!(retained_slot_constants(&slots, 1)[20], 99.0);
}

#[test]
fn retained_capacity_growth_preserves_slot_offsets_and_repopulates_once() {
    let mut slots = retained::RetainedSlots::new(2);
    for slot in 0..2u32 {
        slots.set_constants(slot as usize, &retained_constants(slot, slot as f32));
    }
    flush_pending(&mut slots);
    let staged: Vec<f32> = slots.staging()[..2 * retained::SLOT_FLOATS].to_vec();
    slots.grow(64);
    assert_eq!(slots.staging()[..staged.len()], staged[..]);
    let writes = planned_object_writes(&slots);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].range.first, 0);
    assert_eq!(writes[0].range.count, 2);
    for slot in 0..2usize {
        assert_eq!(
            object_slot_byte_offset(slot),
            GLOBAL_SLOT + UNIFORM_SLOT * slot as u64
        );
        assert_eq!(object_slot_byte_offset(slot) % UNIFORM_SLOT, 0);
        assert_eq!(
            object_slot_byte_offset(slot) - GLOBAL_SLOT,
            (slot * retained::SLOT_FLOATS * 4) as u64
        );
    }
}

#[test]
fn retained_draw_items_keep_their_slot_and_object_id() {
    let mesh = cube(1.0);
    let material = &crate::model::DEFAULT_MATERIAL;
    let draws = [RetainedDraw {
        slot: 3,
        object_id: 42,
        instance: GpuMaterialInstance {
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
            mesh: &mesh,
            attributes: None,
            model: retained_model(1.0),
            color: [0.5, 0.25, 0.75, 1.0],
            material,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
    }];
    let items = retained_draw_items(&draws);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].slot, 3);
    assert_eq!(items[0].object_id, 42);
    assert_eq!(items[0].alpha, effective_alpha(material));
    assert_eq!(items[0].instance.model, retained_model(1.0));
    assert_eq!(items[0].instance.color, [0.5, 0.25, 0.75]);
}

#[test]
fn renderer_retained_updates_report_queue_facing_upload_counts()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(renderer) = renderer_or_skip() else {
        return Ok(());
    };
    let updates = vec![
        RetainedObjectUpdate {
            slot: 0,
            object_id: 1,
            model: retained_model(0.0),
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
        },
        RetainedObjectUpdate {
            slot: 1,
            object_id: 2,
            model: retained_model(1.0),
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
        },
        RetainedObjectUpdate {
            slot: 2,
            object_id: 3,
            model: retained_model(2.0),
            color: [1.0, 1.0, 1.0],
            alpha: 1.0,
        },
    ];
    let first = renderer.update_retained_objects(&updates, &[])?;
    assert_eq!(first.ranges, 1);
    assert_eq!(first.slots, 3);
    let second = renderer.update_retained_objects(&updates, &[])?;
    assert_eq!(second.ranges, 0);
    assert_eq!(second.slots, 0);
    let mut changed = updates.clone();
    changed[1].model = retained_model(5.0);
    let third = renderer.update_retained_objects(&changed, &[])?;
    assert_eq!(third.ranges, 1);
    assert_eq!(third.slots, 1);
    let removed = renderer.update_retained_objects(&[], &[1])?;
    assert_eq!(removed.ranges, 1);
    assert_eq!(removed.slots, 1);
    Ok(())
}

#[test]
fn renderer_legacy_frames_upload_only_dirty_object_ranges() -> Result<(), Box<dyn std::error::Error>>
{
    let Some(renderer) = renderer_or_skip() else {
        return Ok(());
    };
    let mesh = cube(0.5);
    let instances = [
        GpuInstance {
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
            mesh: &mesh,
            model: retained_model(0.0),
            color: [1.0, 1.0, 1.0],
            lit: false,
        },
        GpuInstance {
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
            mesh: &mesh,
            model: retained_model(2.0),
            color: [1.0, 1.0, 1.0],
            lit: false,
        },
    ];
    let baseline = renderer.object_upload_count();
    let baseline_slots = renderer.object_upload_slot_count();
    renderer.render_offscreen_with(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(renderer.object_upload_count() - baseline, 1);
    assert_eq!(renderer.object_upload_slot_count() - baseline_slots, 2);
    let baseline = renderer.object_upload_count();
    renderer.render_offscreen_with(
        &instances,
        &camera(),
        view(),
        &light(),
        BACKGROUND,
        (64, 64),
    )?;
    assert_eq!(renderer.object_upload_count() - baseline, 0);
    let mut moved = instances.to_vec();
    moved[1].model = retained_model(3.0);
    let baseline = renderer.object_upload_count();
    let baseline_slots = renderer.object_upload_slot_count();
    renderer.render_offscreen_with(&moved, &camera(), view(), &light(), BACKGROUND, (64, 64))?;
    assert_eq!(renderer.object_upload_count() - baseline, 1);
    assert_eq!(renderer.object_upload_slot_count() - baseline_slots, 1);
    Ok(())
}
