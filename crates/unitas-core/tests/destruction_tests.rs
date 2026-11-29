use std::time::{Duration, Instant};

use unitas_core::{ChangeKind, ChangeReaderId, CoreError, EntityId, SceneChange, SceneGraph};

const SCALE_NODES: usize = 100_000;
const SCALE_LOOKUPS: usize = 10_000;
const SCALE_BUDGET: Duration = Duration::from_secs(5);
const LOOKUP_BUDGET: Duration = Duration::from_millis(500);
const SCALE_CALIBRATION_NODES: usize = SCALE_NODES / 2;
const SCALE_CALIBRATION_RATIO: u32 = 16;

#[test]
fn marking_destroyed_rejects_lookups_through_the_stale_handle() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let id = graph.add_entity("doomed");

    graph.mark_destroyed(id)?;

    assert!(graph.entity(id).is_none());
    assert!(graph.transform(id).is_none());
    assert!(!graph.contains(id));
    assert!(graph.world_transform(id).is_none());
    assert!(graph.parent(id).is_none());
    assert!(graph.children(id).is_empty());
    assert!(graph.version(id).is_none());
    assert_eq!(graph.len(), 0);
    Ok(())
}

#[test]
fn marking_destroyed_destroys_the_children_with_their_parent() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let root = graph.add_entity("root");
    let child = graph.add_entity("child");
    let grandchild = graph.add_entity("grandchild");
    let survivor = graph.add_entity("survivor");
    graph.attach(child, root)?;
    graph.attach(grandchild, child)?;

    graph.mark_destroyed(root)?;

    assert!(!graph.contains(root));
    assert!(!graph.contains(child));
    assert!(!graph.contains(grandchild));
    assert!(graph.contains(survivor));
    assert!(graph.children(root).is_empty());
    assert_eq!(graph.len(), 1);
    assert_eq!(graph.roots(), vec![survivor]);
    Ok(())
}

#[test]
fn marking_destroyed_rejects_a_handle_it_already_destroyed() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let id = graph.add_entity("doomed");
    graph.mark_destroyed(id)?;

    assert_eq!(graph.mark_destroyed(id), Err(CoreError::UnknownEntity(id)));
    Ok(())
}

#[test]
fn marking_destroyed_rejects_an_unknown_entity() {
    let mut graph = SceneGraph::new();
    let unknown = EntityId::new(4_242);

    assert_eq!(
        graph.mark_destroyed(unknown),
        Err(CoreError::UnknownEntity(unknown))
    );
}

#[test]
fn hierarchy_operations_reject_a_destroyed_handle() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let doomed = graph.add_entity("doomed");
    let other = graph.add_entity("other");
    graph.mark_destroyed(doomed)?;

    assert_eq!(
        graph.attach(doomed, other),
        Err(CoreError::UnknownEntity(doomed))
    );
    assert_eq!(graph.detach(doomed), Err(CoreError::UnknownEntity(doomed)));
    Ok(())
}

#[test]
fn sweeping_reports_the_destroyed_entities_in_destruction_order() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let root = graph.add_entity("root");
    let child = graph.add_entity("child");
    graph.attach(child, root)?;
    graph.mark_destroyed(root)?;

    let swept = graph.sweep_destroyed();

    assert_eq!(swept, vec![root, child]);
    assert_eq!(graph.len(), 0);
    assert!(!graph.contains(root));
    assert!(!graph.contains(child));
    Ok(())
}

#[test]
fn sweeping_an_untouched_graph_reports_nothing() {
    let mut graph = SceneGraph::new();
    graph.add_entity("node");

    assert!(graph.sweep_destroyed().is_empty());
}

#[test]
fn a_destroyed_identity_is_never_reissued() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let first = graph.add_entity("first");
    graph.mark_destroyed(first)?;
    graph.sweep_destroyed();

    let second = graph.add_entity("second");

    assert_ne!(first, second);
    assert!(!graph.contains(first));
    assert!(graph.contains(second));
    assert_eq!(
        graph.entity(second).map(|entity| entity.name()),
        Some("second")
    );
    Ok(())
}

