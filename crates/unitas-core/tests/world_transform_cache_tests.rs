use std::error::Error;

use unitas_core::{compose_world, EntityId, SceneGraph, Transform};

type TestResult = Result<(), Box<dyn Error>>;

// Brute-force reference: recomposes the ancestor chain from local transforms on
// every call, mirroring the pre-cache semantics. Rotations in these tests are
// all unit quaternions, so no normalization path is exercised here (that path
// is covered by the existing core tests).
fn brute_force_world(graph: &SceneGraph, id: EntityId) -> Option<Transform> {
    let mut chain = Vec::new();
    let mut current = id;
    loop {
        chain.push(current);
        match graph.parent(current) {
            Some(parent) => current = parent,
            None => break,
        }
        if chain.len() > graph.len() + 1 {
            return None;
        }
    }
    let mut world: Option<Transform> = None;
    for &entity in chain.iter().rev() {
        let local = graph.transform(entity)?;
        world = Some(match world {
            None => Transform {
                translation: local.translation,
                rotation: local.rotation,
                scale: local.scale,
                parent: None,
                children: Vec::new(),
            },
            Some(parent_world) => compose_world(&parent_world, local),
        });
    }
    world
}

fn set_transform(
    graph: &mut SceneGraph,
    id: EntityId,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
) -> TestResult {
    let transform = graph
        .transform_mut(id)
        .ok_or_else(|| format!("entity {id:?} must exist"))?;
    transform.translation = translation;
    transform.rotation = rotation;
    transform.scale = scale;
    Ok(())
}

// A quarter turn about Z: unit quaternion.
const QUARTER_TURN_Z: [f32; 4] = [0.0, 0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2];
const FRAC_1_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn assert_worlds_match(graph: &SceneGraph, ids: &[EntityId]) -> TestResult {
    for &id in ids {
        if !graph.contains(id) {
            assert!(graph.world_transform(id).is_none());
            continue;
        }
        let expected = brute_force_world(graph, id)
            .ok_or_else(|| format!("brute force must resolve live id {id:?}"))?;
        let actual = graph
            .world_transform(id)
            .ok_or_else(|| format!("cache read must resolve live id {id:?}"))?;
        assert_eq!(
            actual.translation, expected.translation,
            "translation mismatch for {id:?}"
        );
        assert_eq!(
            actual.rotation, expected.rotation,
            "rotation mismatch for {id:?}"
        );
        assert_eq!(actual.scale, expected.scale, "scale mismatch for {id:?}");
        assert!(actual.parent.is_none() && actual.children.is_empty());
    }
    Ok(())
}

