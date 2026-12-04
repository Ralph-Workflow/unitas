use crate::abi::{RuntimeState, with_runtime_state};
use crate::net::{
    Channel, ConnectionOutcome, MAX_PENDING_EVENTS, NetSimProfile, NetworkEvent, SessionRole,
};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

const EVENT_CONNECTION_OUTCOME: u32 = 1;
const EVENT_OBJECT_SPAWNED: u32 = 2;
const EVENT_OBJECT_DESPAWNED: u32 = 3;
const EVENT_OWNERSHIP_CHANGED: u32 = 4;
const EVENT_VARIABLE_CHANGED: u32 = 5;
const EVENT_RPC_RECEIVED: u32 = 6;
const EVENT_RPC_REJECTED: u32 = 7;
const EVENT_SIMULATOR_ALTERATION: u32 = 8;

type NetResult<T> = Result<T, (i32, String)>;

thread_local! {
    static PENDING_EVENTS: RefCell<HashMap<u64, VecDeque<NetworkEvent>>> =
        RefCell::new(HashMap::new());
}

fn buffer_offset(buffer: &[u8], address: usize, len: usize) -> Option<usize> {
    let base = buffer.as_ptr() as usize;
    let offset = address.checked_sub(base)?;
    let end = offset.checked_add(len)?;
    if end > buffer.len() {
        return None;
    }
    Some(offset)
}

fn read_bytes(buffer: &[u8], address: usize, len: usize) -> Option<Vec<u8>> {
    let offset = buffer_offset(buffer, address, len)?;
    Some(buffer[offset..offset + len].to_vec())
}

fn write_bytes(buffer: &mut [u8], address: usize, bytes: &[u8]) -> bool {
    let Some(offset) = buffer_offset(buffer, address, bytes.len()) else {
        return false;
    };
    buffer[offset..offset + bytes.len()].copy_from_slice(bytes);
    true
}

fn write_length(buffer: &mut [u8], address: usize, len: usize) -> bool {
    let Ok(value) = u32::try_from(len) else {
        return false;
    };
    write_bytes(buffer, address, &value.to_le_bytes())
}

fn connection_outcome_code(outcome: ConnectionOutcome) -> u64 {
    match outcome {
        ConnectionOutcome::Connected => 0,
        ConnectionOutcome::Refused => 1,
        ConnectionOutcome::Unreachable => 2,
        ConnectionOutcome::Full => 3,
        ConnectionOutcome::AuthFailed => 4,
        ConnectionOutcome::VersionMismatch => 5,
        ConnectionOutcome::Timeout => 6,
        ConnectionOutcome::HostDeparture => 7,
        ConnectionOutcome::Left => 8,
    }
}

fn encode_event(event: &NetworkEvent) -> (u32, u64, u64, Vec<u8>) {
    match event {
        NetworkEvent::ConnectionOutcome {
            client_id,
            outcome,
            reason,
        } => (
            EVENT_CONNECTION_OUTCOME,
            *client_id,
            connection_outcome_code(*outcome),
            reason.as_bytes().to_vec(),
        ),
        NetworkEvent::ObjectSpawned {
            network_id,
            owner_client_id,
            prefab_id,
        } => (
            EVENT_OBJECT_SPAWNED,
            *network_id,
            *owner_client_id,
            prefab_id.to_le_bytes().to_vec(),
        ),
        NetworkEvent::ObjectDespawned { network_id } => {
            (EVENT_OBJECT_DESPAWNED, *network_id, 0, Vec::new())
        }
        NetworkEvent::OwnershipChanged {
            network_id,
            owner_client_id,
        } => (
            EVENT_OWNERSHIP_CHANGED,
            *network_id,
            *owner_client_id,
            Vec::new(),
        ),
        NetworkEvent::VariableChanged {
            network_id,
            var_id,
            value,
            ..
        } => (
            EVENT_VARIABLE_CHANGED,
            *network_id,
            u64::from(*var_id),
            value.clone(),
        ),
        NetworkEvent::RpcReceived(message) => {
            let mut payload = Vec::with_capacity(16 + message.payload.len());
            payload.extend_from_slice(&message.sender_client_id.to_le_bytes());
            payload.extend_from_slice(&message.target_client_id.unwrap_or(u64::MAX).to_le_bytes());
            payload.extend_from_slice(&message.payload);
            (
                EVENT_RPC_RECEIVED,
                message.network_id,
                u64::from(message.rpc_id),
                payload,
            )
        }
        NetworkEvent::RpcRejected {
            network_id,
            rpc_id,
            sender_client_id,
            reason,
        } => {
            let mut payload = Vec::with_capacity(8 + reason.len());
            payload.extend_from_slice(&sender_client_id.to_le_bytes());
            payload.extend_from_slice(reason.as_bytes());
            (EVENT_RPC_REJECTED, *network_id, u64::from(*rpc_id), payload)
        }
        NetworkEvent::SimulatorAlteration { tag } => {
            (EVENT_SIMULATOR_ALTERATION, 0, 0, tag.as_bytes().to_vec())
        }
    }
}

