use super::{Channel, LateJoinSnapshot, NetworkObject, RpcMessage};

pub(crate) const KIND_SPAWN: u8 = 1;
pub(crate) const KIND_DESPAWN: u8 = 2;
pub(crate) const KIND_OWNERSHIP: u8 = 3;
pub(crate) const KIND_VARIABLES: u8 = 4;
pub(crate) const KIND_VARIABLE_REQUEST: u8 = 5;
pub(crate) const KIND_RPC: u8 = 6;
pub(crate) const KIND_REJECTED: u8 = 7;
pub(crate) const KIND_WELCOME: u8 = 8;

const CHANNEL_RELIABLE: u8 = 0;
const CHANNEL_UNRELIABLE: u8 = 1;

pub(crate) struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub(crate) fn new(kind: u8) -> Self {
        Self { buf: vec![kind] }
    }

    pub(crate) fn u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    pub(crate) fn u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn u64(&mut self, value: u64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn f32(&mut self, value: f32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn bytes(&mut self, value: &[u8]) {
        let len = u32::try_from(value.len()).unwrap_or(u32::MAX);
        self.u32(len);
        self.buf.extend_from_slice(value);
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.buf
    }
}

pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Option<Self> {
        if data.is_empty() {
            return None;
        }
        Some(Self { data, pos: 1 })
    }

    pub(crate) const fn kind(&self) -> u8 {
        self.data[0]
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        let value = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(value)
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    }

    pub(crate) fn u64(&mut self) -> Option<u64> {
        let bytes: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(u64::from_le_bytes(bytes))
    }

    pub(crate) fn f32(&mut self) -> Option<f32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(f32::from_le_bytes(bytes))
    }

    pub(crate) fn bytes(&mut self) -> Option<Vec<u8>> {
        let len = usize::try_from(self.u32()?).ok()?;
        Some(self.take(len)?.to_vec())
    }

    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }
}

fn write_object(writer: &mut Writer, object: &NetworkObject) {
    writer.u64(object.network_id);
    writer.u64(object.owner_client_id);
    writer.u64(object.prefab_id);
    for value in object.position {
        writer.f32(value);
    }
    for value in object.rotation {
        writer.f32(value);
    }
}

fn read_object(reader: &mut Reader<'_>) -> Option<NetworkObject> {
    let network_id = reader.u64()?;
    let owner_client_id = reader.u64()?;
    let prefab_id = reader.u64()?;
    let mut position = [0.0_f32; 3];
    let mut rotation = [0.0_f32; 4];
    for slot in &mut position {
        *slot = reader.f32()?;
    }
    for slot in &mut rotation {
        *slot = reader.f32()?;
    }
    Some(NetworkObject {
        network_id,
        owner_client_id,
        prefab_id,
        position,
        rotation,
        active: true,
    })
}

fn write_snapshot_body(writer: &mut Writer, snapshot: &LateJoinSnapshot) {
    writer.u32(u32::try_from(snapshot.objects.len()).unwrap_or(u32::MAX));
    for object in &snapshot.objects {
        write_object(writer, object);
    }
    writer.u32(u32::try_from(snapshot.variables.len()).unwrap_or(u32::MAX));
    for (network_id, var_id, value) in &snapshot.variables {
        writer.u64(*network_id);
        writer.u32(*var_id);
        writer.bytes(value);
    }
}

fn read_snapshot_body(reader: &mut Reader<'_>) -> Option<LateJoinSnapshot> {
    let object_count = usize::try_from(reader.u32()?).ok()?;
    let mut objects = Vec::with_capacity(object_count.min(4096));
    for _ in 0..object_count {
        objects.push(read_object(reader)?);
    }
    let variable_count = usize::try_from(reader.u32()?).ok()?;
    let mut variables = Vec::with_capacity(variable_count.min(4096));
    for _ in 0..variable_count {
        let network_id = reader.u64()?;
        let var_id = reader.u32()?;
        let value = reader.bytes()?;
        variables.push((network_id, var_id, value));
    }
    Some(LateJoinSnapshot { objects, variables })
}

pub(crate) fn encode_spawn(object: &NetworkObject) -> Vec<u8> {
    let mut writer = Writer::new(KIND_SPAWN);
    write_object(&mut writer, object);
    writer.finish()
}

pub(crate) fn decode_spawn(payload: &[u8]) -> Option<NetworkObject> {
    let mut reader = Reader::new(payload)?;
    if reader.kind() != KIND_SPAWN {
        return None;
    }
    read_object(&mut reader)
}

pub(crate) fn encode_despawn(network_id: u64) -> Vec<u8> {
    let mut writer = Writer::new(KIND_DESPAWN);
    writer.u64(network_id);
    writer.finish()
}

pub(crate) fn decode_despawn(payload: &[u8]) -> Option<u64> {
    let mut reader = Reader::new(payload)?;
    if reader.kind() != KIND_DESPAWN {
        return None;
    }
    reader.u64()
}

pub(crate) fn encode_ownership(network_id: u64, owner_client_id: u64) -> Vec<u8> {
    let mut writer = Writer::new(KIND_OWNERSHIP);
    writer.u64(network_id);
    writer.u64(owner_client_id);
    writer.finish()
}

