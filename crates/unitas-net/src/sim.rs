#[cfg(debug_assertions)]
use std::collections::VecDeque;
#[cfg(debug_assertions)]
use std::net::SocketAddr;
#[cfg(debug_assertions)]
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetSimProfile {
    pub delay_ms: u64,
    pub jitter_ms: u64,
    pub loss_rate: f32,
    pub duplication_rate: f32,
}

impl Default for NetSimProfile {
    fn default() -> Self {
        Self {
            delay_ms: 0,
            jitter_ms: 0,
            loss_rate: 0.0,
            duplication_rate: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimAlteration {
    Delivered,
    Delayed(u64),
    Jittered(u64),
    Dropped,
    Duplicated,
}

#[cfg(debug_assertions)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulatedPacket {
    pub deliver_at: Instant,
    pub payload: Vec<u8>,
    pub alteration: SimAlteration,
    pub destination: Option<SocketAddr>,
}

#[cfg(debug_assertions)]
pub struct SimulatedTransport {
    profile: NetSimProfile,
    rng_state: u64,
    queue: VecDeque<SimulatedPacket>,
}

#[cfg(debug_assertions)]
impl SimulatedTransport {
    pub fn new(profile: NetSimProfile, seed: u64) -> Self {
        Self {
            profile,
            rng_state: seed,
            queue: VecDeque::new(),
        }
    }

    pub fn profile(&self) -> NetSimProfile {
        self.profile
    }

    pub fn set_profile(&mut self, profile: NetSimProfile) {
        self.profile = profile;
    }

    pub fn enqueue(&mut self, now: Instant, payload: Vec<u8>) -> Vec<SimAlteration> {
        self.enqueue_to(now, None, payload)
    }

    pub fn enqueue_to(
        &mut self,
        now: Instant,
        destination: Option<SocketAddr>,
        payload: Vec<u8>,
    ) -> Vec<SimAlteration> {
        let mut alterations = Vec::new();
        if self.next_f32() < self.profile.loss_rate {
            alterations.push(SimAlteration::Dropped);
            return alterations;
        }

        let jitter = if self.profile.jitter_ms > 0 {
            self.next_u64() % (self.profile.jitter_ms + 1)
        } else {
            0
        };
        let delay = self.profile.delay_ms;
        let total_delay = delay + jitter;
        if delay > 0 {
            alterations.push(SimAlteration::Delayed(delay));
        }
        if jitter > 0 {
            alterations.push(SimAlteration::Jittered(jitter));
        }
        let primary = if delay > 0 {
            SimAlteration::Delayed(delay)
        } else if jitter > 0 {
            SimAlteration::Jittered(jitter)
        } else {
            SimAlteration::Delivered
        };
        if total_delay == 0 {
            alterations.push(SimAlteration::Delivered);
        }
        let deliver_at = now + Duration::from_millis(total_delay);
        self.queue.push_back(SimulatedPacket {
            deliver_at,
            payload: payload.clone(),
            alteration: primary,
            destination,
        });

        if self.next_f32() < self.profile.duplication_rate {
            self.queue.push_back(SimulatedPacket {
                deliver_at,
                payload,
                alteration: SimAlteration::Duplicated,
                destination,
            });
            alterations.push(SimAlteration::Duplicated);
        }

        alterations
    }

    pub fn drain_ready(&mut self, now: Instant) -> Vec<SimulatedPacket> {
        let mut ready = Vec::new();
        let mut remaining = VecDeque::new();
        while let Some(pkt) = self.queue.pop_front() {
            if pkt.deliver_at <= now {
                ready.push(pkt);
            } else {
                remaining.push_back(pkt);
            }
        }
        self.queue = remaining;
        ready
    }

    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    fn next_u64(&mut self) -> u64 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.rng_state
    }

    fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        bits as f32 / (1u32 << 24) as f32
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use std::time::{Duration, Instant};

    use crate::sim::{NetSimProfile, SimAlteration, SimulatedTransport};

    #[test]
    fn deterministic_jitter_and_loss_from_seed() {
        let profile = NetSimProfile {
            delay_ms: 10,
            jitter_ms: 5,
            loss_rate: 0.25,
            duplication_rate: 0.25,
        };
        let mut sim_a = SimulatedTransport::new(profile, 42);
        let mut sim_b = SimulatedTransport::new(profile, 42);
        let now = Instant::now();
        for i in 0..20u8 {
            let alts_a = sim_a.enqueue(now, vec![i]);
            let alts_b = sim_b.enqueue(now, vec![i]);
            assert_eq!(alts_a, alts_b);
        }
        let ready_a = sim_a.drain_ready(now + Duration::from_millis(50));
        let ready_b = sim_b.drain_ready(now + Duration::from_millis(50));
        assert_eq!(ready_a.len(), ready_b.len());
    }

    #[test]
    fn seed_zero_is_a_deterministic_stream_of_its_own() {
        let profile = NetSimProfile {
            delay_ms: 5,
            jitter_ms: 7,
            loss_rate: 0.25,
            duplication_rate: 0.25,
        };
        let mut first = SimulatedTransport::new(profile, 0);
        let mut second = SimulatedTransport::new(profile, 0);
        let mut other = SimulatedTransport::new(profile, 42);
        let now = Instant::now();
        let mut first_alterations = Vec::new();
        let mut second_alterations = Vec::new();
        let mut other_alterations = Vec::new();
        for index in 0..20u8 {
            first_alterations.extend(first.enqueue(now, vec![index]));
            second_alterations.extend(second.enqueue(now, vec![index]));
            other_alterations.extend(other.enqueue(now, vec![index]));
        }
        assert_eq!(
            first_alterations, second_alterations,
            "seed zero must produce the same alterations every time"
        );
        assert_ne!(
            first_alterations, other_alterations,
            "seed zero must be a stream of its own"
        );
    }

    #[test]
    fn full_loss_drops_all_packets() {
        let profile = NetSimProfile {
            delay_ms: 0,
            jitter_ms: 0,
            loss_rate: 1.0,
            duplication_rate: 0.0,
        };
        let mut sim = SimulatedTransport::new(profile, 1);
        let now = Instant::now();
        assert_eq!(
            sim.enqueue(now, vec![1, 2, 3]),
            vec![SimAlteration::Dropped]
        );
        assert!(sim.drain_ready(now).is_empty());
    }

    #[test]
    fn a_delay_holds_the_packet_until_its_deliver_time() {
        let profile = NetSimProfile {
            delay_ms: 40,
            jitter_ms: 0,
            loss_rate: 0.0,
            duplication_rate: 0.0,
        };
        let mut sim = SimulatedTransport::new(profile, 7);
        let now = Instant::now();
        assert_eq!(sim.enqueue(now, vec![1]), vec![SimAlteration::Delayed(40)]);
        assert!(sim.drain_ready(now).is_empty());
        assert_eq!(sim.pending(), 1);
        assert_eq!(sim.drain_ready(now + Duration::from_millis(40)).len(), 1);
    }

    #[test]
    fn a_jittered_packet_names_the_jitter_and_a_duplicated_packet_is_queued_twice() {
        let profile = NetSimProfile {
            delay_ms: 0,
            jitter_ms: 30,
            loss_rate: 0.0,
            duplication_rate: 1.0,
        };
        let mut sim = SimulatedTransport::new(profile, 11);
        let now = Instant::now();
        let alterations = sim.enqueue(now, vec![1]);
        assert!(alterations
            .iter()
            .any(|alteration| matches!(alteration, SimAlteration::Jittered(_))));
        assert!(alterations.contains(&SimAlteration::Duplicated));
        assert_eq!(sim.pending(), 2);
    }
}
