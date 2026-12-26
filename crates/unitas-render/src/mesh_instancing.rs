use std::collections::HashMap;

use crate::math::Mat4;
use crate::model::BlendMode;
use crate::shadow::ShadowCastingMode;

use super::{DrawItem, MaterialKey, PreparedDraw};

/// Bytes in one mesh instance record: four model columns, rgba colour, object
/// id, and the uv rect the instance samples.
pub(crate) const INSTANCE_RECORD_SIZE: usize = 112;

const MODEL_BYTES: usize = 64;
const COLOR_BYTES: usize = 16;
const ID_BYTES: usize = 4;
const UV_BYTES: usize = 16;
const UV_OFFSET: usize = MODEL_BYTES + COLOR_BYTES + ID_BYTES + 12;

/// Identity of the material binding one draw uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MaterialId {
    Default,
    Key(MaterialKey),
}

/// Identity of one opaque batch: prepared mesh, material binding, lit state,
/// and the blend the batch draws with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BatchKey {
    pub mesh: u64,
    pub material: MaterialId,
    pub lit: bool,
    pub blend: BlendMode,
    pub shadow_casting_mode: ShadowCastingMode,
}

/// One opaque batch: its members in opaque order and its instance range.
#[derive(Debug, Clone)]
pub(crate) struct OpaqueBatch {
    pub key: BatchKey,
    pub members: Vec<usize>,
    pub first: u32,
    pub count: u32,
}

/// The 112-byte instance record of one object.
pub(crate) fn record_bytes(
    model: &Mat4,
    color: [f32; 4],
    object_id: u32,
    uv_rect: [f32; 4],
) -> [u8; INSTANCE_RECORD_SIZE] {
    let mut bytes = [0u8; INSTANCE_RECORD_SIZE];
    bytes[0..MODEL_BYTES].copy_from_slice(bytemuck::cast_slice::<f32, u8>(model.as_array()));
    bytes[MODEL_BYTES..MODEL_BYTES + COLOR_BYTES]
        .copy_from_slice(bytemuck::cast_slice::<f32, u8>(&color));
    bytes[MODEL_BYTES + COLOR_BYTES..MODEL_BYTES + COLOR_BYTES + ID_BYTES]
        .copy_from_slice(&object_id.to_le_bytes());
    bytes[UV_OFFSET..UV_OFFSET + UV_BYTES]
        .copy_from_slice(bytemuck::cast_slice::<f32, u8>(&uv_rect));
    bytes
}

/// Groups the items of one pass into batches and builds their instance
/// records.
///
/// Batches keep the order of their first member in the given order and the
/// members of a batch keep that order, so the frame stays deterministic.
pub(crate) fn plan_batches(
    items: &[DrawItem<'_>],
    prepared: &[PreparedDraw],
    order: &[usize],
) -> (Vec<OpaqueBatch>, Vec<[u8; INSTANCE_RECORD_SIZE]>) {
    let mut batches: Vec<OpaqueBatch> = Vec::new();
    let mut lookup: HashMap<BatchKey, usize> = HashMap::new();
    for &index in order {
        let item = &items[index];
        let Some(mesh) = &prepared[index].mesh else {
            continue;
        };
        let key = BatchKey {
            mesh: mesh.id,
            material: prepared[index].material_id,
            lit: item.instance.lit,
            blend: item.blend(),
            shadow_casting_mode: item.instance.shadow_casting_mode,
        };
        match lookup.get(&key) {
            Some(&batch) => batches[batch].members.push(index),
            None => {
                lookup.insert(key, batches.len());
                batches.push(OpaqueBatch {
                    key,
                    members: vec![index],
                    first: 0,
                    count: 0,
                });
            }
        }
    }
    let mut records = Vec::new();
    let mut first = 0u32;
    for batch in &mut batches {
        batch.first = first;
        batch.count = batch.members.len() as u32;
        first += batch.count;
        for member in &batch.members {
            let item = &items[*member];
            records.push(record_bytes(
                &item.instance.model,
                [
                    item.instance.color[0],
                    item.instance.color[1],
                    item.instance.color[2],
                    item.alpha,
                ],
                item.object_id,
                item.uv_rect,
            ));
        }
    }
    (batches, records)
}

/// The GPU instance buffer and the CPU mirror of its records.
///
/// Only the records that changed since the last frame reach the queue, so a
/// settled frame uploads nothing and one mutated object uploads its record.
pub(crate) struct InstanceArena {
    buffer: wgpu::Buffer,
    capacity: usize,
    mirror: Vec<u8>,
    stale: bool,
}

impl InstanceArena {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let mut arena = Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mesh-instances"),
                size: INSTANCE_RECORD_SIZE as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            capacity: 1,
            mirror: vec![0; INSTANCE_RECORD_SIZE],
            stale: true,
        };
        arena.grow(device, 1);
        arena
    }

    pub(crate) fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }

    fn grow(&mut self, device: &wgpu::Device, capacity: usize) {
        let capacity = capacity.max(1);
        self.buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh-instances"),
            size: (capacity * INSTANCE_RECORD_SIZE) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.capacity = capacity;
        self.mirror.clear();
        self.mirror.resize(capacity * INSTANCE_RECORD_SIZE, 0);
        self.stale = true;
    }

    /// Uploads the records that differ from the mirror the queue already holds.
    ///
    /// The mirror keeps the size of the buffer, so a frame with fewer records
    /// than the last one leaves the older records in place and a later frame
    /// with more records still finds room for them.
    pub(crate) fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        records: &[[u8; INSTANCE_RECORD_SIZE]],
    ) {
        if records.len() > self.capacity {
            self.grow(device, records.len());
        }
        let mut changed = vec![false; records.len()];
        for (index, record) in records.iter().enumerate() {
            let start = index * INSTANCE_RECORD_SIZE;
            let end = start + INSTANCE_RECORD_SIZE;
            if self.stale || self.mirror[start..end] != record[..] {
                changed[index] = true;
                self.mirror[start..end].copy_from_slice(record);
            }
        }
        self.stale = false;
        let mut index = 0;
        while index < records.len() {
            if !changed[index] {
                index += 1;
                continue;
            }
            let first = index;
            while index < records.len() && changed[index] {
                index += 1;
            }
            let start = first * INSTANCE_RECORD_SIZE;
            let end = index * INSTANCE_RECORD_SIZE;
            queue.write_buffer(&self.buffer, start as u64, &self.mirror[start..end]);
        }
    }
}