#[test]
fn cache_matches_brute_force_after_every_mutation_kind() -> TestResult {
    let mut graph = SceneGraph::new();
    let root = graph.add_entity("root");
    let a = graph.add_entity("a");
    let b = graph.add_entity("b");
    let c = graph.add_entity("c");
    let other = graph.add_entity("other");
    graph.attach(a, root)?;
    graph.attach(b, a)?;
    graph.attach(c, root)?;
    set_transform(
        &mut graph,
        root,
        [1.0, 2.0, 3.0],
        QUARTER_TURN_Z,
        [1.5, 1.0, 1.0],
    )?;
    set_transform(&mut graph, a, [0.5, -1.0, 2.0], IDENTITY, [1.0, 2.0, 1.0])?;
    set_transform(
        &mut graph,
        b,
        [2.0, 0.0, -1.0],
        QUARTER_TURN_Z,
        [1.0, 1.0, 1.0],
    )?;
    set_transform(&mut graph, c, [-3.0, 1.0, 0.0], IDENTITY, [2.0, 1.0, 1.0])?;
    set_transform(
        &mut graph,
        other,
        [10.0, 0.0, 0.0],
        IDENTITY,
        [1.0, 1.0, 1.0],
    )?;
    let mut live = vec![root, a, b, c, other];

    // Initial state: every node starts dirty.
    assert_eq!(graph.recompute_dirty_transforms(), live.len());
    assert_worlds_match(&graph, &live)?;

    // transform_mut on one node invalidates only its subtree (a, b).
    set_transform(&mut graph, a, [0.0, 4.0, 0.5], IDENTITY, [1.0, 1.0, 3.0])?;
    assert_worlds_match(&graph, &live)?; // self-heal read without recompute
    assert_eq!(graph.recompute_dirty_transforms(), 2);
    assert_worlds_match(&graph, &live)?;

    // attach (new node under a dirty-checked parent).
    let d = graph.add_entity("d");
    set_transform(&mut graph, d, [1.0, 1.0, 1.0], IDENTITY, [1.0, 1.0, 1.0])?;
    graph.attach(d, b)?;
    live.push(d);
    assert_worlds_match(&graph, &live)?;
    assert_eq!(graph.recompute_dirty_transforms(), 1);
    assert_worlds_match(&graph, &live)?;

    // detach.
    graph.detach(c)?;
    assert_worlds_match(&graph, &live)?;
    assert_eq!(graph.recompute_dirty_transforms(), 1);
    assert_worlds_match(&graph, &live)?;

    // reparent (move the subtree rooted at a under other).
    graph.attach(a, other)?;
    assert_worlds_match(&graph, &live)?;
    assert_eq!(graph.recompute_dirty_transforms(), 3); // a, b, d
    assert_worlds_match(&graph, &live)?;

    // create (fresh entity is dirty but reads correctly immediately).
    let e = graph.add_entity("e");
    set_transform(&mut graph, e, [-1.0, -1.0, 5.0], IDENTITY, [1.0, 1.0, 1.0])?;
    live.push(e);
    assert_worlds_match(&graph, &live)?;
    assert_eq!(graph.recompute_dirty_transforms(), 1); // e only

    // destroy + sweep (subtree rooted at a goes away).
    graph.mark_destroyed(a)?;
    let swept = graph.sweep_destroyed();
    assert_eq!(swept.len(), 3); // a, b, d
    assert_worlds_match(&graph, &live)?;
    assert_eq!(graph.recompute_dirty_transforms(), 0);
    assert_worlds_match(&graph, &live)?;

    // Destroyed ids must read as None.
    for destroyed in [a, b, d] {
        assert!(graph.world_transform(destroyed).is_none());
    }
    Ok(())
}

#[test]
fn cache_matches_brute_force_on_a_deep_chain() -> TestResult {
    const DEPTH: usize = 64; // well beyond the 32-level concern
    let mut graph = SceneGraph::new();
    let mut ids = Vec::with_capacity(DEPTH);
    let mut parent: Option<EntityId> = None;
    for level in 0..DEPTH {
        let id = graph.add_entity(format!("node_{level}"));
        if let Some(parent) = parent {
            graph.attach(id, parent)?;
        }
        set_transform(
            &mut graph,
            id,
            [level as f32, (level as f32) * 0.5, -(level as f32)],
            if level % 3 == 0 {
                QUARTER_TURN_Z
            } else {
                IDENTITY
            },
            [1.0 + level as f32 * 0.1, 1.0, 1.0],
        )?;
        ids.push(id);
        parent = Some(id);
    }

    assert_eq!(graph.recompute_dirty_transforms(), DEPTH);
    assert_worlds_match(&graph, &ids)?;

    // Mutate a node mid-chain without recomputing: every read must self-heal.
    let mid = ids[DEPTH / 2];
    set_transform(
        &mut graph,
        mid,
        [100.0, -50.0, 25.0],
        QUARTER_TURN_Z,
        [2.0, 2.0, 2.0],
    )?;
    assert_worlds_match(&graph, &ids)?;
    assert_eq!(graph.recompute_dirty_transforms(), DEPTH - DEPTH / 2);
    assert_worlds_match(&graph, &ids)?;
    Ok(())
}

