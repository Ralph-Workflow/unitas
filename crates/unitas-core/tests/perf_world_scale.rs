use std::error::Error;
use std::time::Instant;

use unitas_core::{compose_world, Transform, IDENTITY_ROTATION};
use unitas_core::{ChangeKind, ChangeReaderId, CoreError, EntityId, SceneChange, SceneGraph};

type TestResult = Result<(), Box<dyn Error>>;

const GAME_OBJECT_COUNT: usize = 100_000;
const SECTOR_COUNT: usize = 100;
const OBJECTS_PER_SECTOR: usize = GAME_OBJECT_COUNT / SECTOR_COUNT;
const CHURN_COUNT: usize = 10_000;
const REPARENT_BATCH: usize = 50_000;
const NAME_SAMPLE_STRIDE: usize = GAME_OBJECT_COUNT / 1_000;
const WORLD_SCALE_CEILING_MS: f64 = 6000.0;
const SETTLED_FRAME_COUNT: usize = 30;
const SETTLED_FRAME_CEILING_MS: f64 = 400.0;
const SPARSE_FRAME_COUNT: usize = 10;
const SPARSE_SUBTREE_DEPTH: usize = 8;
const SPARSE_CONTROL_COUNT: usize = 16;
const SPARSE_FRAME_CEILING_MS: f64 = 100.0;
const WORLD_SCALE_TOLERANCE: f32 = 1e-3;

fn build_world(graph: &mut SceneGraph) -> Result<Vec<EntityId>, CoreError> {
    let root = graph.add_entity("WorldRoot");
    let mut sectors = Vec::with_capacity(SECTOR_COUNT);
    for index in 0..SECTOR_COUNT {
        let sector = graph.add_entity(format!("Sector_{index}"));
        graph.attach(sector, root)?;
        sectors.push(sector);
    }
    let mut ids = Vec::with_capacity(GAME_OBJECT_COUNT);
    for index in 0..GAME_OBJECT_COUNT {
        let id = graph.add_entity(format!("GameObject_{index}"));
        graph.attach(id, sectors[index / OBJECTS_PER_SECTOR])?;
        ids.push(id);
    }
    Ok(ids)
}

fn assert_world_lookups(graph: &SceneGraph, ids: &[EntityId]) -> TestResult {
    for (index, id) in ids.iter().enumerate() {
        let entity = graph
            .entity(*id)
            .ok_or_else(|| format!("GameObject {index} vanished from the world"))?;
        if entity.id != *id {
            return Err(format!("GameObject {index} resolved to {}", entity.id).into());
        }
    }
    for index in (0..GAME_OBJECT_COUNT).step_by(NAME_SAMPLE_STRIDE) {
        let entity = graph
            .entity(ids[index])
            .ok_or_else(|| format!("GameObject {index} vanished from the world"))?;
        if entity.name != format!("GameObject_{index}") {
            return Err(format!("GameObject {index} carries the name {}", entity.name).into());
        }
    }
    Ok(())
}

fn churn_world(graph: &mut SceneGraph, ids: &[EntityId]) -> TestResult {
    for (index, stale) in ids.iter().copied().enumerate().take(CHURN_COUNT) {
        graph.mark_destroyed(stale)?;
        graph.sweep_destroyed();
        let fresh = graph.add_entity(format!("Churn_{index}"));
        if graph.entity(stale).is_some() {
            return Err(format!("the destroyed handle {stale} still resolves").into());
        }
        let entity = graph
            .entity(fresh)
            .ok_or_else(|| format!("the churned handle {fresh} vanished"))?;
        if entity.id != fresh {
            return Err(format!("the churned handle {fresh} resolved to {}", entity.id).into());
        }
    }
    Ok(())
}