fn pending_count(handle: u64) -> usize {
    PENDING_EVENTS.with(|cell| {
        let map = cell.borrow();
        map.get(&handle).map_or(0, |queue| queue.len())
    })
}

fn pop_pending(handle: u64) -> Option<NetworkEvent> {
    PENDING_EVENTS.with(|cell| {
        let mut map = cell.borrow_mut();
        let queue = map.get_mut(&handle)?;
        let event = queue.pop_front();
        if queue.is_empty() {
            map.remove(&handle);
        }
        event
    })
}

fn extend_pending(handle: u64, events: Vec<NetworkEvent>) -> usize {
    PENDING_EVENTS.with(|cell| {
        let mut map = cell.borrow_mut();
        let queue = map.entry(handle).or_default();
        queue.extend(events);
        let overflow = queue.len().saturating_sub(MAX_PENDING_EVENTS);
        queue.drain(..overflow);
        overflow
    })
}

fn ensure_pending(handle: u64) -> Result<usize, i32> {
    with_runtime_state(handle, |state| {
        let events = state.runtime.network.drain_events();
        extend_pending(handle, events)
    })
}

fn session_address(port: u32) -> Option<SocketAddr> {
    let port = u16::try_from(port).ok()?;
    Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port))
}

fn loopback_address(port: u32) -> Option<SocketAddr> {
    let port = u16::try_from(port).ok()?;
    Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port))
}

fn set_variable_core(
    runtime: &mut crate::runtime::Runtime,
    buffer: &[u8],
    network_id: u64,
    var_id: u32,
    address: usize,
    len: usize,
) -> NetResult<()> {
    let Some(value) = read_bytes(buffer, address, len) else {
        return Err((
            -2,
            "net: the variable value buffer is not a runtime buffer".to_string(),
        ));
    };
    if runtime.network.set_variable(network_id, var_id, value) {
        return Ok(());
    }
    Err((
        -1,
        format!("net: variable {var_id} of network object {network_id} was refused"),
    ))
}

fn get_variable_core(
    runtime: &crate::runtime::Runtime,
    buffer: &mut [u8],
    network_id: u64,
    var_id: u32,
    out_ptr: usize,
    out_len: usize,
) -> NetResult<()> {
    let Some(value) = runtime.network.get_variable(network_id, var_id) else {
        return Err((
            -1,
            format!("net: network object {network_id} has no variable {var_id}"),
        ));
    };
    let bytes = value.to_vec();
    if !write_length(buffer, out_len, bytes.len()) || !write_bytes(buffer, out_ptr, &bytes) {
        return Err((
            -2,
            "net: the variable value slot is not a runtime buffer".to_string(),
        ));
    }
    Ok(())
}

fn send_rpc_core(
    runtime: &mut crate::runtime::Runtime,
    buffer: &[u8],
    network_id: u64,
    rpc_id: u32,
    target_client_id: i64,
    address: usize,
    len: usize,
) -> NetResult<()> {
    let Some(payload) = read_bytes(buffer, address, len) else {
        return Err((
            -2,
            "net: the rpc payload buffer is not a runtime buffer".to_string(),
        ));
    };
    let target = if target_client_id < 0 {
        None
    } else {
        Some(target_client_id as u64)
    };
    runtime
        .network
        .send_rpc(network_id, rpc_id, target, Channel::Reliable, payload)
        .map_err(|reason| (-3, reason))
}