#[test]
fn recompute_touches_only_the_dirty_subtree() -> TestResult {
    let mut graph = SceneGraph::new();
    let root = graph.add_entity("root");
    let left = graph.add_entity("left");
    let right = graph.add_entity("right");
    let left_child = graph.add_entity("left_child");
    let right_child = graph.add_entity("right_child");
    graph.attach(left, root)?;
    graph.attach(right, root)?;
    graph.attach(left_child, left)?;
    graph.attach(right_child, right)?;
    let all = [root, left, right, left_child, right_child];

    // First bulk pass recomputes every dirty node.
    assert_eq!(graph.recompute_dirty_transforms(), all.len());
    assert_worlds_match(&graph, &all)?;
    // A fully clean graph recomputes nothing.
    assert_eq!(graph.recompute_dirty_transforms(), 0);

    // transform_mut on a leaf: exactly one node recomputed.
    set_transform(&mut graph, right_child, [1.0, 1.0, 1.0], IDENTITY, [1.0; 3])?;
    assert_eq!(graph.recompute_dirty_transforms(), 1);
    assert_worlds_match(&graph, &all)?;
    assert_eq!(graph.recompute_dirty_transforms(), 0);

    // transform_mut on an internal node: exactly its subtree recomputed.
    set_transform(&mut graph, left, [0.0, 1.0, 0.0], IDENTITY, [1.0; 3])?;
    assert_eq!(graph.recompute_dirty_transforms(), 2); // left + left_child
    assert_worlds_match(&graph, &all)?;

    // attach: exactly the moved subtree recomputed.
    let orphan = graph.add_entity("orphan");
    set_transform(&mut graph, orphan, [3.0, 2.0, 1.0], IDENTITY, [1.0; 3])?;
    assert_eq!(graph.recompute_dirty_transforms(), 1); // orphan only
    graph.attach(orphan, left_child)?;
    assert_eq!(graph.recompute_dirty_transforms(), 1); // orphan only, again
    let all = [root, left, right, left_child, right_child, orphan];
    assert_worlds_match(&graph, &all)?;
    Ok(())
}

// A fresh entity occupies a recycled slot whenever one exists, so a queue
// recorded before a destroy/sweep cycle must not confuse the reused slot with
// the destroyed subtree that used to live there.
#[test]
fn destroy_sweep_and_vacant_reuse_before_bulk_pass_discard_stale_entries() -> TestResult {
    let mut graph = SceneGraph::new();
    let root = graph.add_entity("root");
    let a = graph.add_entity("a");
    let b = graph.add_entity("b");
    graph.attach(a, root)?;
    graph.attach(b, a)?;
    set_transform(&mut graph, root, [1.0, 0.0, 0.0], IDENTITY, [1.0; 3])?;
    set_transform(&mut graph, a, [0.0, 1.0, 0.0], IDENTITY, [1.0; 3])?;
    set_transform(&mut graph, b, [0.0, 0.0, 1.0], IDENTITY, [1.0; 3])?;
    assert_eq!(graph.recompute_dirty_transforms(), 3);

    // Dirty the subtree, then destroy it before any bulk pass: the recorded
    // work for a and b must be discarded, not recomputed, and must not panic.
    set_transform(&mut graph, a, [0.0, 5.0, 0.0], IDENTITY, [1.0; 3])?;
    graph.mark_destroyed(a)?;
    assert_eq!(graph.recompute_dirty_transforms(), 0);
    assert!(graph.world_transform(a).is_none());
    assert!(graph.world_transform(b).is_none());

    let swept = graph.sweep_destroyed();
    assert_eq!(swept.len(), 2);

    // Recycle the freed slots with fresh entities before the next bulk pass.
    let x = graph.add_entity("x");
    let y = graph.add_entity("y");
    set_transform(&mut graph, x, [2.0, 0.0, 0.0], IDENTITY, [1.0; 3])?;
    set_transform(&mut graph, y, [0.0, 3.0, 0.0], IDENTITY, [1.0; 3])?;
    graph.attach(x, root)?;
    graph.attach(y, root)?;
    assert_eq!(graph.recompute_dirty_transforms(), 2);
    assert_worlds_match(&graph, &[root, x, y])?;
    // Hand-computed: root world [1,0,0], identity rotation and unit scale on
    // every level, so each child world is root world + its own translation.
    let x_world = graph
        .world_transform(x)
        .ok_or_else(|| format!("x {x:?} world must resolve"))?;
    assert_eq!(x_world.translation, [3.0, 0.0, 0.0]);
    let y_world = graph
        .world_transform(y)
        .ok_or_else(|| format!("y {y:?} world must resolve"))?;
    assert_eq!(y_world.translation, [1.0, 3.0, 0.0]);
    for destroyed in [a, b] {
        assert!(graph.world_transform(destroyed).is_none());
    }
    Ok(())
}

