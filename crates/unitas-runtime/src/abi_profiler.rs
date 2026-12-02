use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::time::Instant;

const CAPTURE_MAGIC: u32 = 0x5052_4643;
/// The capture layout the runtime writes: a magic, a version, the number of
/// markers the capture retains, the retention flags, the measured time the
/// retained tree no longer holds, the root duration and name, and then the
/// markers themselves.
const CAPTURE_VERSION: u32 = 2;
/// The header flag that tells the reader the capture dropped its retained
/// tree at least once.
const CAPTURE_FLAG_TRUNCATED: u32 = 1;
const ROOT_NAME: &str = "Capture";
const FRAME_NAME: &str = "Frame";

/// The markers a capture keeps before the retained tree is retired. The
/// retired spans stay in the accumulated total, so the measured time never
/// falls back when the tree is dropped.
pub const MAX_RETAINED_NODES: usize = 1024;

static RECORDING: AtomicBool = AtomicBool::new(false);
static CAPTURE: Mutex<Capture> = Mutex::new(Capture::new());

thread_local! {
    static STACK: RefCell<Vec<OpenMarker>> = const { RefCell::new(Vec::new()) };
}

macro_rules! ffi_export {
    (pub extern "C" fn $name:ident($($arg:ident : $arg_ty:ty),* $(,)?) $(-> $ret:ty)? $body:block) => {
        #[unsafe(export_name = stringify!($name))]
        pub extern "C" fn $name($($arg : $arg_ty),*) $(-> $ret)? {
            #[used]
            static KEEP: extern "C" fn($($arg_ty),*) $(-> $ret)? = $name;
            $body
        }
    };
}

struct MarkerNode {
    name: String,
    duration_ns: u64,
    /// The capture generation the marker belongs to. A capture that restarts
    /// retires the markers of the earlier one, and a marker of a retired
    /// generation never becomes the parent of a live one.
    generation: u64,
    children: Vec<usize>,
}

impl MarkerNode {
    const fn new() -> Self {
        Self {
            name: String::new(),
            duration_ns: 0,
            generation: 0,
            children: Vec::new(),
        }
    }
}

struct OpenMarker {
    index: usize,
    generation: u64,
    start: Instant,
}

struct Capture {
    recording: bool,
    /// The generation of the capture. A capture that restarts, or whose tree
    /// retires, moves to the next generation, so the markers of the earlier
    /// one never hold the tree of the later one.
    generation: u64,
    /// The frame markers of the capture, in the order the frames ran.
    frames: Vec<usize>,
    /// The markers of the capture that hang below no other marker: the
    /// frames, and any marker that ran outside one.
    roots: Vec<usize>,
    /// The frame the capture is recording, when one is open.
    current_frame: Option<usize>,
    root: MarkerNode,
    nodes: Vec<MarkerNode>,
    scratch: Vec<u8>,
    bytes: Vec<u8>,
    accumulated_ns: u64,
    truncated: bool,
}

impl Capture {
    const fn new() -> Self {
        Self {
            recording: false,
            generation: 0,
            frames: Vec::new(),
            roots: Vec::new(),
            current_frame: None,
            root: MarkerNode::new(),
            nodes: Vec::new(),
            scratch: Vec::new(),
            bytes: Vec::new(),
            accumulated_ns: 0,
            truncated: false,
        }
    }

    fn begin(&mut self, name: &str) -> Option<usize> {
        if !self.recording {
            return None;
        }
        self.retire_if_needed();
        let index = self.nodes.len();
        self.nodes.push(MarkerNode {
            name: name.to_string(),
            duration_ns: 0,
            generation: self.generation,
            children: Vec::new(),
        });
        if let Some(parent) = self.parent_index()
            && let Some(node) = self.nodes.get_mut(parent)
        {
            node.children.push(index);
        } else {
            self.roots.push(index);
        }
        let start = Instant::now();
        let generation = self.generation;
        STACK.with(|stack| {
            stack.borrow_mut().push(OpenMarker {
                index,
                generation,
                start,
            });
        });
        Some(index)
    }

