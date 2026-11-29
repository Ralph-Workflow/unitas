use std::collections::{HashMap, VecDeque};

use crate::entity::EntityId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChangeKind {
    Created,
    Destroyed,
    Reparented,
    TransformChanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneChange {
    pub entity: EntityId,
    pub kind: ChangeKind,
    pub version: u64,
    pub parent: Option<EntityId>,
}

/// Handle to a registered consumer cursor into a [`crate::scene_graph::SceneGraph`]
/// change journal. A reader starts at the journal tail at registration time and
/// never sees records appended before it registered. Release it with
/// [`crate::scene_graph::SceneGraph::release_change_reader`] on teardown; a
/// reader that is never released permanently pins the journal history behind
/// its cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChangeReaderId(u64);

/// Append-only journal of [`SceneChange`] plus one read cursor per registered
/// reader. Positions are absolute journal indices; `start` is the index of the
/// first retained record, so dropping a prefix is `start += n` and the journal
/// VecDeque keeps its storage. `next_reader_id` never repeats, so a stale
/// released id can never alias a live cursor.
#[derive(Debug, Default)]
pub struct ChangeJournal {
    records: VecDeque<SceneChange>,
    start: u64,
    cursors: HashMap<ChangeReaderId, u64>,
    next_reader_id: u64,
}

impl ChangeJournal {
    pub fn push(&mut self, change: SceneChange) {
        self.records.push_back(change);
    }

    /// Records at/after the reader's cursor, in journal order; advances the
    /// cursor past them. Unknown readers read nothing.
    pub fn read(&mut self, reader: ChangeReaderId) -> Vec<SceneChange> {
        let Some(cursor) = self.cursors.get_mut(&reader) else {
            return Vec::new();
        };
        let len = self.start + self.records.len() as u64;
        let from = ((*cursor).max(self.start) - self.start) as usize;
        *cursor = len;
        // Copies, never a drain: another reader at an earlier cursor must
        // still see these records; reclaim, not read, removes history.
        let records = self.records.iter().skip(from).copied().collect();
        self.reclaim();
        records
    }

    /// Registers a cursor at the current tail.
    pub fn register(&mut self) -> ChangeReaderId {
        let id = ChangeReaderId(self.next_reader_id);
        self.next_reader_id += 1;
        let tail = self.start + self.records.len() as u64;
        self.cursors.insert(id, tail);
        id
    }

    /// Registers a cursor at the first retained record, so it reads the whole
    /// retained journal (records already reclaimed are gone for every reader).
    pub fn register_from_start(&mut self) -> ChangeReaderId {
        let id = ChangeReaderId(self.next_reader_id);
        self.next_reader_id += 1;
        self.cursors.insert(id, self.start);
        id
    }

    /// Drops a cursor; unknown ids are ignored.
    pub fn release(&mut self, reader: ChangeReaderId) {
        self.cursors.remove(&reader);
    }

    /// Rewrites every retained record through `f` (id shifting).
    pub fn rewrite(&mut self, f: impl Fn(SceneChange) -> SceneChange) {
        for change in &mut self.records {
            *change = f(*change);
        }
    }

    /// Drops the journal prefix every live cursor has passed. Cursors only
    /// move forward, and released cursors no longer pin, so the boundary is
    /// the minimum live cursor.
    pub fn reclaim(&mut self) {
        let Some(&boundary) = self.cursors.values().min() else {
            self.records.clear();
            self.start = 0;
            return;
        };
        let drop = boundary.saturating_sub(self.start) as usize;
        let drop = drop.min(self.records.len());
        if drop > 0 {
            self.records.drain(..drop);
            self.start = boundary;
        }
    }
}