// shift_entity_ids rewrites every id in the graph; recorded dirty work must
// follow the shift, and entries for nodes destroyed before the shift must
// still be discarded afterwards.
#[test]
fn shift_entity_ids_keeps_recorded_dirty_work_consistent() -> TestResult {
    let mut graph = SceneGraph::new();
    let root = graph.add_entity("root");
    let child = graph.add_entity("child");
    graph.attach(child, root)?;
    set_transform(&mut graph, root, [1.0, 0.0, 0.0], IDENTITY, [1.0; 3])?;
    set_transform(&mut graph, child, [0.0, 1.0, 0.0], IDENTITY, [1.0; 3])?;
    assert_eq!(graph.recompute_dirty_transforms(), 2);

    // Record dirty work, destroy a node, then shift all ids before the pass.
    set_transform(&mut graph, root, [4.0, 0.0, 0.0], IDENTITY, [1.0; 3])?;
    let doomed = graph.add_entity("doomed");
    graph.attach(doomed, root)?;
    graph.mark_destroyed(doomed)?;
    graph.shift_entity_ids(1_000);
    // Live dirty set: root and child (from set_transform); doomed's recorded
    // work must be discarded, so it contributes nothing to the count.
    assert_eq!(graph.recompute_dirty_transforms(), 2);
    let shifted_root = EntityId::new(root.as_u64() + 1_000);
    let shifted_child = EntityId::new(child.as_u64() + 1_000);
    assert_worlds_match(&graph, &[shifted_root, shifted_child])?;
    // Hand-computed: root world [4,0,0] plus child local [0,1,0].
    let child_world = graph
        .world_transform(shifted_child)
        .ok_or_else(|| format!("child {shifted_child:?} world must resolve"))?;
    assert_eq!(child_world.translation, [4.0, 1.0, 0.0]);
    assert!(graph.world_transform(doomed).is_none());
    Ok(())
}

#[test]
fn read_after_transform_mut_without_recompute_returns_the_new_value() -> TestResult {
    let mut graph = SceneGraph::new();
    let parent = graph.add_entity("parent");
    let child = graph.add_entity("child");
    graph.attach(child, parent)?;
    set_transform(&mut graph, parent, [1.0, 0.0, 0.0], IDENTITY, [1.0; 3])?;
    set_transform(&mut graph, child, [0.0, 2.0, 0.0], IDENTITY, [1.0; 3])?;
    assert_eq!(graph.recompute_dirty_transforms(), 2);
    let child_world = graph
        .world_transform(child)
        .ok_or_else(|| format!("child {child:?} world must resolve"))?;
    assert_eq!(child_world.translation, [1.0, 2.0, 0.0]);

    // Write through the checkout and read back immediately, no recompute call.
    graph
        .transform_mut(parent)
        .ok_or_else(|| format!("parent {parent:?} must exist"))?
        .translation = [5.0, 6.0, 7.0];
    let world = graph
        .world_transform(child)
        .ok_or_else(|| format!("child {child:?} world must be fresh"))?;
    assert_eq!(world.translation, [5.0, 8.0, 7.0]);
    let parent_world = graph
        .world_transform(parent)
        .ok_or_else(|| format!("parent {parent:?} world must resolve"))?;
    assert_eq!(parent_world.translation, [5.0, 6.0, 7.0]);
    Ok(())
}
