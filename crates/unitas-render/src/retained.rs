use crate::math::Mat4;

pub(crate) const SLOT_FLOATS: usize = 64;
pub(crate) const CONSTANT_FLOATS: usize = 28;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetainedObjectUpdate {
    pub slot: u32,
    pub object_id: u32,
    pub model: Mat4,
    pub color: [f32; 3],
    pub alpha: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RetainedUploadStats {
    pub ranges: usize,
    pub slots: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotRange {
    pub first: u32,
    pub count: u32,
}

#[derive(Default)]
pub(crate) struct RetainedSlots {
    staging: Vec<f32>,
    pending: Vec<bool>,
    high_water: usize,
}

impl RetainedSlots {
    pub(crate) fn new(capacity: usize) -> Self {
        let mut slots = Self::default();
        slots.ensure_capacity(capacity);
        slots
    }

    pub(crate) fn capacity(&self) -> usize {
        self.staging.len() / SLOT_FLOATS
    }

    pub(crate) fn ensure_capacity(&mut self, capacity: usize) {
        let capacity = capacity.max(1);
        if capacity <= self.capacity() {
            return;
        }
        self.staging.resize(capacity * SLOT_FLOATS, 0.0);
        self.pending.resize(capacity, false);
    }

    /// Grow the staging and mark every live slot for one repopulation, used
    /// when the uniform buffer behind the slots is replaced.
    pub(crate) fn grow(&mut self, capacity: usize) {
        self.ensure_capacity(capacity);
        self.invalidate_gpu();
    }

    pub(crate) fn invalidate_gpu(&mut self) {
        let live = self.high_water.min(self.capacity());
        for slot in 0..live {
            self.pending[slot] = true;
        }
    }

    pub(crate) fn set_constants(
        &mut self,
        slot: usize,
        constants: &[f32; CONSTANT_FLOATS],
    ) -> bool {
        if slot >= self.capacity() {
            return false;
        }
        let start = slot * SLOT_FLOATS;
        let changed = self.staging[start..start + CONSTANT_FLOATS] != constants[..];
        if changed {
            self.staging[start..start + CONSTANT_FLOATS].copy_from_slice(constants);
            self.pending[slot] = true;
        }
        self.high_water = self.high_water.max(slot + 1);
        changed
    }

    pub(crate) fn remove_slot(&mut self, slot: usize) -> bool {
        if slot >= self.capacity() {
            return false;
        }
        let start = slot * SLOT_FLOATS;
        let changed = self.staging[start..start + CONSTANT_FLOATS]
            .iter()
            .any(|value| *value != 0.0);
        if changed {
            self.staging[start..start + CONSTANT_FLOATS].fill(0.0);
            self.pending[slot] = true;
        }
        self.high_water = self.high_water.max(slot + 1);
        changed
    }

    pub(crate) fn pending_ranges(&self) -> Vec<SlotRange> {
        let mut ranges = Vec::new();
        let mut slot = 0usize;
        while slot < self.capacity() {
            if !self.pending[slot] {
                slot += 1;
                continue;
            }
            let first = slot;
            while slot < self.capacity() && self.pending[slot] {
                slot += 1;
            }
            ranges.push(SlotRange {
                first: first as u32,
                count: (slot - first) as u32,
            });
        }
        ranges
    }

    pub(crate) fn clear_pending(&mut self, range: SlotRange) {
        let first = range.first as usize;
        let last = (range.first + range.count) as usize;
        for slot in first..last.min(self.capacity()) {
            self.pending[slot] = false;
        }
    }

    pub(crate) fn staging(&self) -> &[f32] {
        &self.staging
    }
}

pub(crate) fn object_constants(
    model: Mat4,
    color: [f32; 3],
    alpha: f32,
    object_id: u32,
    uv_rect: [f32; 4],
) -> [f32; CONSTANT_FLOATS] {
    let mut constants = [0.0f32; CONSTANT_FLOATS];
    constants[..16].copy_from_slice(model.as_array());
    constants[16..20].copy_from_slice(&[color[0], color[1], color[2], alpha]);
    constants[20] = object_id as f32;
    constants[24..28].copy_from_slice(&uv_rect);
    constants
}