    /// Opens the marker that holds one frame of the player loop. The frame
    /// is a root of the capture: the capture reads its frames from the frame
    /// markers, so a marker that ran outside a frame is never one of them.
    fn begin_frame(&mut self) -> Option<usize> {
        if !self.recording {
            return None;
        }
        self.retire_if_needed();
        let index = self.nodes.len();
        self.nodes.push(MarkerNode {
            name: FRAME_NAME.to_string(),
            duration_ns: 0,
            generation: self.generation,
            children: Vec::new(),
        });
        self.frames.push(index);
        self.roots.push(index);
        self.current_frame = Some(index);
        let start = Instant::now();
        let generation = self.generation;
        STACK.with(|stack| {
            stack.borrow_mut().push(OpenMarker {
                index,
                generation,
                start,
            });
        });
        Some(index)
    }

    /// The marker a new marker hangs below: the open marker of this capture
    /// when one is open, and otherwise the frame the capture is recording.
    fn parent_index(&self) -> Option<usize> {
        let open = STACK.with(|stack| {
            stack
                .borrow()
                .iter()
                .rev()
                .find(|open| open.generation == self.generation)
                .map(|open| open.index)
        });
        open.or(self.current_frame)
    }

    fn end(&mut self, index: usize) {
        if self.nodes.get(index).map(|node| node.generation) != Some(self.generation) {
            return;
        }
        let elapsed = STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            let mut elapsed = None;
            while let Some(open) = stack.pop() {
                if open.generation != self.generation {
                    continue;
                }
                if open.index == index {
                    elapsed = Some(open.start.elapsed().as_nanos());
                    break;
                }
            }
            elapsed
        });
        if let Some(elapsed) = elapsed
            && let Some(node) = self.nodes.get_mut(index)
        {
            node.duration_ns = u64::try_from(elapsed).unwrap_or(u64::MAX);
        }
        self.retire_if_needed();
    }

    /// Closes the frame marker a frame opened.
    fn end_frame(&mut self, index: usize) {
        self.end(index);
        if self.current_frame == Some(index) {
            self.current_frame = None;
        }
    }

    fn end_top(&mut self) {
        let closed = STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            let mut closed = None;
            while let Some(open) = stack.pop() {
                if open.generation != self.generation {
                    continue;
                }
                closed = Some((open.index, open.start.elapsed().as_nanos()));
                break;
            }
            closed
        });
        if let Some((index, elapsed)) = closed
            && let Some(node) = self.nodes.get_mut(index)
        {
            node.duration_ns = u64::try_from(elapsed).unwrap_or(u64::MAX);
        }
        self.retire_if_needed();
    }

    /// The markers still held by the capture.
    fn retained_total_ns(&self) -> u64 {
        self.roots
            .iter()
            .filter_map(|index| self.nodes.get(*index))
            .fold(0u64, |total, node| total.saturating_add(node.duration_ns))
    }

    /// Drops the retained tree when it outgrows its bound and keeps the
    /// measured time in the accumulated total. The tree is only dropped
    /// while no marker is open, so an open span never loses its timing.
    fn retire_if_needed(&mut self) {
        if self.nodes.len() < MAX_RETAINED_NODES || !Self::no_open_marker() {
            return;
        }
        self.accumulated_ns = self.accumulated_ns.saturating_add(self.retained_total_ns());
        self.truncated = true;
        self.generation = self.generation.wrapping_add(1);
        self.root = MarkerNode::new();
        self.root.name = ROOT_NAME.to_string();
        self.frames.clear();
        self.roots.clear();
        self.current_frame = None;
        self.nodes.clear();
        self.bytes.clear();
    }

    fn no_open_marker() -> bool {
        STACK.with(|stack| stack.borrow().is_empty())
    }

    fn write(&self, index: usize, depth: u32, bytes: &mut Vec<u8>) {
        let Some(marker) = self.nodes.get(index) else {
            return;
        };
        bytes.extend_from_slice(&depth.to_le_bytes());
        bytes.extend_from_slice(&marker.duration_ns.to_le_bytes());
        let name = marker.name.as_bytes();
        bytes.extend_from_slice(&u32::try_from(name.len()).unwrap_or(0).to_le_bytes());
        bytes.extend_from_slice(name);
        for child in &marker.children {
            self.write(*child, depth + 1, bytes);
        }
    }

    /// The header flags of the capture. The truncation flag tells the reader
    /// that the capture dropped its retained tree, so a reader can tell a
    /// complete capture from a truncated one.
    fn flags(&self) -> u32 {
        if self.truncated {
            CAPTURE_FLAG_TRUNCATED
        } else {
            0
        }
    }

    fn serialize(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&CAPTURE_MAGIC.to_le_bytes());
        bytes.extend_from_slice(&CAPTURE_VERSION.to_le_bytes());
        bytes.extend_from_slice(&u32::try_from(self.nodes.len()).unwrap_or(0).to_le_bytes());
        bytes.extend_from_slice(&self.flags().to_le_bytes());
        bytes.extend_from_slice(&self.accumulated_ns.to_le_bytes());
        bytes.extend_from_slice(&self.root.duration_ns.to_le_bytes());
        let name = self.root.name.as_bytes();
        bytes.extend_from_slice(&u32::try_from(name.len()).unwrap_or(0).to_le_bytes());
        bytes.extend_from_slice(name);
        for frame in &self.frames {
            self.write(*frame, 1, &mut bytes);
        }
        bytes
    }

    /// The completed top-level spans in milliseconds. The top-level spans do
    /// not overlap, so their sum is the captured time.
    fn total_ms(&self) -> f64 {
        let nanoseconds = self.accumulated_ns.saturating_add(self.retained_total_ns());
        nanoseconds as f64 / 1_000_000.0
    }
}

