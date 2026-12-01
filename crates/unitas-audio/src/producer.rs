/// Holds several hundred milliseconds of mixed audio so a slow rendered frame
/// cannot empty the device handoff before the next mix rebuilds it.
pub const DEFAULT_CAPACITY_FRAMES: usize = 96000;

/// The audio the handoff must hold before the device starts. The device
/// callback drains the ring as fast as the hardware consumes it while the
/// producer only pushes once per rendered frame (~17 ms at 56 FPS). A few
/// tens of milliseconds of slack is a single game frame; under host load the
/// ring empties before the next mix and real starvation is counted. Hold
/// several frame intervals of audio before `play()` so the handoff survives
/// jitter between mixes without weakening underflow accounting.
pub const START_BUFFER_MILLIS: u32 = 1000;

pub fn start_buffer_frames(sample_rate: u32) -> usize {
    let rate = usize::try_from(sample_rate).unwrap_or(1);
    (rate * START_BUFFER_MILLIS as usize / 1000).max(1)
}

pub fn device_producer_frames(
    sample_rate: u32,
    delta_seconds: f64,
    wall_elapsed_seconds: f64,
    frames_pushed: u64,
    pending_frames: usize,
    capacity_frames: usize,
) -> usize {
    let capacity_frames = capacity_frames.max(1);
    let rate = f64::from(sample_rate.max(1));
    let dt = if delta_seconds.is_finite() && delta_seconds > 0.0 {
        delta_seconds
    } else {
        1.0 / 60.0
    };
    let wall_elapsed = if wall_elapsed_seconds.is_finite() && wall_elapsed_seconds > 0.0 {
        wall_elapsed_seconds
    } else {
        0.0
    };
    let wall_target = (wall_elapsed * rate).ceil() as u64;
    let owed = wall_target.saturating_sub(frames_pushed);
    let dt_frames = ((dt * rate).round() as u64).clamp(1, capacity_frames as u64);
    let lead = start_buffer_frames(sample_rate).min(capacity_frames) as u64;
    let refill = lead.saturating_sub(pending_frames as u64);
    // Cap by free handoff space (leave one slot like the device push path).
    // Mixing more than the ring can accept advances one-shots and music into
    // samples that are then truncated before push — the chime plays in the
    // mixer clock but never reaches the device, and the discarded catch-up
    // work starves the next callback window.
    let free = capacity_frames
        .saturating_sub(pending_frames)
        .saturating_sub(1) as u64;
    owed.max(dt_frames)
        .max(refill)
        .min(capacity_frames as u64)
        .min(free) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_producer_frames_pays_wall_clock_debt_beyond_fixed_dt() {
        let sample_rate = 48_000u32;
        let fixed_dt = 1.0 / 60.0;
        let wall_fps = 56.7f64;
        let video_frames = 57u64;
        let wall = video_frames as f64 / wall_fps;
        let dt_frames = ((fixed_dt * f64::from(sample_rate)).round() as u64).max(1);
        let pushed = video_frames * dt_frames;
        let wall_target = (wall * f64::from(sample_rate)).ceil() as u64;
        let owed = wall_target.saturating_sub(pushed);
        assert!(
            owed > dt_frames,
            "device-lane fixed dt under realtime wall must leave catch-up debt beyond one dt, owed={owed}"
        );
        let pending = start_buffer_frames(sample_rate);
        let free = DEFAULT_CAPACITY_FRAMES
            .saturating_sub(pending)
            .saturating_sub(1) as u64;
        let frames = device_producer_frames(
            sample_rate,
            fixed_dt,
            wall,
            pushed,
            pending,
            DEFAULT_CAPACITY_FRAMES,
        );
        assert_eq!(
            frames as u64,
            owed.min(DEFAULT_CAPACITY_FRAMES as u64).min(free),
            "producer must pay wall-clock debt {owed} without exceeding free handoff space {free}"
        );
    }

    #[test]
    fn device_producer_frames_never_mixes_beyond_handoff_free_space() {
        let sample_rate = 48_000u32;
        let capacity = DEFAULT_CAPACITY_FRAMES;
        let pending = capacity.saturating_sub(128);
        let free = capacity.saturating_sub(pending).saturating_sub(1);
        let frames = device_producer_frames(sample_rate, 1.0 / 60.0, 10.0, 0, pending, capacity);
        assert!(
            frames <= free,
            "producer must not request {frames} frames when only {free} handoff slots are free"
        );
        assert!(
            frames > 0,
            "a nearly-full ring must still accept a partial catch-up"
        );

        let full = device_producer_frames(sample_rate, 1.0 / 60.0, 10.0, 0, capacity, capacity);
        assert_eq!(
            full, 0,
            "a full handoff must request zero frames so transport does not advance into discarded mix"
        );
    }

    #[test]
    fn device_producer_frames_refills_the_start_buffer_watermark() {
        let sample_rate = 48_000u32;
        let lead = start_buffer_frames(sample_rate);
        let pending = lead / 4;
        let frames = device_producer_frames(
            sample_rate,
            1.0 / 60.0,
            1.0,
            u64::from(sample_rate),
            pending,
            DEFAULT_CAPACITY_FRAMES,
        );
        assert!(
            frames >= lead - pending,
            "producer must refill the start-buffer watermark, lead={lead} pending={pending} frames={frames}"
        );
    }
}
