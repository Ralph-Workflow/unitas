use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{
    AudioBuffer, AudioContext, AudioContextState, AudioProcessingEvent, Event, ScriptProcessorNode,
};

use crate::ring::{PushReport, SampleRing};
use crate::{AudioError, OUTPUT_CHANNELS};

/// The frames the ring holds before the producer waits for the consumer.
pub const DEFAULT_CAPACITY_FRAMES: usize = 4096;

/// The block the browser renders per audio callback.
pub const SCRIPT_BLOCK_FRAMES: u32 = 512;

/// The events that count as the user gesture the autoplay policy waits for.
const GESTURE_EVENTS: [&str; 2] = ["pointerdown", "keydown"];

/// The lock-free handoff the browser callback pulls its frames from.
#[derive(Debug)]
pub struct WebHandoff {
    ring: Arc<SampleRing>,
}

impl WebHandoff {
    pub fn new(capacity_frames: usize) -> Self {
        Self {
            ring: Arc::new(SampleRing::new(capacity_frames)),
        }
    }

    pub fn push(&self, interleaved: &[f32]) -> PushReport {
        self.ring.push(interleaved)
    }

    pub fn fill(&self, out: &mut [f32]) -> usize {
        self.ring.fill(out)
    }

    pub fn pending_frames(&self) -> usize {
        self.ring.pending_frames()
    }

    pub fn accepted_frames(&self) -> u64 {
        self.ring.accepted_frames()
    }

    pub fn dropped_frames(&self) -> u64 {
        self.ring.dropped_frames()
    }

    pub fn drained_frames(&self) -> u64 {
        self.ring.drained_frames()
    }
}

/// The scratch the browser callback renders into. Every buffer is allocated
/// once, so the callback allocates nothing while it runs.
struct BlockState {
    ring: Arc<SampleRing>,
    interleaved: Vec<f32>,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl BlockState {
    fn new(ring: Arc<SampleRing>, frames: usize) -> Self {
        Self {
            ring,
            interleaved: vec![0.0; frames * OUTPUT_CHANNELS],
            left: vec![0.0; frames],
            right: vec![0.0; frames],
        }
    }

    /// Splits the interleaved frames the ring holds into the two channels.
    fn fill_channels(&mut self) {
        let frames = self.left.len();
        let _ = self.ring.fill(&mut self.interleaved);
        for frame in 0..frames {
            self.left[frame] = self.interleaved[frame * OUTPUT_CHANNELS];
            self.right[frame] = self.interleaved[frame * OUTPUT_CHANNELS + 1];
        }
    }

    fn render(&mut self, buffer: &AudioBuffer) {
        self.fill_channels();
        let _ = buffer.copy_to_channel(&self.left, 0);
        let _ = buffer.copy_to_channel(&self.right, 1);
    }
}

/// The browser audio output: a Web Audio context whose callback pulls the
/// frames the mixer produced from the lock-free ring.
#[derive(Debug)]
pub struct WebAudioOutput {
    context: AudioContext,
    _node: ScriptProcessorNode,
    handoff: WebHandoff,
    sample_rate: u32,
}

impl WebAudioOutput {
    pub fn start() -> Result<Self, AudioError> {
        Self::start_with_capacity(DEFAULT_CAPACITY_FRAMES)
    }

    pub fn start_with_capacity(capacity_frames: usize) -> Result<Self, AudioError> {
        let context = AudioContext::new().map_err(|error| AudioError::Device(describe(&error)))?;
        let sample_rate = context.sample_rate();
        let handoff = WebHandoff::new(capacity_frames);
        let frames = SCRIPT_BLOCK_FRAMES as usize;
        let node = context
            .create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(
                SCRIPT_BLOCK_FRAMES,
                OUTPUT_CHANNELS as u32,
                OUTPUT_CHANNELS as u32,
            )
            .map_err(|error| AudioError::Device(describe(&error)))?;
        let state = Rc::new(RefCell::new(BlockState::new(
            Arc::clone(&handoff.ring),
            frames,
        )));
        // Emscripten unwinds panics, so wasm-bindgen demands unwind safety; the
        // audio state machine never observes a poisoned borrow, so the captured
        // Rc/RefCell state is unwound safely by construction.
        let state = std::panic::AssertUnwindSafe(state);
        let callback =
            Closure::wrap_assert_unwind_safe(Box::new(move |event: AudioProcessingEvent| {
                let Ok(mut state) = state.try_borrow_mut() else {
                    return;
                };
                let Ok(buffer) = event.output_buffer() else {
                    return;
                };
                state.render(&buffer);
            })
                as Box<dyn FnMut(AudioProcessingEvent)>);
        let function: js_sys::Function = callback.into_js_value().unchecked_into();
        node.set_onaudioprocess(Some(&function));
        node.connect_with_audio_node(&context.destination())
            .map_err(|error| AudioError::Device(describe(&error)))?;
        register_gesture_resume(&context);
        Ok(Self {
            context,
            _node: node,
            handoff,
            sample_rate: sample_rate.max(0.0) as u32,
        })
    }

