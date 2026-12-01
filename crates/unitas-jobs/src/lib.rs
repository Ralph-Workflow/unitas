use std::collections::{HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

use crossbeam_deque::{Injector, Steal, Stealer, Worker};

type Job = Box<dyn FnOnce() + Send + 'static>;

const SETTLED_WINDOW_WORDS: usize = 1_024;
const SETTLED_WINDOW_BITS: u64 = SETTLED_WINDOW_WORDS as u64 * 64;
const INLINE_EXECUTION: bool = cfg!(target_arch = "wasm32");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobHandle(u64);

impl JobHandle {
    pub const INVALID: Self = Self(0);

    pub fn is_valid(self) -> bool {
        self.0 != 0
    }

    pub fn as_u64(self) -> u64 {
        self.0
    }

    pub fn from_u64(value: u64) -> Self {
        Self(value)
    }
}

struct RecordState {
    completed: bool,
    settled: bool,
    enqueued: bool,
    pending: usize,
    pending_dependents: usize,
    dependents: Vec<u64>,
    dependencies: Vec<u64>,
    payload: Option<Job>,
    group: Option<u64>,
    group_remaining: usize,
}

struct Record {
    state: Mutex<RecordState>,
    signal: Condvar,
}

/// Terminal-state ledger for completed jobs whose records were retired.
///
/// Job ids are issued as a gapless, monotonically increasing sequence that is
/// never reused, so every id below `base` was issued and is settled: either
/// its completion was folded into the prefix, or it is still unfinished and
/// then its record is still present in the record map, which every reader
/// consults first. `bits` tracks completion exactly for the ids in
/// `[base, base + SETTLED_WINDOW_BITS)`; an id at or above the window is
/// unsettled or never issued. The ledger stays bounded and a completion is
/// never forgotten.
struct SettledLedger {
    base: u64,
    bits: Vec<u64>,
}

impl SettledLedger {
    fn new() -> Self {
        Self {
            base: 1,
            bits: vec![0; SETTLED_WINDOW_WORDS],
        }
    }

    fn mark(&mut self, id: u64) {
        if id < self.base {
            // The settled prefix already recognizes this id.
            return;
        }
        let offset = id - self.base;
        let offset = if offset >= SETTLED_WINDOW_BITS {
            // Rebase onto the newest completion. Ids below the new base stay
            // recognized through the settled prefix; an id that is unfinished
            // there remains reachable through its record in the map.
            self.base = id.saturating_sub(SETTLED_WINDOW_BITS - 1);
            self.bits.fill(0);
            SETTLED_WINDOW_BITS - 1
        } else {
            offset
        };
        let index = offset as usize;
        self.bits[index / 64] |= 1u64 << (index % 64);
    }

    fn contains(&self, id: u64) -> bool {
        if id == 0 {
            // The zero handle is never issued, so it can never be settled.
            return false;
        }
        if id < self.base {
            return true;
        }
        let offset = id - self.base;
        if offset >= SETTLED_WINDOW_BITS {
            return false;
        }
        let index = offset as usize;
        self.bits[index / 64] & (1u64 << (index % 64)) != 0
    }
}

impl Record {
    fn leaf(payload: Job, pending: usize, group: Option<u64>) -> Self {
        Self {
            state: Mutex::new(RecordState {
                completed: false,
                settled: false,
                enqueued: false,
                pending,
                pending_dependents: 0,
                dependents: Vec::new(),
                dependencies: Vec::new(),
                payload: Some(payload),
                group,
                group_remaining: 0,
            }),
            signal: Condvar::new(),
        }
    }

    fn group(remaining: usize) -> Self {
        Self {
            state: Mutex::new(RecordState {
                completed: false,
                settled: false,
                enqueued: false,
                pending: 0,
                pending_dependents: 0,
                dependents: Vec::new(),
                dependencies: Vec::new(),
                payload: None,
                group: None,
                group_remaining: remaining,
            }),
            signal: Condvar::new(),
        }
    }
}

struct Inner {
    injector: Injector<u64>,
    stealers: Vec<Stealer<u64>>,
    records: Mutex<HashMap<u64, Arc<Record>>>,
    settled: Mutex<SettledLedger>,
    next_id: AtomicU64,
    queued: AtomicUsize,
    idle_lock: Mutex<()>,
    idle_signal: Condvar,
    shutdown: AtomicBool,
    live: AtomicUsize,
    active: AtomicUsize,
    inline: bool,
    inline_queue: Mutex<VecDeque<u64>>,
}

impl Inner {
    fn new(inline: bool, stealers: Vec<Stealer<u64>>) -> Arc<Self> {
        Arc::new(Self {
            injector: Injector::new(),
            stealers,
            records: Mutex::new(HashMap::new()),
            settled: Mutex::new(SettledLedger::new()),
            next_id: AtomicU64::new(1),
            queued: AtomicUsize::new(0),
            idle_lock: Mutex::new(()),
            idle_signal: Condvar::new(),
            shutdown: AtomicBool::new(false),
            live: AtomicUsize::new(0),
            active: AtomicUsize::new(0),
            inline,
            inline_queue: Mutex::new(VecDeque::new()),
        })
    }
}

pub struct JobSystem {
    inner: Arc<Inner>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl JobSystem {
    pub fn new(workers: usize) -> Self {
        if INLINE_EXECUTION {
            Self::new_inline()
        } else {
            Self::new_threaded(workers)
        }
    }

    pub fn new_inline() -> Self {
        Self {
            inner: Inner::new(true, Vec::new()),
            workers: Mutex::new(Vec::new()),
        }
    }

    fn new_threaded(workers: usize) -> Self {
        let count = workers.max(1);
        let locals: Vec<Worker<u64>> = (0..count).map(|_| Worker::new_fifo()).collect();
        let stealers: Vec<Stealer<u64>> = locals.iter().map(Worker::stealer).collect();
        let inner = Inner::new(false, stealers);
        let mut handles = Vec::with_capacity(count);
        for (index, local) in locals.into_iter().enumerate() {
            let shared = Arc::clone(&inner);
            handles.push(thread::spawn(move || worker_main(shared, local, index)));
        }
        // The pool owns `count` worker threads the moment it is built; counting them here keeps
        // `active_workers` free of the thread-startup race that made parallel slices look serial.
        inner.active.store(count, Ordering::Release);
        Self {
            inner,
            workers: Mutex::new(handles),
        }
    }

    pub fn schedule<F>(&self, job: F, deps: &[JobHandle]) -> JobHandle
    where
        F: FnOnce() + Send + 'static,
    {
        let inner = &self.inner;
        let Some(dep_records) = resolve_dependencies(inner, deps) else {
            return JobHandle::INVALID;
        };
        let id = inner.next_id.fetch_add(1, Ordering::Relaxed);
        let record = Arc::new(Record::leaf(Box::new(job), dep_records.len(), None));
        insert(inner, id, &record);
        inner.live.fetch_add(1, Ordering::AcqRel);
        attach(inner, id, &record, &dep_records);
        JobHandle(id)
    }

    pub fn schedule_parallel_for<F>(
        &self,
        length: i64,
        batch: i64,
        job: F,
        deps: &[JobHandle],
    ) -> JobHandle
    where
        F: Fn(i64, i64) + Send + Sync + 'static,
    {
        let inner = &self.inner;
        let Some(dep_records) = resolve_dependencies(inner, deps) else {
            return JobHandle::INVALID;
        };
        let group_id = inner.next_id.fetch_add(1, Ordering::Relaxed);
        let batches = batch_count(length, batch);
        let group = Arc::new(Record::group(batches));
        insert(inner, group_id, &group);
        if batches == 0 {
            lock(&group.state).completed = true;
            mark_completed(inner, group_id);
            retire_unreferenced(inner, group_id, &group);
            settle(&group);
            return JobHandle(group_id);
        }
        let shared = Arc::new(job);
        let mut start = 0i64;
        for _ in 0..batches {
            let count = if batch <= 0 {
                length
            } else {
                batch.min(length - start)
            };
            let child_id = inner.next_id.fetch_add(1, Ordering::Relaxed);
            let child_job = Arc::clone(&shared);
            let payload: Job = Box::new(move || child_job(start, count));
            let child = Arc::new(Record::leaf(payload, dep_records.len(), Some(group_id)));
            insert(inner, child_id, &child);
            inner.live.fetch_add(1, Ordering::AcqRel);
            attach(inner, child_id, &child, &dep_records);
            start += count;
        }
        JobHandle(group_id)
    }

    pub fn complete(&self, handle: JobHandle) {
        if self.inner.inline {
            drain_inline(&self.inner);
        }
        let Some(record) = lookup(&self.inner, handle.as_u64()) else {
            return;
        };
        let mut state = lock(&record.state);
        while !state.settled {
            state = match record.signal.wait(state) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    pub fn is_complete(&self, handle: JobHandle) -> bool {
        let id = handle.as_u64();
        match lookup(&self.inner, id) {
            Some(record) => lock(&record.state).completed,
            None => settled_without_record(&self.inner, id),
        }
    }

    pub fn active_workers(&self) -> usize {
        self.inner.active.load(Ordering::Acquire)
    }

    pub fn shutdown(&mut self) {
        self.inner.shutdown.store(true, Ordering::Release);
        notify(&self.inner);
        if self.inner.inline {
            drain_inline(&self.inner);
        }
        let mut workers = lock(&self.workers);
        for handle in workers.drain(..) {
            let _joined = handle.join().is_ok();
        }
    }
}

impl Drop for JobSystem {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn lookup(inner: &Inner, id: u64) -> Option<Arc<Record>> {
    lock(&inner.records).get(&id).cloned()
}

fn insert(inner: &Inner, id: u64, record: &Arc<Record>) {
    lock(&inner.records).insert(id, Arc::clone(record));
}

fn mark_completed(inner: &Inner, id: u64) {
    lock(&inner.settled).mark(id);
}

fn settled_without_record(inner: &Inner, id: u64) -> bool {
    lock(&inner.settled).contains(id)
}

fn resolve_dependencies(inner: &Inner, deps: &[JobHandle]) -> Option<Vec<(u64, Arc<Record>)>> {
    let mut pending = Vec::with_capacity(deps.len());
    for handle in deps {
        if !handle.is_valid() {
            continue;
        }
        let id = handle.as_u64();
        match lookup(inner, id) {
            Some(record) => {
                let completed = lock(&record.state).completed;
                if !completed {
                    pending.push((id, record));
                }
            }
            None => {
                if !settled_without_record(inner, id) {
                    return None;
                }
            }
        }
    }
    Some(pending)
}

fn batch_count(length: i64, batch: i64) -> usize {
    if length <= 0 {
        return 0;
    }
    if batch <= 0 {
        return 1;
    }
    let batches = length / batch + i64::from(length % batch != 0);
    usize::try_from(batches).unwrap_or(usize::MAX)
}

fn attach(inner: &Inner, id: u64, record: &Arc<Record>, deps: &[(u64, Arc<Record>)]) {
    {
        let mut state = lock(&record.state);
        state.dependencies = deps.iter().map(|(dependency, _)| *dependency).collect();
    }
    for (_, dep) in deps {
        let completed = {
            let mut state = lock(&dep.state);
            state.pending_dependents += 1;
            if state.completed {
                true
            } else {
                state.dependents.push(id);
                false
            }
        };
        if completed {
            release(inner, id, record);
        }
    }
    if deps.is_empty() {
        mark_ready(inner, id, record);
    }
}

fn release(inner: &Inner, id: u64, record: &Arc<Record>) {
    let ready = {
        let mut state = lock(&record.state);
        state.pending = state.pending.saturating_sub(1);
        if state.pending == 0 && !state.enqueued {
            state.enqueued = true;
            true
        } else {
            false
        }
    };
    if ready {
        enqueue(inner, id);
    }
}

fn mark_ready(inner: &Inner, id: u64, record: &Arc<Record>) {
    let ready = {
        let mut state = lock(&record.state);
        if state.enqueued {
            false
        } else {
            state.enqueued = true;
            true
        }
    };
    if ready {
        enqueue(inner, id);
    }
}

fn enqueue(inner: &Inner, id: u64) {
    inner.queued.fetch_add(1, Ordering::AcqRel);
    if inner.inline {
        lock(&inner.inline_queue).push_back(id);
    } else {
        inner.injector.push(id);
    }
    notify(inner);
}

fn drain_inline(inner: &Inner) {
    loop {
        let next = lock(&inner.inline_queue).pop_front();
        let Some(id) = next else {
            break;
        };
        run_job(inner, id);
    }
}

fn notify(inner: &Inner) {
    let _guard = lock(&inner.idle_lock);
    inner.idle_signal.notify_all();
}

fn wait_for_work(inner: &Inner) {
    let mut guard = lock(&inner.idle_lock);
    while inner.queued.load(Ordering::Acquire) == 0
        && !(inner.shutdown.load(Ordering::Acquire) && inner.live.load(Ordering::Acquire) == 0)
    {
        guard = match inner.idle_signal.wait(guard) {
            Ok(waiting) => waiting,
            Err(poisoned) => poisoned.into_inner(),
        };
    }
}

fn worker_main(inner: Arc<Inner>, local: Worker<u64>, index: usize) {
    loop {
        if let Some(id) = take_next(&inner, &local, index) {
            run_job(&inner, id);
            continue;
        }
        if inner.shutdown.load(Ordering::Acquire) && inner.live.load(Ordering::Acquire) == 0 {
            break;
        }
        wait_for_work(&inner);
    }
    inner.active.fetch_sub(1, Ordering::AcqRel);
}

fn take_next(inner: &Inner, local: &Worker<u64>, index: usize) -> Option<u64> {
    loop {
        if let Some(id) = local.pop() {
            return Some(id);
        }
        for (offset, stealer) in inner.stealers.iter().enumerate() {
            if offset == index {
                continue;
            }
            if let Some(id) = steal(stealer) {
                return Some(id);
            }
        }
        match inner.injector.steal_batch_and_pop(local) {
            Steal::Success(id) => return Some(id),
            Steal::Retry => {}
            Steal::Empty => return None,
        }
    }
}

fn steal(stealer: &Stealer<u64>) -> Option<u64> {
    loop {
        match stealer.steal() {
            Steal::Success(id) => return Some(id),
            Steal::Retry => {}
            Steal::Empty => return None,
        }
    }
}

fn run_job(inner: &Inner, id: u64) {
    inner.queued.fetch_sub(1, Ordering::AcqRel);
    let Some(record) = lookup(inner, id) else {
        return;
    };
    let payload = lock(&record.state).payload.take();
    if let Some(job) = payload {
        let outcome = catch_unwind(AssertUnwindSafe(job));
        let _failed = outcome.is_err();
    }
    finish(inner, id, &record);
}

fn finish(inner: &Inner, id: u64, record: &Arc<Record>) {
    let (dependents, group, dependencies) = {
        let mut state = lock(&record.state);
        state.completed = true;
        (
            state.dependents.drain(..).collect::<Vec<_>>(),
            state.group,
            std::mem::take(&mut state.dependencies),
        )
    };
    // Publish the terminal state before waking dependents: a dependent can
    // run on another worker and retire this record before this thread
    // reaches the mark, leaving is_complete to miss the retired record.
    mark_completed(inner, id);
    for dependent in dependents {
        if let Some(dependent_record) = lookup(inner, dependent) {
            release(inner, dependent, &dependent_record);
        }
    }
    for dependency in dependencies {
        release_dependency(inner, dependency);
    }
    retire_unreferenced(inner, id, record);
    if let Some(group_id) = group {
        finish_group(inner, group_id);
    }
    settle(record);
    inner.live.fetch_sub(1, Ordering::AcqRel);
    notify(inner);
}

/// Publishes a record as fully finished: the payload ran, the dependencies it
/// held were released and its own record was retired, so waiting for the
/// settled flag is a barrier over the whole completion bookkeeping.
fn settle(record: &Arc<Record>) {
    lock(&record.state).settled = true;
    record.signal.notify_all();
}

fn release_dependency(inner: &Inner, id: u64) {
    let Some(record) = lookup(inner, id) else {
        return;
    };
    let retirable = {
        let mut state = lock(&record.state);
        state.pending_dependents = state.pending_dependents.saturating_sub(1);
        state.pending_dependents == 0 && state.completed
    };
    if retirable {
        lock(&inner.records).remove(&id);
    }
}

fn retire_unreferenced(inner: &Inner, id: u64, record: &Arc<Record>) {
    let unreferenced = lock(&record.state).pending_dependents == 0;
    if unreferenced {
        lock(&inner.records).remove(&id);
    }
}

fn finish_group(inner: &Inner, group_id: u64) {
    let Some(record) = lookup(inner, group_id) else {
        return;
    };
    let dependents = {
        let mut state = lock(&record.state);
        state.group_remaining = state.group_remaining.saturating_sub(1);
        if state.group_remaining > 0 {
            return;
        }
        state.completed = true;
        state.dependents.drain(..).collect::<Vec<_>>()
    };
    mark_completed(inner, group_id);
    for dependent in dependents {
        if let Some(dependent_record) = lookup(inner, dependent) {
            release(inner, dependent, &dependent_record);
        }
    }
    retire_unreferenced(inner, group_id, &record);
    settle(&record);
    notify(inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_parallel_for_batches_leave_no_record_behind() {
        let pool = JobSystem::new(2);
        let handle = pool.schedule_parallel_for(64, 8, |_, _| {}, &[]);
        pool.complete(handle);
        assert!(pool.is_complete(handle));
        assert_eq!(lock(&pool.inner.records).len(), 0);
    }

    #[test]
    fn a_scheduled_job_stays_resolvable_as_a_dependency() {
        let pool = JobSystem::new(2);
        let dependency = pool.schedule(|| {}, &[]);
        pool.complete(dependency);
        let dependent = pool.schedule(|| {}, &[dependency]);
        pool.complete(dependent);
        assert!(pool.is_complete(dependent));
    }

    #[test]
    fn completed_leaf_records_are_retired_so_the_record_map_stays_bounded() {
        let pool = JobSystem::new(4);
        let scheduled = 4_096;
        for _ in 0..scheduled {
            let dependency = pool.schedule(|| {}, &[]);
            let dependent = pool.schedule(|| {}, &[dependency]);
            pool.complete(dependency);
            pool.complete(dependent);
        }
        let records = lock(&pool.inner.records).len();
        assert_eq!(records, 0, "records map holds {records} entries");
    }

    #[test]
    fn a_completed_record_is_kept_while_a_pending_dependent_references_it() {
        let pool = JobSystem::new(2);
        let (sender, receiver) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel();
        let dependency = pool.schedule(
            move || {
                let _wait = released.recv();
            },
            &[],
        );
        let dependent = pool.schedule(
            move || {
                let _message = receiver.recv();
            },
            &[dependency],
        );
        let _released = release.send(());
        pool.complete(dependency);
        assert_eq!(lock(&pool.inner.records).len(), 2);
        let _sent = sender.send(());
        pool.complete(dependent);
        assert_eq!(lock(&pool.inner.records).len(), 0);
    }

    #[test]
    fn a_completed_handle_publishes_its_bookkeeping_before_returning() {
        let pool = JobSystem::new(4);
        let (dependency_release, dependency_rx) = std::sync::mpsc::channel();
        let (middle_release, middle_rx) = std::sync::mpsc::channel();
        let dependency = pool.schedule(
            move || {
                let _wait = dependency_rx.recv();
            },
            &[],
        );
        let middle = pool.schedule(
            move || {
                let _wait = middle_rx.recv();
            },
            &[dependency],
        );
        let middle_record = lock(&pool.inner.records).get(&middle.as_u64()).cloned();
        for _ in 0..4_096 {
            let _dependent = pool.schedule(|| {}, &[middle]);
        }
        let _dependency_released = dependency_release.send(());
        let _middle_released = middle_release.send(());
        while middle_record
            .as_ref()
            .is_some_and(|record| !lock(&record.state).completed)
        {
            thread::yield_now();
        }
        pool.complete(middle);
        assert!(
            !lock(&pool.inner.records).contains_key(&dependency.as_u64()),
            "the completed handle returned before its dependency record was released"
        );
    }

    #[test]
    fn inline_jobs_run_on_the_calling_thread() {
        let pool = JobSystem::new_inline();
        let expected = thread::current().id();
        let observed = Arc::new(Mutex::new(None));
        let recorder = Arc::clone(&observed);
        let handle = pool.schedule(
            move || {
                *lock(&recorder) = Some(thread::current().id());
            },
            &[],
        );
        pool.complete(handle);
        assert_eq!(*lock(&observed), Some(expected));
        assert!(pool.is_complete(handle));
    }

    #[test]
    fn inline_dependent_job_observes_its_dependency_completed() {
        let pool = JobSystem::new_inline();
        let dependency_ran = Arc::new(AtomicBool::new(false));
        let violations = Arc::new(AtomicUsize::new(0));
        let flag = Arc::clone(&dependency_ran);
        let dependency = pool.schedule(
            move || {
                flag.store(true, Ordering::SeqCst);
            },
            &[],
        );
        let observed = Arc::clone(&dependency_ran);
        let counter = Arc::clone(&violations);
        let dependent = pool.schedule(
            move || {
                if !observed.load(Ordering::SeqCst) {
                    counter.fetch_add(1, Ordering::SeqCst);
                }
            },
            &[dependency],
        );
        pool.complete(dependent);
        assert_eq!(violations.load(Ordering::SeqCst), 0);
        assert!(pool.is_complete(dependency));
        assert!(pool.is_complete(dependent));
    }

    #[test]
    fn inline_parallel_for_covers_the_full_range_on_the_calling_thread() {
        let pool = JobSystem::new_inline();
        let seen = Arc::new(Mutex::new(Vec::<i64>::new()));
        let recorder = Arc::clone(&seen);
        let handle = pool.schedule_parallel_for(
            10,
            3,
            move |start, count| {
                let mut entries = lock(&recorder);
                for index in start..start + count {
                    entries.push(index);
                }
            },
            &[],
        );
        pool.complete(handle);
        let mut entries = lock(&seen).clone();
        entries.sort_unstable();
        assert_eq!(entries, (0..10).collect::<Vec<i64>>());
    }

    #[test]
    fn inline_parallel_for_runs_every_batch_on_the_calling_thread() {
        let pool = JobSystem::new_inline();
        let expected = thread::current().id();
        let threads = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&threads);
        let handle = pool.schedule_parallel_for(
            10,
            3,
            move |_start, _count| {
                lock(&recorder).push(thread::current().id());
            },
            &[],
        );
        pool.complete(handle);
        let entries = lock(&threads).clone();
        assert_eq!(entries.len(), 4);
        assert!(entries.iter().all(|id| *id == expected));
    }

    #[test]
    fn inline_schedule_rejects_an_unknown_dependency() {
        let pool = JobSystem::new_inline();
        let handle = pool.schedule(|| {}, &[JobHandle::from_u64(4_242)]);
        assert!(!handle.is_valid());
        assert_eq!(handle.as_u64(), 0);
    }

    #[test]
    fn inline_system_reports_no_worker_threads() {
        let pool = JobSystem::new_inline();
        assert_eq!(pool.active_workers(), 0);
    }
}
