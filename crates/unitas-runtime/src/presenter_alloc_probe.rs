use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use unitas_audio::{AudioClip, AudioMixerGroup};
use unitas_core::EntityId;

use crate::Runtime;
use crate::web_presenter::mix_web_frame_into_reused_buffer;

use super::mix_desktop_frame_into_reused_buffer;

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
    static REALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

struct CountingAlloc;

impl CountingAlloc {
    fn armed() -> bool {
        ARMED.try_with(|armed| armed.get()).unwrap_or(false)
    }

    fn count_allocations() {
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
    }

    fn count_reallocations() {
        let _ = REALLOCATIONS.try_with(|count| count.set(count.get() + 1));
    }
}

// SAFETY: CountingAlloc only observes allocation traffic when armed and
// otherwise delegates every GlobalAlloc method to the System allocator,
// so the contract of GlobalAlloc stays identical to System's.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if Self::armed() {
            Self::count_allocations();
        }
        // SAFETY: the caller passes a valid layout with a non-zero size.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller passes the pointer and layout this allocator
        // handed out.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if Self::armed() {
            Self::count_allocations();
        }
        // SAFETY: the caller passes a valid layout with a non-zero size.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if Self::armed() {
            Self::count_reallocations();
        }
        // SAFETY: the caller passes the pointer and layout this allocator
        // handed out.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAlloc = CountingAlloc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AllocEvents {
    allocations: u64,
    reallocations: u64,
}

impl AllocEvents {
    fn growth_events(&self) -> u64 {
        self.allocations + self.reallocations
    }
}

fn measure<T>(body: impl FnOnce() -> T) -> (T, AllocEvents) {
    ALLOCATIONS.with(|count| count.set(0));
    REALLOCATIONS.with(|count| count.set(0));
    ARMED.with(|armed| armed.set(true));
    let value = body();
    ARMED.with(|armed| armed.set(false));
    let events = AllocEvents {
        allocations: ALLOCATIONS.with(|count| count.get()),
        reallocations: REALLOCATIONS.with(|count| count.get()),
    };
    (value, events)
}

fn runtime_with_sfx_lowpass_tone() -> Result<Runtime, Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    runtime.audio_mut().set_device_sample_rate(8);
    let clip_id = runtime.audio_mut().register_clip(AudioClip::new(
        1,
        8,
        vec![0.25, 0.5, 0.75, 1.0, 0.25, 0.5, 0.75, 1.0],
    ));
    let entity = EntityId::new(7);
    runtime.audio_mut().ensure_source(entity);
    runtime.audio_mut().set_source_clip(entity, Some(clip_id));
    runtime
        .audio_mut()
        .set_source_group(entity, AudioMixerGroup::Sfx);
    runtime.audio_mut().play(entity, false);
    runtime.audio_mut().set_audio_deferred(false);
    Ok(runtime)
}

#[test]
fn the_probe_observes_a_known_allocation() {
    let (samples, events) = measure(|| vec![0.0f32; 64]);
    assert_eq!(samples.len(), 64);
    assert!(
        events.growth_events() >= 1,
        "the counting allocator must observe a known allocation, saw {events:?}"
    );
}

#[test]
fn the_desktop_producer_reuses_one_output_buffer() -> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = runtime_with_sfx_lowpass_tone()?;
    let sample_count = 4 * unitas_audio::OUTPUT_CHANNELS;
    let mut buffer: Vec<f32> = Vec::new();
    for _ in 0..4 {
        mix_desktop_frame_into_reused_buffer(&mut buffer, sample_count, &mut runtime);
    }
    assert_eq!(buffer.len(), sample_count);
    let mut per = Vec::new();
    for _ in 0..8 {
        let ((), events) = measure(|| {
            mix_desktop_frame_into_reused_buffer(&mut buffer, sample_count, &mut runtime);
        });
        per.push(events);
    }
    assert_eq!(
        per.iter().map(|e| e.growth_events()).sum::<u64>(),
        0,
        "a produced desktop frame must not allocate, per-call {per:?}"
    );
    Ok(())
}

#[test]
fn the_web_producer_reuses_one_output_buffer() -> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = runtime_with_sfx_lowpass_tone()?;
    let sample_count = 735 * unitas_audio::OUTPUT_CHANNELS;
    let mut buffer: Vec<f32> = Vec::new();
    mix_web_frame_into_reused_buffer(&mut buffer, sample_count, &mut runtime);
    assert!(
        buffer.iter().any(|sample| *sample != 0.0),
        "the produced frame must carry audio"
    );
    let ((), events) = measure(|| {
        for _ in 0..8 {
            mix_web_frame_into_reused_buffer(&mut buffer, sample_count, &mut runtime);
        }
    });
    assert_eq!(buffer.len(), sample_count);
    assert_eq!(
        events.allocations, 0,
        "a produced browser frame must not allocate a fresh output buffer, saw {events:?}"
    );
    assert_eq!(
        events.reallocations, 0,
        "a produced browser frame must not reallocate the output buffer, saw {events:?}"
    );
    Ok(())
}