    pub fn push_mixed(&self, interleaved: &[f32]) -> PushReport {
        self.handoff.push(interleaved)
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn pending_frames(&self) -> usize {
        self.handoff.pending_frames()
    }

    pub fn accepted_frames(&self) -> u64 {
        self.handoff.accepted_frames()
    }

    pub fn dropped_frames(&self) -> u64 {
        self.handoff.dropped_frames()
    }

    pub fn drained_frames(&self) -> u64 {
        self.handoff.drained_frames()
    }

    /// Whether the context runs. A context the autoplay policy suspended only
    /// runs after the first user gesture resumed it.
    pub fn is_running(&self) -> bool {
        self.context.state() == AudioContextState::Running
    }
}

/// Resumes the context the first time the page sees a user gesture, which is
/// what the browser autoplay policy asks for. The listener stays registered,
/// so a resume the browser refused before the page was activated is retried
/// on the next gesture.
fn register_gesture_resume(context: &AudioContext) {
    let Some(window) = web_sys::window() else {
        return;
    };
    for name in GESTURE_EVENTS {
        let context = context.clone();
        let context = std::panic::AssertUnwindSafe(context);
        let callback = Closure::wrap_assert_unwind_safe(Box::new(move |_event: Event| {
            resume_context(&context);
        }) as Box<dyn FnMut(Event)>);
        let function: js_sys::Function = callback.into_js_value().unchecked_into();
        let _ = window.add_event_listener_with_callback_and_bool(name, &function, false);
    }
}

fn resume_context(context: &AudioContext) {
    if context.state() == AudioContextState::Running {
        return;
    }
    let Ok(promise) = context.resume() else {
        return;
    };
    spawn_local(async move {
        let _ = JsFuture::from(promise).await;
    });
}

fn describe(error: &wasm_bindgen::JsValue) -> String {
    match error.as_string() {
        Some(text) => text,
        None => format!("{error:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_web_handoff_drains_exactly_the_frames_the_producer_pushed() {
        let handoff = WebHandoff::new(8);
        handoff.push(&[0.25, -0.25, 0.5, -0.5]);
        let mut out = vec![9.0f32; 8];
        let frames = handoff.fill(&mut out);
        assert_eq!(frames, 2);
        assert_eq!(out, vec![0.25, -0.25, 0.5, -0.5, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(handoff.pending_frames(), 0);
        assert_eq!(handoff.drained_frames(), 2);
    }

    #[test]
    fn the_web_handoff_counts_the_frames_a_full_ring_drops() {
        let handoff = WebHandoff::new(2);
        handoff.push(&[1.0, 1.0, 2.0, 2.0]);
        let report = handoff.push(&[3.0, 3.0]);
        assert_eq!(report.accepted_frames, 0);
        assert_eq!(report.dropped_frames, 1);
        assert_eq!(handoff.dropped_frames(), 1);
    }

    #[test]
    fn the_block_state_splits_the_interleaved_frames_into_the_two_channels() {
        let handoff = WebHandoff::new(8);
        handoff.push(&[0.25, -0.25, 0.5, -0.5]);
        let mut state = BlockState::new(Arc::clone(&handoff.ring), 4);
        state.fill_channels();
        assert_eq!(state.left, vec![0.25, 0.5, 0.0, 0.0]);
        assert_eq!(state.right, vec![-0.25, -0.5, 0.0, 0.0]);
    }
}