fn poll_event_core(
    buffer: &mut [u8],
    handle: u64,
    out_kind: usize,
    out_a: usize,
    out_b: usize,
    out_ptr: usize,
    out_len: usize,
) -> NetResult<i32> {
    let Some(event) = pop_pending(handle) else {
        return Ok(0);
    };
    let (kind, a, b, payload) = encode_event(&event);
    if !write_bytes(buffer, out_kind, &kind.to_le_bytes())
        || !write_bytes(buffer, out_a, &a.to_le_bytes())
        || !write_bytes(buffer, out_b, &b.to_le_bytes())
        || !write_length(buffer, out_len, payload.len())
        || !write_bytes(buffer, out_ptr, &payload)
    {
        return Err((
            -2,
            "net: the network event record is not a runtime buffer".to_string(),
        ));
    }
    Ok(1)
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_start_host(handle: u64, port: u32, max_clients: u32) -> i32 {
    let Some(address) = session_address(port) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        match state.runtime.network.start_host(address, max_clients as usize) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(reason) => {
                state.set_error(&reason);
                -3
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_start_server(handle: u64, port: u32, max_clients: u32) -> i32 {
    let Some(address) = session_address(port) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        match state.runtime.network.start_server(address, max_clients as usize) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(reason) => {
                state.set_error(&reason);
                -3
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_start_client(handle: u64, port: u32) -> i32 {
    let Some(address) = loopback_address(port) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        match state.runtime.network.start_client(address) {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err(reason) => {
                state.set_error(&reason);
                -3
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_shutdown(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        state.runtime.network.shutdown();
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_spawn(handle: u64, prefab_id: u64, owner_client_id: u64) -> i64 {
    with_runtime_state(handle, |state| {
        let role = state.runtime.network.role();
        if !matches!(role, SessionRole::Server | SessionRole::Host) {
            let client_id = state.runtime.network.local_client_id();
            state.set_error(&format!(
                "net: participant {client_id} cannot spawn network object prefab {prefab_id}: only the server spawns network objects"
            ));
            return -1;
        }
        let network_id = state
            .runtime
            .network
            .spawn_object(owner_client_id, prefab_id, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
        if network_id == 0 {
            state.set_error(&format!(
                "net: network object prefab {prefab_id} was not spawned"
            ));
            return -1;
        }
        state.clear_error();
        i64::try_from(network_id).unwrap_or(-1)
    })
    .unwrap_or(-1)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_despawn(handle: u64, network_id: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        if state.runtime.network.despawn_object(network_id) {
            state.clear_error();
            0
        } else {
            state.set_error(&format!("net: network object {network_id} was not despawned"));
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_set_ownership(handle: u64, network_id: u64, owner_client_id: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        if state.runtime.network.set_ownership(network_id, owner_client_id) {
            state.clear_error();
            0
        } else {
            state.set_error(&format!(
                "net: network object {network_id} did not change owner to {owner_client_id}"
            ));
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_set_variable(
    handle: u64,
    network_id: u64,
    var_id: u32,
    address: usize,
    len: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let result = {
            let RuntimeState {
                runtime,
                path_buffer,
                ..
            } = &mut *state;
            set_variable_core(runtime, path_buffer, network_id, var_id, address, len as usize)
        };
        match result {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err((code, reason)) => {
                state.set_error(&reason);
                code
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_get_variable(
    handle: u64,
    network_id: u64,
    var_id: u32,
    out_ptr: usize,
    out_len: usize,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let result = {
            let RuntimeState {
                runtime,
                path_buffer,
                ..
            } = &mut *state;
            get_variable_core(runtime, path_buffer, network_id, var_id, out_ptr, out_len)
        };
        match result {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err((code, reason)) => {
                state.set_error(&reason);
                code
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_send_rpc(
    handle: u64,
    network_id: u64,
    rpc_id: u32,
    target_client_id: i64,
    address: usize,
    len: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let result = {
            let RuntimeState {
                runtime,
                path_buffer,
                ..
            } = &mut *state;
            send_rpc_core(
                runtime,
                path_buffer,
                network_id,
                rpc_id,
                target_client_id,
                address,
                len as usize,
            )
        };
        match result {
            Ok(()) => {
                state.clear_error();
                0
            }
            Err((code, reason)) => {
                state.set_error(&reason);
                code
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_poll_event(
    handle: u64,
    out_kind: usize,
    out_a: usize,
    out_b: usize,
    out_ptr: usize,
    out_len: usize,
) -> i32 {
    let dropped = match ensure_pending(handle) {
        Ok(dropped) => dropped,
        Err(code) => return code,
    };
    if pending_count(handle) == 0 {
        return 0;
    }
    match with_runtime_state(handle, |state| {
        let result = {
            let RuntimeState { path_buffer, .. } = &mut *state;
            poll_event_core(
                path_buffer,
                handle,
                out_kind,
                out_a,
                out_b,
                out_ptr,
                out_len,
            )
        };
        match result {
            Ok(code) => {
                if dropped > 0 {
                    state.set_error(&format!(
                        "net: dropped {dropped} network events; the pending event queue is capped at {MAX_PENDING_EVENTS}"
                    ));
                } else {
                    state.clear_error();
                }
                code
            }
            Err((code, reason)) => {
                state.set_error(&reason);
                code
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_set_sim_profile(
    handle: u64,
    delay_ms: u64,
    jitter_ms: u64,
    loss_rate: f32,
    duplication_rate: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let enabled =
            delay_ms != 0 || jitter_ms != 0 || loss_rate != 0.0 || duplication_rate != 0.0;
        let profile = NetSimProfile {
            delay_ms,
            jitter_ms,
            loss_rate,
            duplication_rate,
        };
        let active = state
            .runtime
            .network
            .set_sim_profile(if enabled { Some(profile) } else { None });
        if !active {
            let reason = state
                .runtime
                .network
                .simulator_refusal_reason()
                .unwrap_or("the runtime refused the simulator profile");
            state.set_error(&format!("net: {reason}"));
            return -4;
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_development_build(handle: u64) -> i32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        i32::from(state.runtime.network.is_development_build())
    })
    .unwrap_or(0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_net_local_client_id(handle: u64) -> u64 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.network.local_client_id()
    })
    .unwrap_or_default()
}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::RpcMessage;

    #[test]
    fn the_event_record_carries_the_contract_payloads() {
        let spawn = NetworkEvent::ObjectSpawned {
            network_id: 7,
            owner_client_id: 3,
            prefab_id: 11,
        };
        let (kind, a, b, payload) = encode_event(&spawn);
        assert_eq!(kind, EVENT_OBJECT_SPAWNED);
        assert_eq!(a, 7);
        assert_eq!(b, 3);
        assert_eq!(payload, 11u64.to_le_bytes().to_vec());

        let variable = NetworkEvent::VariableChanged {
            network_id: 7,
            var_id: 2,
            value: vec![1, 2, 3],
            previous: Some(vec![0]),
        };
        let (kind, a, b, payload) = encode_event(&variable);
        assert_eq!(kind, EVENT_VARIABLE_CHANGED);
        assert_eq!(a, 7);
        assert_eq!(b, 2);
        assert_eq!(payload, vec![1, 2, 3]);
    }

    #[test]
    fn the_buffer_helpers_reject_an_address_outside_the_runtime_buffer() {
        let mut buffer = vec![0u8; 8];
        assert!(buffer_offset(&buffer, buffer.as_ptr() as usize, 8).is_some());
        assert!(buffer_offset(&buffer, buffer.as_ptr() as usize + 8, 1).is_none());
        let address = buffer.as_ptr() as usize;
        assert!(write_bytes(&mut buffer, address, &[1, 2]));
        assert_eq!(buffer[0], 1);
        assert_eq!(buffer[1], 2);
    }

    #[test]
    fn the_pending_event_queue_drops_the_oldest_event_at_the_cap() {
        let handle = 0xF00D;
        let events = (0..MAX_PENDING_EVENTS + 2)
            .map(|index| {
                NetworkEvent::RpcReceived(RpcMessage {
                    network_id: index as u64,
                    rpc_id: 1,
                    sender_client_id: 0,
                    target_client_id: None,
                    payload: Vec::new(),
                })
            })
            .collect();
        let dropped = extend_pending(handle, events);
        assert_eq!(dropped, 2, "the events above the cap must be dropped");
        assert_eq!(
            pending_count(handle),
            MAX_PENDING_EVENTS,
            "the queue must hold no more than the cap"
        );
        assert!(
            matches!(
                pop_pending(handle),
                Some(NetworkEvent::RpcReceived(message)) if message.network_id == 2
            ),
            "the oldest events must be the ones dropped"
        );
    }
}