// The change log used to be a destructive single-consumer drain, so the first
// consumer starved every later one; the append-only journal with registered
// reader cursors exists because the engine needs multiple change consumers at
// once. A runnable pre-fix test is impossible here: the old API is deleted in
// the same change that lands the reader API, so these reader-based tests are
// the regression coverage.
#[test]
fn reading_changes_reports_creation_once() {
    let mut graph = SceneGraph::new();
    let reader = graph.register_change_reader();
    let id = graph.add_entity("node");

    let changes = graph.read_changes(reader);

    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::Created);
    assert_eq!(changes[0].entity, id);
    assert_eq!(changes[0].version, 0);
    assert!(graph.read_changes(reader).is_empty());
}

#[test]
fn transform_edits_record_a_change_and_advance_the_version() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let id = graph.add_entity("node");
    let reader = graph.register_change_reader();

    assert_eq!(graph.version(id), Some(0));
    match graph.transform_mut(id) {
        Some(transform) => transform.translation = [1.0, 2.0, 3.0],
        None => return Err(CoreError::UnknownEntity(id)),
    }

    let changes = graph.read_changes(reader);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::TransformChanged);
    assert_eq!(changes[0].entity, id);
    assert_eq!(changes[0].version, 1);
    assert_eq!(graph.version(id), Some(1));
    Ok(())
}

#[test]
fn hierarchy_operations_record_reparenting() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let parent = graph.add_entity("parent");
    let child = graph.add_entity("child");
    let reader = graph.register_change_reader();

    graph.attach(child, parent)?;
    let changes = graph.read_changes(reader);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::Reparented);
    assert_eq!(changes[0].entity, child);
    assert_eq!(changes[0].parent, Some(parent));
    assert_eq!(graph.version(child), Some(1));
    assert_eq!(graph.version(parent), Some(0));

    graph.detach(child)?;
    let changes = graph.read_changes(reader);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::Reparented);
    assert_eq!(changes[0].entity, child);
    assert_eq!(changes[0].parent, None);
    assert_eq!(graph.version(child), Some(2));
    Ok(())
}

#[test]
fn destroying_records_a_destroyed_change_for_the_whole_subtree() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let root = graph.add_entity("root");
    let child = graph.add_entity("child");
    graph.attach(child, root)?;
    let reader = graph.register_change_reader();

    graph.mark_destroyed(root)?;

    let changes = graph.read_changes(reader);
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].kind, ChangeKind::Destroyed);
    assert_eq!(changes[0].entity, root);
    assert_eq!(changes[1].kind, ChangeKind::Destroyed);
    assert_eq!(changes[1].entity, child);
    Ok(())
}

#[test]
fn a_subsystem_can_consume_the_change_log_without_polling() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let consumer = graph.register_change_reader_from_journal_start();
    let parent = graph.add_entity("parent");
    let child = graph.add_entity("child");
    graph.attach(child, parent)?;

    let mut live = Vec::new();
    let mut parents = Vec::new();
    for change in graph.read_changes(consumer) {
        match change.kind {
            ChangeKind::Created => live.push(change.entity),
            ChangeKind::Destroyed => live.retain(|entity| *entity != change.entity),
            ChangeKind::Reparented => parents.push((change.entity, change.parent)),
            ChangeKind::TransformChanged => {}
        }
    }

    assert_eq!(live, vec![parent, child]);
    assert_eq!(parents, vec![(child, Some(parent))]);
    Ok(())
}

#[test]
fn shifting_identities_keeps_the_change_log_consistent() {
    let mut graph = SceneGraph::new();
    let reader = graph.register_change_reader();
    let id = graph.add_entity("node");

    graph.shift_entity_ids(1_000);

    let changes = graph.read_changes(reader);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].entity, EntityId::new(1_000));
    assert!(graph.contains(EntityId::new(1_000)));
    assert!(!graph.contains(id));
}

