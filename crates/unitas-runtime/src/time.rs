#[cfg(not(target_arch = "wasm32"))]
pub type Instant = std::time::Instant;

#[cfg(target_os = "emscripten")]
pub type Instant = std::time::Instant;

// The wasm32-unknown-unknown arm is an owed stub: std has no clock on that
// target, so its Instant stays zero-valued. Emscripten links std, so its
// Instant measures real elapsed time.
#[cfg(all(target_arch = "wasm32", not(target_os = "emscripten")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant;

#[cfg(all(target_arch = "wasm32", not(target_os = "emscripten")))]
impl Instant {
    pub fn now() -> Self {
        Self
    }

    pub fn elapsed(&self) -> std::time::Duration {
        self.duration_since(*self)
    }

    pub fn duration_since(&self, _earlier: Self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

#[cfg(all(target_arch = "wasm32", not(target_os = "emscripten")))]
impl std::ops::Add<std::time::Duration> for Instant {
    type Output = Instant;

    fn add(self, _rhs: std::time::Duration) -> Instant {
        self
    }
}
