//! The frame-profiler capture surface the host control protocol drives.
//!
//! The capture state lives in the runtime's own profiler module, which stays
//! crate-private: the host reaches it through these safe methods instead of
//! naming the module across the crate boundary.

use crate::player_loop::abi_profiler;
use crate::runtime::Runtime;

impl Runtime {
    /// Starts a frame-profiler capture on this runtime image. The capture
    /// keeps the markers of the frames that follow until it is stopped.
    pub fn profiler_start_capture() {
        abi_profiler::start_capture();
    }

    /// Stops the frame-profiler capture and keeps its markers readable.
    pub fn profiler_stop_capture() {
        abi_profiler::stop_capture();
    }

    /// The captured marker tree in the byte form the managed bridge reads.
    pub fn profiler_capture_bytes() -> Vec<u8> {
        abi_profiler::capture_bytes()
    }
}