fn count_changes(changes: &[SceneChange]) -> (usize, usize, usize, usize) {
    let mut created = 0usize;
    let mut reparent_changes = 0usize;
    let mut destroyed = 0usize;
    let mut transformed = 0usize;
    for change in changes {
        match change.kind {
            ChangeKind::Created => created += 1,
            ChangeKind::Reparented => reparent_changes += 1,
            ChangeKind::Destroyed => destroyed += 1,
            ChangeKind::TransformChanged => transformed += 1,
        }
    }
    (created, reparent_changes, destroyed, transformed)
}

fn assert_world_state(
    graph: &mut SceneGraph,
    reader: ChangeReaderId,
    ids: &[EntityId],
    group: EntityId,
    changes: &[SceneChange],
    counts: (usize, usize, usize, usize),
) {
    let (created, reparent_changes, destroyed, transformed) = counts;
    assert_eq!(graph.len(), GAME_OBJECT_COUNT + SECTOR_COUNT + 2);
    assert_eq!(graph.children(group).len(), REPARENT_BATCH);
    assert_eq!(graph.parent(ids[CHURN_COUNT]), Some(group));
    assert_ne!(graph.parent(ids[GAME_OBJECT_COUNT - 1]), Some(group));
    assert!(graph.parent(ids[GAME_OBJECT_COUNT - 1]).is_some());
    assert_eq!(created, GAME_OBJECT_COUNT + CHURN_COUNT + SECTOR_COUNT + 2);
    assert_eq!(
        reparent_changes,
        GAME_OBJECT_COUNT + REPARENT_BATCH + SECTOR_COUNT
    );
    assert_eq!(destroyed, CHURN_COUNT);
    assert_eq!(transformed, 0);
    assert!(changes
        .iter()
        .any(|change| change.kind == ChangeKind::Reparented
            && change.entity == ids[CHURN_COUNT]
            && change.parent == Some(group)));
    assert!(graph.read_changes(reader).is_empty());
}