fn with_capture<T>(action: impl FnOnce(&mut Capture) -> T) -> Option<T> {
    let mut guard = CAPTURE.lock().ok()?;
    Some(action(&mut guard))
}

/// Whether a capture is running, so the player loop can skip its timing work.
pub fn recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

/// Opens the marker that holds one frame of the player loop.
pub fn begin_frame() -> Option<usize> {
    if !recording() {
        return None;
    }
    with_capture(|capture| capture.begin_frame()).flatten()
}

/// Closes the marker [`begin_frame`] opened.
pub fn end_frame(marker: Option<usize>) {
    let Some(index) = marker else {
        return;
    };
    with_capture(|capture| capture.end_frame(index));
}

/// Opens the marker that holds one player loop phase.
pub fn begin_phase(name: &str) -> Option<usize> {
    if !recording() {
        return None;
    }
    with_capture(|capture| capture.begin(name)).flatten()
}

/// Closes the marker [`begin_phase`] opened.
pub fn end_phase(marker: Option<usize>) {
    let Some(index) = marker else {
        return;
    };
    with_capture(|capture| capture.end(index));
}

/// Starts a capture, dropping the markers of an earlier one. The capture
/// starts a new measurement, so the accumulated total begins at zero.
pub fn start_capture() {
    with_capture(|capture| {
        capture.recording = true;
        capture.generation = capture.generation.wrapping_add(1);
        capture.root = MarkerNode::new();
        capture.root.name = ROOT_NAME.to_string();
        capture.frames.clear();
        capture.roots.clear();
        capture.current_frame = None;
        capture.nodes.clear();
        capture.scratch.clear();
        capture.bytes.clear();
        capture.accumulated_ns = 0;
        capture.truncated = false;
    });
    RECORDING.store(true, Ordering::Relaxed);
}

/// Stops the capture, keeping its markers readable.
pub fn stop_capture() {
    RECORDING.store(false, Ordering::Relaxed);
    with_capture(|capture| {
        capture.recording = false;
    });
}

/// The captured marker tree in the byte form the managed bridge reads.
pub fn capture_bytes() -> Vec<u8> {
    with_capture(|capture| capture.serialize()).unwrap_or_default()
}

/// The captured time in milliseconds, summed over the completed spans the
/// capture ABIs record.
pub fn total_ms() -> f64 {
    with_capture(|capture| capture.total_ms()).unwrap_or(0.0)
}