pub(crate) fn decode_ownership(payload: &[u8]) -> Option<(u64, u64)> {
    let mut reader = Reader::new(payload)?;
    if reader.kind() != KIND_OWNERSHIP {
        return None;
    }
    let network_id = reader.u64()?;
    let owner_client_id = reader.u64()?;
    Some((network_id, owner_client_id))
}

pub(crate) fn encode_variables(entries: &[(u64, u32, Vec<u8>)]) -> Vec<u8> {
    let mut writer = Writer::new(KIND_VARIABLES);
    writer.u32(u32::try_from(entries.len()).unwrap_or(u32::MAX));
    for (network_id, var_id, value) in entries {
        writer.u64(*network_id);
        writer.u32(*var_id);
        writer.bytes(value);
    }
    writer.finish()
}

pub(crate) fn decode_variables(payload: &[u8]) -> Option<Vec<(u64, u32, Vec<u8>)>> {
    let mut reader = Reader::new(payload)?;
    if reader.kind() != KIND_VARIABLES {
        return None;
    }
    let count = usize::try_from(reader.u32()?).ok()?;
    let mut entries = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let network_id = reader.u64()?;
        let var_id = reader.u32()?;
        let value = reader.bytes()?;
        entries.push((network_id, var_id, value));
    }
    Some(entries)
}

pub(crate) fn encode_variable_request(network_id: u64, var_id: u32, value: &[u8]) -> Vec<u8> {
    let mut writer = Writer::new(KIND_VARIABLE_REQUEST);
    writer.u64(network_id);
    writer.u32(var_id);
    writer.bytes(value);
    writer.finish()
}

pub(crate) fn decode_variable_request(payload: &[u8]) -> Option<(u64, u32, Vec<u8>)> {
    let mut reader = Reader::new(payload)?;
    if reader.kind() != KIND_VARIABLE_REQUEST {
        return None;
    }
    let network_id = reader.u64()?;
    let var_id = reader.u32()?;
    let value = reader.bytes()?;
    Some((network_id, var_id, value))
}

pub(crate) fn encode_rpc(message: &RpcMessage, channel: Channel) -> Vec<u8> {
    let mut writer = Writer::new(KIND_RPC);
    writer.u64(message.network_id);
    writer.u32(message.rpc_id);
    writer.u64(message.sender_client_id);
    match message.target_client_id {
        Some(target) => {
            writer.u8(1);
            writer.u64(target);
        }
        None => {
            writer.u8(0);
        }
    }
    writer.u8(channel_code(channel));
    writer.bytes(&message.payload);
    writer.finish()
}

pub(crate) fn decode_rpc(payload: &[u8]) -> Option<(RpcMessage, Channel)> {
    let mut reader = Reader::new(payload)?;
    if reader.kind() != KIND_RPC {
        return None;
    }
    let network_id = reader.u64()?;
    let rpc_id = reader.u32()?;
    let sender_client_id = reader.u64()?;
    let has_target = reader.u8()?;
    let target_client_id = if has_target == 1 {
        Some(reader.u64()?)
    } else {
        None
    };
    let channel = channel_from_code(reader.u8()?);
    let payload = reader.bytes()?;
    Some((
        RpcMessage {
            network_id,
            rpc_id,
            sender_client_id,
            target_client_id,
            payload,
        },
        channel,
    ))
}

pub(crate) fn encode_rejected(
    network_id: u64,
    rpc_id: u32,
    sender_client_id: u64,
    reason: &str,
) -> Vec<u8> {
    let mut writer = Writer::new(KIND_REJECTED);
    writer.u64(network_id);
    writer.u32(rpc_id);
    writer.u64(sender_client_id);
    writer.bytes(reason.as_bytes());
    writer.finish()
}

pub(crate) fn decode_rejected(payload: &[u8]) -> Option<(u64, u32, u64, String)> {
    let mut reader = Reader::new(payload)?;
    if reader.kind() != KIND_REJECTED {
        return None;
    }
    let network_id = reader.u64()?;
    let rpc_id = reader.u32()?;
    let sender_client_id = reader.u64()?;
    let reason = String::from_utf8(reader.bytes()?).ok()?;
    Some((network_id, rpc_id, sender_client_id, reason))
}

pub(crate) fn encode_welcome(client_id: u64, snapshot: &LateJoinSnapshot) -> Vec<u8> {
    let mut writer = Writer::new(KIND_WELCOME);
    writer.u64(client_id);
    write_snapshot_body(&mut writer, snapshot);
    writer.finish()
}

pub(crate) fn decode_welcome(payload: &[u8]) -> Option<(u64, LateJoinSnapshot)> {
    let mut reader = Reader::new(payload)?;
    if reader.kind() != KIND_WELCOME {
        return None;
    }
    let client_id = reader.u64()?;
    let snapshot = read_snapshot_body(&mut reader)?;
    Some((client_id, snapshot))
}

fn channel_code(channel: Channel) -> u8 {
    match channel {
        Channel::Reliable => CHANNEL_RELIABLE,
        Channel::Unreliable => CHANNEL_UNRELIABLE,
    }
}

fn channel_from_code(code: u8) -> Channel {
    match code {
        CHANNEL_UNRELIABLE => Channel::Unreliable,
        _ => Channel::Reliable,
    }
}