#[test]
#[ignore = "perf measurement runs in the make verify-perf lane"]
fn perf_world_scale_holds_a_hundred_thousand_game_object_world_within_the_ceiling() -> TestResult {
    let started = Instant::now();
    let mut graph = SceneGraph::new();
    // One reader registered before the build replaces the old drain: it pins
    // every record through the assertion pass below.
    let reader = graph.register_change_reader();
    let ids = build_world(&mut graph)?;
    let built = started.elapsed();

    let lookup_started = Instant::now();
    assert_world_lookups(&graph, &ids)?;
    let looked_up = lookup_started.elapsed();

    let churn_started = Instant::now();
    churn_world(&mut graph, &ids)?;
    let churned = churn_started.elapsed();

    let reparent_started = Instant::now();
    let group = graph.add_entity("ReparentedGroup");
    for id in ids.iter().skip(CHURN_COUNT).take(REPARENT_BATCH) {
        graph.attach(*id, group)?;
    }
    let reparented = reparent_started.elapsed();

    let drain_started = Instant::now();
    let changes = graph.read_changes(reader);
    let drained = drain_started.elapsed();
    let value_ms = started.elapsed().as_secs_f64() * 1000.0;

    let counts = count_changes(&changes);
    assert_world_state(&mut graph, reader, &ids, group, &changes, counts);

    println!(
        "world_scale_100k world: {GAME_OBJECT_COUNT} GameObjects in {SECTOR_COUNT} sectors, \
         build {built:?}, lookup {looked_up:?}, churn {churned:?}, reparent {reparented:?}, \
         drain {drained:?}"
    );
    println!(
        "measurement=world_scale_100k value_ms={value_ms:.3} ceiling_ms={WORLD_SCALE_CEILING_MS:.3}"
    );
    if value_ms > WORLD_SCALE_CEILING_MS {
        return Err(format!(
            "world_scale_100k measured {value_ms:.3}ms against the {WORLD_SCALE_CEILING_MS:.3}ms ceiling"
        )
        .into());
    }

    // --- settled-frame measurement ------------------------------------------
    // The tick the frame loop runs once the world has settled: repeated bulk
    // recomputes over a clean graph. Correctness is checked through the public
    // world_transform API before and after; no private traversal state is read.
    let group_world = graph
        .world_transform(group)
        .ok_or("the reparent group lost its world transform")?;
    let settled_ids: Vec<EntityId> = ids[CHURN_COUNT..CHURN_COUNT + REPARENT_BATCH].to_vec();
    assert_all_world_transforms(&graph, &settled_ids, &group_world)?;

    // The graph above was only read through world_transform, which self-heals
    // without settling caches, so the first bulk pass reports the frame-0
    // settlement work; every settled frame below must report none.
    let live_count = graph.len();
    let settlement_started = Instant::now();
    let settled_frame_zero = graph.recompute_dirty_transforms();
    let settlement = settlement_started.elapsed();
    println!(
        "observation=world_scale_100k_initial_settlement recomputed={settled_frame_zero} live={live_count} elapsed={settlement:?}"
    );

    let settled_started = Instant::now();
    for _ in 0..SETTLED_FRAME_COUNT {
        let recomputed = graph.recompute_dirty_transforms();
        assert_eq!(recomputed, 0, "a settled graph must recompute no nodes");
    }
    let settled = settled_started.elapsed();
    assert_all_world_transforms(&graph, &settled_ids, &group_world)?;

    // --- sparse measurement ---------------------------------------------------
    // A few leaf and subtree mutations per frame on the same 100k world. Each
    // frame appends one chain under the settled probe tip, mutates its leaf,
    // recomputes, and asserts the affected chain plus untouched control nodes.
    let sector_id = graph
        .parent(ids[CHURN_COUNT])
        .ok_or("the reparent probe lost its sector")?;
    let probe_root = graph.add_entity("TransformProbeRoot");
    graph.attach(probe_root, sector_id)?;
    let probe_identity = graph
        .world_transform(probe_root)
        .ok_or("the transform probe root lost its world transform")?;
    let controls: Vec<EntityId> = ids[GAME_OBJECT_COUNT - SPARSE_CONTROL_COUNT..].to_vec();
    assert_all_world_transforms(&graph, &controls, &group_world)?;

    let mut sparse_worlds: Vec<(EntityId, Transform)> = Vec::new();
    let sparse_started = Instant::now();
    for _frame in 0..SPARSE_FRAME_COUNT {
        // Each frame plants its own sibling subtree under the stable probe
        // root, so a frame dirties only its own chain: a representative
        // sparse frame that also keeps every expectation frame-invariant.
        let mut chain: Vec<EntityId> = Vec::with_capacity(SPARSE_SUBTREE_DEPTH);
        build_sparse_subtree(&mut graph, probe_root, SPARSE_SUBTREE_DEPTH, &mut chain)?;
        let leaf = chain[SPARSE_SUBTREE_DEPTH - 1];
        let leaf_local = Transform {
            translation: [1.0, 2.0, 3.0],
            rotation: IDENTITY_ROTATION,
            scale: [1.0, 1.0, 1.0],
            parent: None,
            children: Vec::new(),
        };
        let leaf_slot = graph
            .transform_mut(leaf)
            .ok_or("the mutated leaf vanished from the world")?;
        *leaf_slot = leaf_local.clone();
        let recomputed = graph.recompute_dirty_transforms();
        // Sparse invariant: the frame touches the new chain, never the world.
        // An exact count would pin traversal internals, so bound it instead.
        assert!(
            recomputed >= chain.len(),
            "a sparse frame must recompute at least the mutated chain"
        );
        assert!(
            recomputed * 100 < live_count,
            "a sparse frame must stay a small fraction of the world"
        );
        // The chain nodes compose the probe root's world with identity
        // locals; the leaf composes the root's world with its rewritten
        // local on top.
        let mut expected_worlds: Vec<(EntityId, Transform)> = Vec::with_capacity(chain.len());
        let mut expected = probe_identity.clone();
        for id in chain.iter().take(chain.len() - 1) {
            expected = compose_world(&expected, &Transform::new());
            expected_worlds.push((*id, expected.clone()));
        }
        expected_worlds.push((leaf, compose_world(&probe_identity, &leaf_local)));
        assert_sparse_world_transforms(&graph, &expected_worlds)?;
        sparse_worlds.extend(expected_worlds);
        assert_all_world_transforms(&graph, &controls, &group_world)?;
    }
    let sparse = sparse_started.elapsed();

    let settled_ms = settled.as_secs_f64() * 1000.0;
    println!(
        "measurement=world_scale_100k_settled_frames value_ms={settled_ms:.3} ceiling_ms={SETTLED_FRAME_CEILING_MS:.3}"
    );
    if settled_ms > SETTLED_FRAME_CEILING_MS {
        return Err(format!(
            "world_scale_100k_settled_frames measured {settled_ms:.3}ms against the {SETTLED_FRAME_CEILING_MS:.3}ms ceiling"
        )
        .into());
    }
    let sparse_ms = sparse.as_secs_f64() * 1000.0;
    println!(
        "measurement=world_scale_100k_sparse_frames value_ms={sparse_ms:.3} ceiling_ms={SPARSE_FRAME_CEILING_MS:.3}"
    );
    if sparse_ms > SPARSE_FRAME_CEILING_MS {
        return Err(format!(
            "world_scale_100k_sparse_frames measured {sparse_ms:.3}ms against the {SPARSE_FRAME_CEILING_MS:.3}ms ceiling"
        )
        .into());
    }
    Ok(())
}