/// The markers the capture still holds.
#[cfg(test)]
pub fn retained_nodes() -> usize {
    with_capture(|capture| capture.nodes.len()).unwrap_or(0)
}

fn read_scratch(address: u64, length: u64) -> Option<String> {
    let capture = CAPTURE.lock().ok()?;
    let start = usize::try_from(address).ok()?;
    let len = usize::try_from(length).ok()?;
    let base = capture.scratch.as_ptr() as usize;
    let offset = start.checked_sub(base)?;
    let end = offset.checked_add(len)?;
    if end > capture.scratch.len() {
        return None;
    }
    String::from_utf8(capture.scratch[offset..end].to_vec()).ok()
}

ffi_export! {
pub extern "C" fn unitas_runtime_profiler_start_capture() -> i32 {
    start_capture();
    0
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_profiler_stop_capture() -> i32 {
    stop_capture();
    0
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_profiler_capture_size() -> u64 {
    let bytes = capture_bytes();
    let mut capture = match CAPTURE.lock() {
        Ok(capture) => capture,
        Err(_) => return 0,
    };
    capture.bytes.clear();
    capture.bytes.extend_from_slice(&bytes);
    u64::try_from(capture.bytes.len()).unwrap_or(0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_profiler_capture_buffer(capacity: u64) -> usize {
    let cap = match usize::try_from(capacity) {
        Ok(value) => value,
        Err(_) => return 0,
    };
    if cap == 0 {
        return 0;
    }
    let mut capture = match CAPTURE.lock() {
        Ok(capture) => capture,
        Err(_) => return 0,
    };
    if capture.bytes.len() < cap {
        capture.bytes.resize(cap, 0);
    }
    capture.bytes.as_ptr() as usize
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_profiler_scratch_buffer(capacity: u64) -> usize {
    let cap = match usize::try_from(capacity) {
        Ok(value) => value,
        Err(_) => return 0,
    };
    if cap == 0 {
        return 0;
    }
    let mut capture = match CAPTURE.lock() {
        Ok(capture) => capture,
        Err(_) => return 0,
    };
    if capture.scratch.len() < cap {
        capture.scratch.resize(cap, 0);
    }
    capture.scratch.as_ptr() as usize
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_profiler_begin_sample(address: u64, length: u64) -> i32 {
    let Some(name) = read_scratch(address, length) else {
        return -2;
    };
    with_capture(|capture| {
        capture.begin(&name);
    });
    0
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_profiler_end_sample() -> i32 {
    with_capture(|capture| {
        capture.end_top();
    });
    0
}
}

ffi_export! {
// The capture store is process-wide, so the handle names the runtime that
// reads the total and the value comes from the store the capture ABIs read.
pub extern "C" fn unitas_runtime_profiler_total_ms(_handle: u64) -> f64 {
    total_ms()
}
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use crate::player_loop::{
        EARLY_UPDATE, FIXED_UPDATE, INITIALIZATION, POST_LATE_UPDATE, PRE_LATE_UPDATE, PRE_UPDATE,
        UPDATE,
    };
    use crate::runtime::Runtime;

    use super::{
        CAPTURE_MAGIC, CAPTURE_VERSION, Capture, FRAME_NAME, MAX_RETAINED_NODES, MarkerNode,
        begin_frame, begin_phase, capture_bytes, end_frame, end_phase, retained_nodes,
        start_capture, stop_capture, total_ms, with_capture,
    };

    /// The header flag bit that tells the reader the capture dropped its tree.
    const TRUNCATED_FLAG: u32 = 1;

    static RUN_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn a_tick_records_the_player_loop_phases_in_order() -> Result<(), Box<dyn std::error::Error>> {
        let _guard = RUN_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut runtime = Runtime::new()?;
        runtime.tick(0.02)?;
        start_capture();
        runtime.tick(0.02)?;
        stop_capture();
        let bytes = capture_bytes();
        let frames = parse_frames(&bytes);
        let expected = [
            INITIALIZATION,
            EARLY_UPDATE,
            FIXED_UPDATE,
            PRE_UPDATE,
            UPDATE,
            PRE_LATE_UPDATE,
            POST_LATE_UPDATE,
        ];
        let recorded = frames.iter().any(|frame| {
            frame.len() == expected.len()
                && frame
                    .iter()
                    .zip(expected)
                    .all(|(name, phase)| name == phase)
        });
        assert!(recorded, "the tick recorded the Unity phases in order");
        Ok(())
    }

    #[test]
    fn the_profiler_total_is_zero_without_completed_spans() {
        let _guard = RUN_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        with_capture(|capture| {
            capture.recording = false;
            capture.root = MarkerNode::new();
            capture.nodes.clear();
            capture.accumulated_ns = 0;
        });
        assert_eq!(total_ms(), 0.0);
    }

    #[test]
    fn a_capture_without_spans_reports_no_measured_time() {
        let capture = Capture::new();
        assert_eq!(capture.total_ms(), 0.0);
        assert!(capture.nodes.is_empty());
    }

    #[test]
    fn the_capture_keeps_its_total_while_its_retained_tree_stays_bounded() {
        let mut capture = Capture::new();
        capture.recording = true;
        let mut previous = capture.total_ms();
        assert_eq!(previous, 0.0);
        for _ in 0..(MAX_RETAINED_NODES + 64) {
            let marker = capture.begin("Span");
            std::thread::sleep(Duration::from_micros(20));
            capture.end(marker.unwrap_or(0));
            let current = capture.total_ms();
            assert!(
                current >= previous,
                "the measured total stays monotonic across completed spans"
            );
            previous = current;
        }
        assert!(previous > 0.0);
        assert!(capture.nodes.len() <= MAX_RETAINED_NODES);
        assert!(
            capture.accumulated_ns > 0,
            "the retired tree kept its measured time in the accumulated total"
        );
    }

    #[test]
    fn a_long_capture_discloses_the_truncation_of_its_retained_tree() {
        let mut capture = Capture::new();
        capture.recording = true;
        for _ in 0..(MAX_RETAINED_NODES + 64) {
            let marker = capture.begin("Span");
            std::thread::sleep(Duration::from_micros(1));
            capture.end(marker.unwrap_or(0));
        }
        let header = read_capture_header(&capture.serialize());
        assert!(
            header.truncated,
            "a capture that dropped its retained tree says so"
        );
        assert_eq!(
            header.retained_nodes, 64,
            "the capture reports the markers it still holds"
        );
        assert!(
            header.retained_nodes < MAX_RETAINED_NODES,
            "the retained tree stays smaller than its bound"
        );
        assert!(
            header.dropped_ns > 0,
            "the capture reports the measured time its tree no longer holds"
        );
    }

    #[test]
    fn repeated_ticks_keep_a_monotonic_total_and_a_bounded_tree()
    -> Result<(), Box<dyn std::error::Error>> {
        let _guard = RUN_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut runtime = Runtime::new()?;
        start_capture();
        let mut previous = total_ms();
        // Enough ticks that the retained tree must retire at least once.
        for _ in 0..200 {
            runtime.tick(0.02)?;
            let current = total_ms();
            assert!(
                current >= previous,
                "nativeProfilerMs stays monotonic across ticks"
            );
            previous = current;
            assert!(
                retained_nodes() <= MAX_RETAINED_NODES,
                "retained capture detail stays bounded while recording"
            );
        }
        stop_capture();
        assert!(previous > 0.0);
        assert!(retained_nodes() <= MAX_RETAINED_NODES);
        Ok(())
    }

    #[test]
    fn the_profiler_total_sums_the_completed_spans() {
        let _guard = RUN_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        start_capture();
        let marker = begin_phase("Span");
        std::thread::sleep(Duration::from_millis(2));
        end_phase(marker);
        stop_capture();
        assert!(total_ms() > 0.0);
    }

    #[test]
    fn a_capture_holds_the_frames_it_ran_and_never_a_marker_that_ran_outside_one() {
        let _guard = RUN_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        start_capture();
        let frame = begin_frame();
        let phase = begin_phase(PRE_UPDATE);
        end_phase(phase);
        end_frame(frame);
        stop_capture();
        assert_eq!(
            depth_one_names(&capture_bytes()),
            vec![String::from(FRAME_NAME)],
            "the capture holds the frame it recorded"
        );
        // A marker that ran outside a frame is not a frame of the capture.
        start_capture();
        let outside = begin_phase(PRE_UPDATE);
        end_phase(outside);
        stop_capture();
        assert!(
            depth_one_names(&capture_bytes()).is_empty(),
            "a marker that ran outside a frame never becomes a capture frame"
        );
    }

    /// The names of the markers the capture holds at its first level, the
    /// way a reader of the capture reads them.
    fn depth_one_names(bytes: &[u8]) -> Vec<String> {
        let mut cursor = read_capture_header(bytes).markers_at;
        let mut names = Vec::new();
        while cursor < bytes.len() {
            let Some(depth) = read_u32(bytes, &mut cursor) else {
                break;
            };
            let Some(_duration) = read_u64(bytes, &mut cursor) else {
                break;
            };
            let Some(name) = read_string(bytes, &mut cursor) else {
                break;
            };
            if depth == 1 {
                names.push(name);
            }
        }
        names
    }

    /// The header a capture carries about its own retention.
    struct CaptureHeader {
        truncated: bool,
        retained_nodes: usize,
        dropped_ns: u64,
        /// The offset the markers start at, after the root name.
        markers_at: usize,
    }

    /// Reads the header of a capture the way the readers of the capture do.
    fn read_capture_header(bytes: &[u8]) -> CaptureHeader {
        let mut cursor = 0usize;
        // A capture carries a magic and a version: a reader refuses a buffer
        // that is not one of ours instead of reading it as markers.
        assert_eq!(read_u32(bytes, &mut cursor), Some(CAPTURE_MAGIC));
        assert_eq!(read_u32(bytes, &mut cursor), Some(CAPTURE_VERSION));
        let retained_nodes = read_u32(bytes, &mut cursor).unwrap_or(0) as usize;
        let flags = read_u32(bytes, &mut cursor).unwrap_or(0);
        let dropped_ns = read_u64(bytes, &mut cursor).unwrap_or(0);
        let _root_duration = read_u64(bytes, &mut cursor).unwrap_or(0);
        let _root_name = read_string(bytes, &mut cursor).unwrap_or_default();
        CaptureHeader {
            truncated: flags & TRUNCATED_FLAG != 0,
            retained_nodes,
            dropped_ns,
            markers_at: cursor,
        }
    }

    fn parse_frames(bytes: &[u8]) -> Vec<Vec<String>> {
        let mut cursor = read_capture_header(bytes).markers_at;
        let mut frames: Vec<Vec<String>> = Vec::new();
        while cursor < bytes.len() {
            let Some(depth) = read_u32(bytes, &mut cursor) else {
                break;
            };
            let Some(_duration) = read_u64(bytes, &mut cursor) else {
                break;
            };
            let Some(name) = read_string(bytes, &mut cursor) else {
                break;
            };
            match depth {
                1 => frames.push(Vec::new()),
                2 => {
                    if let Some(frame) = frames.last_mut() {
                        frame.push(name);
                    }
                }
                _ => {}
            }
        }
        frames
    }

    fn read_u32(bytes: &[u8], cursor: &mut usize) -> Option<u32> {
        let end = cursor.checked_add(4)?;
        let raw = bytes.get(*cursor..end)?;
        *cursor = end;
        Some(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }

    fn read_u64(bytes: &[u8], cursor: &mut usize) -> Option<u64> {
        let end = cursor.checked_add(8)?;
        let raw = bytes.get(*cursor..end)?;
        *cursor = end;
        let mut value = [0u8; 8];
        value.copy_from_slice(raw);
        Some(u64::from_le_bytes(value))
    }

    fn read_string(bytes: &[u8], cursor: &mut usize) -> Option<String> {
        let length = read_u32(bytes, cursor)? as usize;
        let end = cursor.checked_add(length)?;
        let raw = bytes.get(*cursor..end)?;
        *cursor = end;
        String::from_utf8(raw.to_vec()).ok()
    }
}