#[test]
fn two_independent_readers_each_see_the_full_ordered_sequence_exactly_once() -> Result<(), CoreError>
{
    let mut graph = SceneGraph::new();
    // Registered before any mutation: an unobserved journal reclaims eagerly,
    // so live cursors are what keep the assembly records in the journal.
    let first = graph.register_change_reader();
    let second = graph.register_change_reader();
    let root = graph.add_entity("root");
    let child = graph.add_entity("child");
    graph.attach(child, root)?;

    match graph.transform_mut(child) {
        Some(transform) => transform.translation = [1.0, 0.0, 0.0],
        None => return Err(CoreError::UnknownEntity(child)),
    }
    graph.mark_destroyed(root)?;

    let expected = [
        (ChangeKind::Created, root),
        (ChangeKind::Created, child),
        (ChangeKind::Reparented, child),
        (ChangeKind::TransformChanged, child),
        (ChangeKind::Destroyed, root),
        (ChangeKind::Destroyed, child),
    ];
    for reader in [first, second] {
        let changes = graph.read_changes(reader);
        let observed: Vec<_> = changes.iter().map(|c| (c.kind, c.entity)).collect();
        assert_eq!(observed, expected);
    }
    assert!(graph.read_changes(first).is_empty());
    assert!(graph.read_changes(second).is_empty());
    Ok(())
}

#[test]
fn one_readers_poll_never_starves_another_reader() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let first = graph.register_change_reader();
    let second = graph.register_change_reader();
    let node = graph.add_entity("node");
    let other = graph.add_entity("other");

    // The obsolete destructive drain returned everything to the first poll
    // and left the second consumer empty; each cursor must see its own copy.
    assert_eq!(graph.read_changes(first).len(), 2);
    assert_eq!(graph.read_changes(first).len(), 0);
    let second_view = graph.read_changes(second);
    assert_eq!(second_view.len(), 2);
    assert_eq!(second_view[0].entity, node);
    assert_eq!(second_view[1].entity, other);
    Ok(())
}

#[test]
fn a_journal_start_reader_sees_records_a_tail_reader_misses() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let start_reader = graph.register_change_reader_from_journal_start();
    let assembly = graph.add_entity("assembly");
    let tail_reader = graph.register_change_reader();
    let later = graph.add_entity("later");

    let tail_view = graph.read_changes(tail_reader);
    assert_eq!(tail_view.len(), 1);
    assert_eq!(tail_view[0].entity, later);

    let from_start = graph.read_changes(start_reader);
    assert_eq!(from_start.len(), 2);
    assert_eq!(from_start[0].kind, ChangeKind::Created);
    assert_eq!(from_start[0].entity, assembly);
    assert_eq!(from_start[1].entity, later);
    Ok(())
}

#[test]
fn releasing_a_lagging_reader_lets_history_go_without_disturbing_the_rest() {
    let mut graph = SceneGraph::new();
    let pinned = graph.register_change_reader();
    let follower = graph.register_change_reader();
    let before = graph.add_entity("pinned_before_release");
    graph.release_change_reader(pinned);
    graph.release_change_reader(pinned); // idempotent

    // Enough subsequent changes that the released reader's prefix could be
    // reclaimed; the follower must still get its full unread ordered suffix.
    let expected: Vec<EntityId> = (0..50).map(|_| graph.add_entity("later")).collect();

    let unread = graph.read_changes(follower);
    assert_eq!(unread.len(), expected.len() + 1);
    assert_eq!(unread[0].entity, before);
    let observed: Vec<EntityId> = unread[1..].iter().map(|c| c.entity).collect();
    assert_eq!(observed, expected);
}

#[test]
fn a_released_or_unknown_reader_reads_nothing_and_release_is_idempotent() -> Result<(), CoreError> {
    let mut graph = SceneGraph::new();
    let reader = graph.register_change_reader();
    graph.add_entity("node");
    graph.release_change_reader(reader);
    graph.release_change_reader(reader);

    assert!(graph.read_changes(reader).is_empty());
    assert!(graph.read_changes(reader).is_empty());
    graph.release_change_reader(reader);
    Ok(())
}

fn build_calibration_graph() -> Result<(SceneGraph, Duration), CoreError> {
    let calibration_started = Instant::now();
    let mut calibration = SceneGraph::new();
    let mut calibration_ids = Vec::with_capacity(SCALE_CALIBRATION_NODES);
    for _ in 0..SCALE_CALIBRATION_NODES {
        calibration_ids.push(calibration.add_entity("node"));
    }
    let calibration_root = calibration_ids[0];
    for id in calibration_ids.iter().skip(1) {
        calibration.attach(*id, calibration_root)?;
    }
    let calibration_elapsed = calibration_started.elapsed();
    Ok((calibration, calibration_elapsed))
}