fn assert_all_world_transforms(
    graph: &SceneGraph,
    ids: &[EntityId],
    expected: &Transform,
) -> TestResult {
    for (index, id) in ids.iter().enumerate() {
        let world = graph
            .world_transform(*id)
            .ok_or_else(|| format!("node {index} of the settled world lost its world transform"))?;
        assert_eq!(
            world.translation, expected.translation,
            "node {index} carries a stale world translation"
        );
        assert_eq!(
            world.scale, expected.scale,
            "node {index} carries a stale world scale"
        );
        assert_eq!(
            world.rotation, expected.rotation,
            "node {index} carries a stale world rotation"
        );
    }
    Ok(())
}

fn build_sparse_subtree(
    graph: &mut SceneGraph,
    parent: EntityId,
    depth: usize,
    ids: &mut Vec<EntityId>,
) -> Result<(), CoreError> {
    let mut tip = parent;
    for level in 0..depth {
        let node = graph.add_entity(format!("TransformProbeNode_{level}"));
        graph.attach(node, tip)?;
        ids.push(node);
        tip = node;
    }
    Ok(())
}

fn assert_sparse_world_transforms(
    graph: &SceneGraph,
    expected: &[(EntityId, Transform)],
) -> TestResult {
    for (id, expected_world) in expected {
        let world = graph
            .world_transform(*id)
            .ok_or("a mutated node lost its world transform")?;
        for axis in 0..3 {
            if (world.translation[axis] - expected_world.translation[axis]).abs()
                > WORLD_SCALE_TOLERANCE
            {
                let actual = graph
                    .world_transform(*id)
                    .ok_or("a mutated node lost its world transform")?;
                return Err(format!(
                    "node {id} stale translation actual={:?} expected={:?}",
                    actual.translation, expected_world.translation
                )
                .into());
            }
            if (world.scale[axis] - expected_world.scale[axis]).abs() > WORLD_SCALE_TOLERANCE {
                return Err(format!("node {id} carries a stale world scale").into());
            }
        }
        for axis in 0..4 {
            if (world.rotation[axis] - expected_world.rotation[axis]).abs() > WORLD_SCALE_TOLERANCE
            {
                return Err(format!("node {id} carries a stale world rotation").into());
            }
        }
    }
    Ok(())
}