fn build_scale_graph(
) -> Result<(SceneGraph, Vec<EntityId>, ChangeReaderId, Instant, Duration), CoreError> {
    let mut graph = SceneGraph::new();
    // Registered before the build so the reader pins every record the drain
    // below must still observe; with no live reader the journal reclaims.
    let reader = graph.register_change_reader();
    let started = Instant::now();

    let mut ids = Vec::with_capacity(SCALE_NODES);
    for _ in 0..SCALE_NODES {
        ids.push(graph.add_entity("node"));
    }
    let root = ids[0];
    for id in ids.iter().skip(1) {
        graph.attach(*id, root)?;
    }
    let built = started.elapsed();
    Ok((graph, ids, reader, started, built))
}

fn count_lookups(graph: &SceneGraph, ids: &[EntityId]) -> usize {
    let mut found = 0usize;
    for step in 0..SCALE_LOOKUPS {
        let index = (step * 7_919) % SCALE_NODES;
        if graph.entity(ids[index]).is_some() {
            found += 1;
        }
    }
    found
}

fn count_traversal(graph: &SceneGraph) -> (usize, usize) {
    let mut visited = 0usize;
    let mut links = 0usize;
    graph.traverse_breadth_first(|_id, _entity, transform| {
        visited += 1;
        links += transform.children.len();
    });
    (visited, links)
}

fn destroy_sampled_nodes(
    graph: &mut SceneGraph,
    ids: &[EntityId],
    reader: ChangeReaderId,
    started: Instant,
) -> Result<(usize, usize, Vec<SceneChange>, Duration), CoreError> {
    let destroyed: Vec<EntityId> = ids.iter().skip(1).step_by(1_000).copied().collect();
    for id in &destroyed {
        graph.mark_destroyed(*id)?;
    }
    let swept = graph.sweep_destroyed();

    let changes = graph.read_changes(reader);
    let elapsed = started.elapsed();
    Ok((destroyed.len(), swept.len(), changes, elapsed))
}

fn assert_scale_budget(
    built: Duration,
    lookup_elapsed: Duration,
    elapsed: Duration,
    scale_budget: Duration,
    calibration_elapsed: Duration,
) {
    assert!(
        built < scale_budget,
        "building {SCALE_NODES} nodes took {built:?} (budget {scale_budget:?}, calibration {calibration_elapsed:?})"
    );
    assert!(
        lookup_elapsed < LOOKUP_BUDGET,
        "{SCALE_LOOKUPS} lookups took {lookup_elapsed:?}"
    );
    assert!(
        elapsed < scale_budget,
        "the scale run took {elapsed:?} (budget {scale_budget:?}, calibration {calibration_elapsed:?})"
    );
}

#[test]
fn a_hundred_thousand_nodes_build_look_up_iterate_and_destroy_within_the_budget(
) -> Result<(), CoreError> {
    let (_calibration, calibration_elapsed) = build_calibration_graph()?;
    let (mut graph, ids, reader, started, built) = build_scale_graph()?;

    let lookup_started = Instant::now();
    let found = count_lookups(&graph, &ids);
    let lookup_elapsed = lookup_started.elapsed();

    let (visited, links) = count_traversal(&graph);

    let (destroyed_count, swept_count, changes, elapsed) =
        destroy_sampled_nodes(&mut graph, &ids, reader, started)?;

    assert_eq!(found, SCALE_LOOKUPS);
    assert_eq!(visited, SCALE_NODES);
    assert_eq!(links, SCALE_NODES - 1);
    assert_eq!(swept_count, destroyed_count);
    assert_eq!(graph.len(), SCALE_NODES - destroyed_count);
    assert_eq!(
        changes.len(),
        SCALE_NODES + (SCALE_NODES - 1) + destroyed_count
    );
    let scale_budget = SCALE_BUDGET.max(SCALE_CALIBRATION_RATIO * calibration_elapsed);

    assert_scale_budget(
        built,
        lookup_elapsed,
        elapsed,
        scale_budget,
        calibration_elapsed,
    );
    Ok(())
}
