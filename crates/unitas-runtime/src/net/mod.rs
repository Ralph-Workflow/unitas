use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use unitas_core::EntityId;

pub use unitas_net::{
    Channel, ConnectionId, DisconnectReason, NetSimProfile, SIMULATOR_COMPILED, SimAlteration,
    TransportEvent, TransportHost,
};

mod frame;

/// The cap on the network events a runtime holds for a caller that never
/// polls. The oldest event is dropped when the cap is reached.
pub const MAX_PENDING_EVENTS: usize = 4096;

/// The environment variable that declares a development build to the runtime
/// library. The network simulator is a development-only capability, so the
/// runtime reads this declaration and refuses to activate the simulator
/// without it.
pub const DEVELOPMENT_BUILD_ENVIRONMENT_VARIABLE: &str = "UNITAS_DEVELOPMENT_BUILD";

/// Reads the development-build declaration. A process that declares a
/// development build may activate the network simulator; every other process
/// holds no active simulator.
pub fn development_build_declared() -> bool {
    matches!(
        std::env::var(DEVELOPMENT_BUILD_ENVIRONMENT_VARIABLE).as_deref(),
        Ok("1" | "true")
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionOutcome {
    Connected,
    Refused,
    Unreachable,
    Full,
    AuthFailed,
    VersionMismatch,
    Timeout,
    HostDeparture,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionRole {
    None,
    Host,
    Server,
    Client,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetworkObject {
    pub network_id: u64,
    pub owner_client_id: u64,
    pub prefab_id: u64,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpcMessage {
    pub network_id: u64,
    pub rpc_id: u32,
    pub sender_client_id: u64,
    pub target_client_id: Option<u64>,
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NetworkEvent {
    ConnectionOutcome {
        client_id: u64,
        outcome: ConnectionOutcome,
        reason: String,
    },
    ObjectSpawned {
        network_id: u64,
        owner_client_id: u64,
        prefab_id: u64,
    },
    ObjectDespawned {
        network_id: u64,
    },
    OwnershipChanged {
        network_id: u64,
        owner_client_id: u64,
    },
    VariableChanged {
        network_id: u64,
        var_id: u32,
        value: Vec<u8>,
        previous: Option<Vec<u8>>,
    },
    RpcReceived(RpcMessage),
    RpcRejected {
        network_id: u64,
        rpc_id: u32,
        sender_client_id: u64,
        reason: String,
    },
    /// A development-only simulator alteration the transport applied, tagged
    /// with what it changed so the logs name it.
    SimulatorAlteration {
        tag: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LateJoinSnapshot {
    pub objects: Vec<NetworkObject>,
    pub variables: Vec<(u64, u32, Vec<u8>)>,
}

pub struct NetworkRuntime {
    host: Option<TransportHost>,
    role: SessionRole,
    local_client_id: u64,
    connected_clients: Vec<u64>,
    peers: BTreeMap<u64, ConnectionId>,
    client_by_connection: BTreeMap<u64, u64>,
    server_connection: Option<ConnectionId>,
    objects: BTreeMap<u64, NetworkObject>,
    next_network_id: u64,
    next_client_id: u64,
    variables: BTreeMap<(u64, u32), Vec<u8>>,
    pending_events: Vec<NetworkEvent>,
    pending_diagnostics: Vec<(EntityId, String)>,
    pending_variables: Vec<(u64, u32, Vec<u8>)>,
    queued_frames: Vec<(ConnectionId, Vec<u8>)>,
    sim_profile: Option<NetSimProfile>,
    development_build: bool,
    simulator_compiled: bool,
    drop_reported: bool,
    reported_alterations: usize,
    welcomed: bool,
    now_seconds: f64,
}

impl Default for NetworkRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkRuntime {
    pub fn new() -> Self {
        Self {
            host: None,
            role: SessionRole::None,
            local_client_id: 0,
            connected_clients: Vec::new(),
            peers: BTreeMap::new(),
            client_by_connection: BTreeMap::new(),
            server_connection: None,
            objects: BTreeMap::new(),
            next_network_id: 1,
            next_client_id: 1,
            variables: BTreeMap::new(),
            pending_events: Vec::new(),
            pending_diagnostics: Vec::new(),
            pending_variables: Vec::new(),
            queued_frames: Vec::new(),
            sim_profile: None,
            development_build: development_build_declared(),
            simulator_compiled: SIMULATOR_COMPILED,
            drop_reported: false,
            reported_alterations: 0,
            welcomed: false,
            now_seconds: 0.0,
        }
    }

    pub fn start_host(&mut self, addr: SocketAddr, max_clients: usize) -> Result<(), String> {
        self.start_authority(addr, max_clients, SessionRole::Host)
    }

    pub fn start_server(&mut self, addr: SocketAddr, max_clients: usize) -> Result<(), String> {
        self.start_authority(addr, max_clients, SessionRole::Server)
    }

    fn start_authority(
        &mut self,
        addr: SocketAddr,
        max_clients: usize,
        role: SessionRole,
    ) -> Result<(), String> {
        if self.role != SessionRole::None {
            return Err(format!("net: {:?} session already running", self.role));
        }
        let mut host = TransportHost::bind_with_capacity(addr, max_clients)
            .map_err(|error| format!("net: bind failed: {error}"))?;
        if let Some(profile) = self.sim_profile {
            host.set_sim_profile(Some(profile));
        }
        self.host = Some(host);
        self.role = role;
        self.local_client_id = 0;
        self.next_client_id = 1;
        self.connected_clients.clear();
        self.peers.clear();
        self.client_by_connection.clear();
        if role == SessionRole::Host {
            self.connected_clients.push(0);
            self.push_event(NetworkEvent::ConnectionOutcome {
                client_id: 0,
                outcome: ConnectionOutcome::Connected,
                reason: Self::outcome_reason(ConnectionOutcome::Connected),
            });
        }
        self.push_diagnostic(
            0,
            format!(
                "net: {} {role:?} started on {addr} max_clients={max_clients}",
                self.attribution(0, 0)
            ),
        );
        Ok(())
    }

    pub fn start_client(&mut self, addr: SocketAddr) -> Result<(), String> {
        if self.role != SessionRole::None {
            return Err(format!("net: {:?} session already running", self.role));
        }
        let bind_addr: SocketAddr = if addr.is_ipv4() {
            "0.0.0.0:0"
                .parse()
                .map_err(|error| format!("net: invalid bind address: {error}"))?
        } else {
            "[::]:0"
                .parse()
                .map_err(|error| format!("net: invalid bind address: {error}"))?
        };
        let mut host =
            TransportHost::bind(bind_addr).map_err(|error| format!("net: bind failed: {error}"))?;
        if let Some(profile) = self.sim_profile {
            host.set_sim_profile(Some(profile));
        }
        let connection = host
            .connect(addr, Vec::new())
            .map_err(|error| format!("net: connect failed: {error}"))?;
        self.host = Some(host);
        self.role = SessionRole::Client;
        self.local_client_id = 0;
        self.connected_clients.clear();
        self.server_connection = Some(connection);
        self.welcomed = false;
        self.push_diagnostic(
            0,
            format!(
                "net: {} client connecting to {addr}",
                self.attribution(connection.raw(), 0)
            ),
        );
        Ok(())
    }

    pub fn shutdown(&mut self) {
        if self.role != SessionRole::None {
            let outcome = if self.role == SessionRole::Host {
                ConnectionOutcome::HostDeparture
            } else {
                ConnectionOutcome::Left
            };
            let clients = std::mem::take(&mut self.connected_clients);
            for client_id in clients {
                self.push_event(NetworkEvent::ConnectionOutcome {
                    client_id,
                    outcome,
                    reason: Self::outcome_reason(outcome),
                });
            }
            self.push_diagnostic(
                0,
                format!(
                    "net: {} session shutdown role={:?}",
                    self.attribution(0, self.local_client_id),
                    self.role
                ),
            );
        }
        self.host = None;
        self.role = SessionRole::None;
        self.local_client_id = 0;
        self.connected_clients.clear();
        self.peers.clear();
        self.client_by_connection.clear();
        self.server_connection = None;
        self.objects.clear();
        self.variables.clear();
        self.pending_variables.clear();
        self.queued_frames.clear();
        self.welcomed = false;
    }

    pub fn role(&self) -> SessionRole {
        self.role
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.host.as_ref().and_then(|host| host.local_addr().ok())
    }

    pub fn local_client_id(&self) -> u64 {
        self.local_client_id
    }

    pub fn connected_clients(&self) -> &[u64] {
        &self.connected_clients
    }

    /// Declares the kind of build this runtime serves. The network simulator
    /// is a development-only capability, so a release build holds no active
    /// simulator.
    pub fn set_development_build(&mut self, enabled: bool) {
        self.development_build = enabled;
    }

    #[cfg(test)]
    fn set_simulator_compiled(&mut self, compiled: bool) {
        self.simulator_compiled = compiled;
    }

    /// Whether this runtime serves a development build: the build carries the
    /// network simulator and the runtime declared a development build.
    pub fn is_development_build(&self) -> bool {
        self.simulator_compiled && self.development_build
    }

    /// Why this runtime cannot serve an active simulator, if it cannot. Each
    /// refusal names its own cause.
    pub fn simulator_refusal_reason(&self) -> Option<&'static str> {
        if !self.simulator_compiled {
            Some("the network simulator is not compiled into this build")
        } else if !self.development_build {
            Some("the runtime does not serve a development build")
        } else {
            None
        }
    }

    /// Activates the network simulator. A runtime that does not serve a
    /// development build refuses the profile and keeps no active simulator.
    /// The answer says whether the simulator is active.
    pub fn set_sim_profile(&mut self, profile: Option<NetSimProfile>) -> bool {
        if self.simulator_refusal_reason().is_some() {
            return false;
        }
        self.sim_profile = profile;
        if let Some(host) = self.host.as_mut() {
            host.set_sim_profile(profile);
        }
        true
    }

    pub fn set_timeouts(&mut self, connect_timeout: Duration, idle_timeout: Duration) {
        if let Some(host) = self.host.as_mut() {
            host.set_timeouts(connect_timeout, idle_timeout);
        }
    }

    pub fn spawn_object(
        &mut self,
        owner_client_id: u64,
        prefab_id: u64,
        position: [f32; 3],
        rotation: [f32; 4],
    ) -> u64 {
        match self.try_spawn_object(owner_client_id, prefab_id, position, rotation) {
            Ok(network_id) => network_id,
            Err(reason) => {
                self.push_diagnostic(
                    0,
                    format!(
                        "net: {} spawn of prefab {prefab_id} refused: {reason}",
                        self.attribution(0, self.local_client_id)
                    ),
                );
                0
            }
        }
    }

    pub fn try_spawn_object(
        &mut self,
        owner_client_id: u64,
        prefab_id: u64,
        position: [f32; 3],
        rotation: [f32; 4],
    ) -> Result<u64, String> {
        if !self.is_authority() {
            return Err(format!(
                "net: participant {} cannot spawn network object prefab {prefab_id}: only the server spawns network objects",
                self.local_client_id
            ));
        }
        let network_id = self.next_network_id;
        self.next_network_id = self.next_network_id.saturating_add(1);
        let object = NetworkObject {
            network_id,
            owner_client_id,
            prefab_id,
            position,
            rotation,
            active: true,
        };
        self.objects.insert(network_id, object.clone());
        self.push_event(NetworkEvent::ObjectSpawned {
            network_id,
            owner_client_id,
            prefab_id,
        });
        let payload = frame::encode_spawn(&object);
        self.broadcast(Channel::Reliable, &payload);
        self.push_diagnostic(
            network_id,
            format!(
                "net: {} spawned object={network_id} owner={owner_client_id} prefab={prefab_id}",
                self.attribution(0, owner_client_id)
            ),
        );
        Ok(network_id)
    }

    pub fn despawn_object(&mut self, network_id: u64) -> bool {
        if !self.is_authority() {
            self.push_diagnostic(
                network_id,
                format!(
                    "net: {} participant {} cannot despawn object={network_id}: only the server despawns network objects",
                    self.attribution(0, self.local_client_id),
                    self.local_client_id
                ),
            );
            return false;
        }
        if !self.objects.contains_key(&network_id) {
            return false;
        }
        let owner_client_id = self.object_owner(network_id);
        self.remove_object(network_id);
        let payload = frame::encode_despawn(network_id);
        self.broadcast(Channel::Reliable, &payload);
        self.push_diagnostic(
            network_id,
            format!(
                "net: {} despawned object={network_id}",
                self.attribution(0, owner_client_id)
            ),
        );
        true
    }

    pub fn set_ownership(&mut self, network_id: u64, owner_client_id: u64) -> bool {
        if !self.is_authority() {
            self.push_diagnostic(
                network_id,
                format!(
                    "net: {} participant {} cannot change ownership of object={network_id}: only the server owns network objects",
                    self.attribution(0, self.local_client_id),
                    self.local_client_id
                ),
            );
            return false;
        }
        let Some(object) = self.objects.get_mut(&network_id) else {
            return false;
        };
        object.owner_client_id = owner_client_id;
        self.push_event(NetworkEvent::OwnershipChanged {
            network_id,
            owner_client_id,
        });
        let payload = frame::encode_ownership(network_id, owner_client_id);
        self.broadcast(Channel::Reliable, &payload);
        self.push_diagnostic(
            network_id,
            format!(
                "net: {} ownership object={network_id} owner={owner_client_id}",
                self.attribution(0, owner_client_id)
            ),
        );
        true
    }

    pub fn get_object(&self, network_id: u64) -> Option<&NetworkObject> {
        self.objects.get(&network_id)
    }

    fn object_owner(&self, network_id: u64) -> u64 {
        self.objects
            .get(&network_id)
            .map(|object| object.owner_client_id)
            .unwrap_or_default()
    }

    /// The connection the client sends to, named when the session has one.
    fn server_connection_id(&self) -> u64 {
        self.server_connection
            .map(|connection| connection.raw())
            .unwrap_or_default()
    }

    /// The connection a participant holds, named when the session has one.
    fn peer_connection_id(&self, client_id: u64) -> u64 {
        self.peers
            .get(&client_id)
            .map(|connection| connection.raw())
            .unwrap_or_default()
    }

    pub fn set_variable(&mut self, network_id: u64, var_id: u32, value: Vec<u8>) -> bool {
        let Some(object) = self.objects.get(&network_id) else {
            return false;
        };
        if self.is_authority() {
            let previous = self.variables.get(&(network_id, var_id)).cloned();
            self.variables.insert((network_id, var_id), value.clone());
            self.pending_variables
                .push((network_id, var_id, value.clone()));
            self.push_event(NetworkEvent::VariableChanged {
                network_id,
                var_id,
                value,
                previous,
            });
            self.push_diagnostic(
                network_id,
                format!(
                    "net: {} variable object={network_id} var={var_id} changed",
                    self.attribution(0, self.object_owner(network_id))
                ),
            );
            return true;
        }
        if object.owner_client_id != self.local_client_id {
            self.push_diagnostic(
                network_id,
                format!(
                    "net: {} participant {} cannot write variable object={network_id} var={var_id}: the write permission is server or owner",
                    self.attribution(self.server_connection_id(), self.local_client_id),
                    self.local_client_id
                ),
            );
            return false;
        }
        let previous = self.variables.get(&(network_id, var_id)).cloned();
        self.variables.insert((network_id, var_id), value.clone());
        self.push_event(NetworkEvent::VariableChanged {
            network_id,
            var_id,
            value: value.clone(),
            previous,
        });
        let payload = frame::encode_variable_request(network_id, var_id, &value);
        if let Some(connection) = self.server_connection {
            self.send_to(connection, Channel::Reliable, &payload);
        }
        self.push_diagnostic(
            network_id,
            format!(
                "net: {} participant {} wrote variable object={network_id} var={var_id}",
                self.attribution(self.server_connection_id(), self.local_client_id),
                self.local_client_id
            ),
        );
        true
    }

    pub fn get_variable(&self, network_id: u64, var_id: u32) -> Option<&[u8]> {
        self.variables.get(&(network_id, var_id)).map(Vec::as_slice)
    }

    pub fn send_rpc(
        &mut self,
        network_id: u64,
        rpc_id: u32,
        target_client_id: Option<u64>,
        channel: Channel,
        payload: Vec<u8>,
    ) -> Result<(), String> {
        if self.role == SessionRole::None {
            return Err("net: no session is running".to_string());
        }
        let message = RpcMessage {
            network_id,
            rpc_id,
            sender_client_id: self.local_client_id,
            target_client_id,
            payload,
        };
        if self.is_authority() {
            self.dispatch_authoritative_rpc(&message, channel);
            return Ok(());
        }
        let Some(connection) = self.server_connection else {
            return Err("net: the client is not connected to a server".to_string());
        };
        let frame = frame::encode_rpc(&message, channel);
        self.send_to(connection, channel, &frame);
        self.push_diagnostic(
            network_id,
            format!(
                "net: {} rpc={rpc_id} object={network_id} sent to the server",
                self.attribution(connection.raw(), self.local_client_id)
            ),
        );
        Ok(())
    }

    pub fn build_late_join_snapshot(&self) -> LateJoinSnapshot {
        LateJoinSnapshot {
            objects: self.objects.values().cloned().collect(),
            variables: self
                .variables
                .iter()
                .map(|((network_id, var_id), value)| (*network_id, *var_id, value.clone()))
                .collect(),
        }
    }

    pub fn apply_late_join_snapshot(&mut self, snapshot: LateJoinSnapshot) {
        for object in snapshot.objects {
            let network_id = object.network_id;
            let owner_client_id = object.owner_client_id;
            let prefab_id = object.prefab_id;
            self.objects.insert(network_id, object);
            if network_id >= self.next_network_id {
                self.next_network_id = network_id.saturating_add(1);
            }
            self.push_event(NetworkEvent::ObjectSpawned {
                network_id,
                owner_client_id,
                prefab_id,
            });
        }
        for (network_id, var_id, value) in snapshot.variables {
            let previous = self.variables.get(&(network_id, var_id)).cloned();
            self.variables.insert((network_id, var_id), value.clone());
            self.push_event(NetworkEvent::VariableChanged {
                network_id,
                var_id,
                value,
                previous,
            });
        }
    }

    pub fn tick(&mut self, now_seconds: f64) {
        self.now_seconds = now_seconds;
        let polled = match self.host.as_mut() {
            Some(host) => host.poll_events(),
            None => return,
        };
        let events = match polled {
            Ok(events) => events,
            Err(error) => {
                self.push_diagnostic(
                    0,
                    format!(
                        "net: {} transport poll failed: {error}",
                        self.attribution(0, self.local_client_id)
                    ),
                );
                return;
            }
        };
        for event in events {
            match event {
                TransportEvent::Connected(connection) => self.handle_connected(connection),
                TransportEvent::Message {
                    conn,
                    channel,
                    payload,
                } => self.handle_message(conn, channel, payload),
                TransportEvent::Disconnected(connection, reason) => {
                    self.handle_disconnected(connection, reason);
                }
            }
        }
        self.report_simulator_alterations();
        self.flush_variable_batch();
    }

    /// Surfaces the development-only simulator's alterations as tagged events
    /// so the engine, not the caller, names what the simulator changed.
    fn report_simulator_alterations(&mut self) {
        let Some(host) = self.host.as_ref() else {
            return;
        };
        let alterations = host.sim_alterations();
        if alterations.len() <= self.reported_alterations {
            return;
        }
        for alteration in &alterations[self.reported_alterations..] {
            let tag = match alteration {
                SimAlteration::Delivered => "sim:delivered".to_string(),
                SimAlteration::Delayed(milliseconds) => format!("sim:delayed:{milliseconds}"),
                SimAlteration::Jittered(milliseconds) => format!("sim:jittered:{milliseconds}"),
                SimAlteration::Dropped => "sim:dropped".to_string(),
                SimAlteration::Duplicated => "sim:duplicated".to_string(),
            };
            self.push_event(NetworkEvent::SimulatorAlteration { tag: tag.clone() });
            self.push_diagnostic(
                0,
                format!("net: {} {tag}", self.attribution(0, self.local_client_id)),
            );
        }
        self.reported_alterations = alterations.len();
    }

    pub fn drain_events(&mut self) -> Vec<NetworkEvent> {
        self.drop_reported = false;
        std::mem::take(&mut self.pending_events)
    }

    pub fn drain_diagnostics(&mut self) -> Vec<(EntityId, String)> {
        std::mem::take(&mut self.pending_diagnostics)
    }

    pub fn map_disconnect_reason(reason: &DisconnectReason) -> ConnectionOutcome {
        match reason {
            DisconnectReason::Closed => ConnectionOutcome::Left,
            DisconnectReason::Timeout => ConnectionOutcome::Timeout,
            DisconnectReason::Refused(_) => ConnectionOutcome::Refused,
            DisconnectReason::Unreachable => ConnectionOutcome::Unreachable,
            DisconnectReason::Full => ConnectionOutcome::Full,
            DisconnectReason::AuthFailed => ConnectionOutcome::AuthFailed,
            DisconnectReason::VersionMismatch => ConnectionOutcome::VersionMismatch,
            DisconnectReason::HostDeparture => ConnectionOutcome::HostDeparture,
        }
    }

    /// The human-readable reason that names why an outcome happened.
    pub fn outcome_reason(outcome: ConnectionOutcome) -> String {
        match outcome {
            ConnectionOutcome::Connected => "the participant joined the session".to_string(),
            ConnectionOutcome::Refused => "the server refused the connection".to_string(),
            ConnectionOutcome::Unreachable => "the server is unreachable".to_string(),
            ConnectionOutcome::Full => "the session reached its client capacity".to_string(),
            ConnectionOutcome::AuthFailed => "the server refused the credentials".to_string(),
            ConnectionOutcome::VersionMismatch => {
                "the peer speaks another protocol version".to_string()
            }
            ConnectionOutcome::Timeout => "the connection timed out".to_string(),
            ConnectionOutcome::HostDeparture => "the host left the session".to_string(),
            ConnectionOutcome::Left => "the participant left the session".to_string(),
        }
    }

    /// The reason text a transport disconnect carries, named for the outcome.
    pub fn disconnect_reason_text(reason: &DisconnectReason) -> String {
        match reason {
            DisconnectReason::Refused(text) => text.clone(),
            other => Self::outcome_reason(Self::map_disconnect_reason(other)),
        }
    }

    fn is_authority(&self) -> bool {
        !matches!(self.role, SessionRole::Client)
    }

    fn attribution(&self, connection: u64, participant: u64) -> String {
        format!(
            "t={:.3} conn={connection} participant={participant}",
            self.now_seconds
        )
    }

    fn push_diagnostic(&mut self, entity: u64, message: String) {
        self.pending_diagnostics
            .push((EntityId::new(entity), message));
    }

    /// Queues a network event. The queue is capped, so a caller that never
    /// polls costs a bounded amount of memory; the oldest event is dropped
    /// and the drop is reported once per burst.
    fn push_event(&mut self, event: NetworkEvent) {
        if self.pending_events.len() >= MAX_PENDING_EVENTS {
            self.pending_events.remove(0);
            if !self.drop_reported {
                self.drop_reported = true;
                self.push_diagnostic(
                    0,
                    format!(
                        "net: the pending network event queue is capped at {MAX_PENDING_EVENTS}; the oldest event was dropped"
                    ),
                );
            }
        }
        self.pending_events.push(event);
    }

    fn send_to(&mut self, connection: ConnectionId, channel: Channel, payload: &[u8]) {
        let result = match self.host.as_mut() {
            Some(host) => host.send(connection, channel, payload),
            None => return,
        };
        if let Err(error) = result {
            self.push_diagnostic(
                0,
                format!(
                    "net: {} send failed: {error}",
                    self.attribution(connection.raw(), self.local_client_id)
                ),
            );
        }
    }

    fn broadcast(&mut self, channel: Channel, payload: &[u8]) {
        let connections: Vec<ConnectionId> = self.peers.values().copied().collect();
        for connection in connections {
            self.send_to(connection, channel, payload);
        }
    }

    fn handle_connected(&mut self, connection: ConnectionId) {
        if !self.is_authority() {
            self.server_connection = Some(connection);
            self.push_diagnostic(
                0,
                format!(
                    "net: {} transport connected to the server",
                    self.attribution(connection.raw(), self.local_client_id)
                ),
            );
            return;
        }
        let client_id = self.next_client_id;
        self.next_client_id = self.next_client_id.saturating_add(1);
        self.peers.insert(client_id, connection);
        self.client_by_connection
            .insert(connection.raw(), client_id);
        if !self.connected_clients.contains(&client_id) {
            self.connected_clients.push(client_id);
        }
        self.push_event(NetworkEvent::ConnectionOutcome {
            client_id,
            outcome: ConnectionOutcome::Connected,
            reason: Self::outcome_reason(ConnectionOutcome::Connected),
        });
        self.push_diagnostic(
            0,
            format!(
                "net: {} participant={client_id} connected",
                self.attribution(connection.raw(), client_id)
            ),
        );
        let snapshot = self.build_late_join_snapshot();
        let payload = frame::encode_welcome(client_id, &snapshot);
        self.send_to(connection, Channel::Reliable, &payload);
    }

    fn handle_disconnected(&mut self, connection: ConnectionId, reason: DisconnectReason) {
        let outcome = Self::map_disconnect_reason(&reason);
        let text = Self::disconnect_reason_text(&reason);
        if !self.is_authority() {
            let client_id = self.local_client_id;
            self.connected_clients.clear();
            self.push_event(NetworkEvent::ConnectionOutcome {
                client_id,
                outcome,
                reason: text.clone(),
            });
            self.push_diagnostic(
                0,
                format!(
                    "net: {} participant={client_id} disconnected from the server outcome={outcome:?} reason={text}",
                    self.attribution(connection.raw(), client_id)
                ),
            );
            return;
        }
        let Some(client_id) = self.client_by_connection.get(&connection.raw()).copied() else {
            self.push_event(NetworkEvent::ConnectionOutcome {
                client_id: connection.raw(),
                outcome,
                reason: text.clone(),
            });
            self.push_diagnostic(
                0,
                format!(
                    "net: {} disconnected outcome={outcome:?} reason={text}",
                    self.attribution(connection.raw(), connection.raw())
                ),
            );
            return;
        };
        self.peers.remove(&client_id);
        self.client_by_connection.remove(&connection.raw());
        self.connected_clients.retain(|id| *id != client_id);
        self.push_event(NetworkEvent::ConnectionOutcome {
            client_id,
            outcome,
            reason: text.clone(),
        });
        self.push_diagnostic(
            0,
            format!(
                "net: {} participant={client_id} disconnected outcome={outcome:?} reason={text}",
                self.attribution(connection.raw(), client_id)
            ),
        );
    }

    fn handle_message(&mut self, connection: ConnectionId, _channel: Channel, payload: Vec<u8>) {
        let kind = payload.first().copied().unwrap_or_default();
        if !self.is_authority() && !self.welcomed && kind != frame::KIND_WELCOME {
            self.queued_frames.push((connection, payload));
            return;
        }
        self.apply_frame(connection, payload);
    }

    fn apply_frame(&mut self, connection: ConnectionId, payload: Vec<u8>) {
        let kind = payload.first().copied().unwrap_or_default();
        match kind {
            frame::KIND_SPAWN => {
                if let Some(object) = frame::decode_spawn(&payload) {
                    self.apply_spawn(connection, object);
                }
            }
            frame::KIND_DESPAWN => {
                if let Some(network_id) = frame::decode_despawn(&payload) {
                    self.remove_object(network_id);
                    self.push_diagnostic(
                        network_id,
                        format!(
                            "net: {} object={network_id} despawned",
                            self.attribution(connection.raw(), self.local_client_id)
                        ),
                    );
                }
            }
            frame::KIND_OWNERSHIP => {
                if let Some((network_id, owner_client_id)) = frame::decode_ownership(&payload) {
                    if let Some(object) = self.objects.get_mut(&network_id) {
                        object.owner_client_id = owner_client_id;
                    }
                    self.push_event(NetworkEvent::OwnershipChanged {
                        network_id,
                        owner_client_id,
                    });
                    self.push_diagnostic(
                        network_id,
                        format!(
                            "net: {} ownership object={network_id} owner={owner_client_id}",
                            self.attribution(connection.raw(), owner_client_id)
                        ),
                    );
                }
            }
            frame::KIND_VARIABLES => {
                if let Some(entries) = frame::decode_variables(&payload) {
                    self.apply_variable_batch(connection, entries);
                }
            }
            frame::KIND_VARIABLE_REQUEST => {
                if let Some((network_id, var_id, value)) = frame::decode_variable_request(&payload)
                {
                    self.apply_variable_request(connection, network_id, var_id, value);
                }
            }
            frame::KIND_RPC => {
                if let Some((message, channel)) = frame::decode_rpc(&payload) {
                    if self.is_authority() {
                        self.handle_authoritative_rpc(connection, message, channel);
                    } else {
                        self.deliver_rpc(connection, message);
                    }
                }
            }
            frame::KIND_REJECTED => {
                if let Some((network_id, rpc_id, sender_client_id, reason)) =
                    frame::decode_rejected(&payload)
                {
                    self.push_event(NetworkEvent::RpcRejected {
                        network_id,
                        rpc_id,
                        sender_client_id,
                        reason: reason.clone(),
                    });
                    self.push_diagnostic(
                        network_id,
                        format!(
                            "net: {} rpc={rpc_id} rejected: {reason}",
                            self.attribution(connection.raw(), sender_client_id)
                        ),
                    );
                }
            }
            frame::KIND_WELCOME => {
                if let Some((client_id, snapshot)) = frame::decode_welcome(&payload) {
                    self.apply_welcome(connection, client_id, snapshot);
                }
            }
            _ => {
                self.push_diagnostic(
                    0,
                    format!(
                        "net: {} unknown frame kind={kind}",
                        self.attribution(connection.raw(), self.local_client_id)
                    ),
                );
            }
        }
    }

    fn apply_spawn(&mut self, connection: ConnectionId, object: NetworkObject) {
        let network_id = object.network_id;
        let owner_client_id = object.owner_client_id;
        let prefab_id = object.prefab_id;
        self.objects.insert(network_id, object);
        if network_id >= self.next_network_id {
            self.next_network_id = network_id.saturating_add(1);
        }
        self.push_event(NetworkEvent::ObjectSpawned {
            network_id,
            owner_client_id,
            prefab_id,
        });
        self.push_diagnostic(
            network_id,
            format!(
                "net: {} participant={owner_client_id} spawned object={network_id} prefab={prefab_id}",
                self.attribution(connection.raw(), owner_client_id)
            ),
        );
    }

    fn apply_variable_batch(
        &mut self,
        connection: ConnectionId,
        entries: Vec<(u64, u32, Vec<u8>)>,
    ) {
        for (network_id, var_id, value) in entries {
            let previous = self.variables.get(&(network_id, var_id)).cloned();
            self.variables.insert((network_id, var_id), value.clone());
            self.push_event(NetworkEvent::VariableChanged {
                network_id,
                var_id,
                value,
                previous,
            });
            self.push_diagnostic(
                network_id,
                format!(
                    "net: {} variable object={network_id} var={var_id} replicated",
                    self.attribution(connection.raw(), self.local_client_id)
                ),
            );
        }
    }

    fn apply_variable_request(
        &mut self,
        connection: ConnectionId,
        network_id: u64,
        var_id: u32,
        value: Vec<u8>,
    ) {
        let sender = self
            .client_by_connection
            .get(&connection.raw())
            .copied()
            .unwrap_or_default();
        let owner = self
            .objects
            .get(&network_id)
            .map(|object| object.owner_client_id)
            .unwrap_or_default();
        if sender != owner {
            self.push_diagnostic(
                network_id,
                format!(
                    "net: {} participant={sender} cannot write variable object={network_id} var={var_id}: the write permission is server or owner",
                    self.attribution(connection.raw(), sender)
                ),
            );
            return;
        }
        let previous = self.variables.get(&(network_id, var_id)).cloned();
        self.variables.insert((network_id, var_id), value.clone());
        self.pending_variables
            .push((network_id, var_id, value.clone()));
        self.push_event(NetworkEvent::VariableChanged {
            network_id,
            var_id,
            value,
            previous,
        });
        self.push_diagnostic(
            network_id,
            format!(
                "net: {} participant={sender} wrote variable object={network_id} var={var_id}",
                self.attribution(connection.raw(), sender)
            ),
        );
    }

    fn apply_welcome(
        &mut self,
        connection: ConnectionId,
        client_id: u64,
        snapshot: LateJoinSnapshot,
    ) {
        self.local_client_id = client_id;
        self.welcomed = true;
        self.connected_clients.clear();
        self.connected_clients.push(client_id);
        self.apply_late_join_snapshot(snapshot);
        self.push_event(NetworkEvent::ConnectionOutcome {
            client_id,
            outcome: ConnectionOutcome::Connected,
            reason: Self::outcome_reason(ConnectionOutcome::Connected),
        });
        self.push_diagnostic(
            0,
            format!(
                "net: {} participant={client_id} joined the session",
                self.attribution(connection.raw(), client_id)
            ),
        );
        let queued = std::mem::take(&mut self.queued_frames);
        for (queued_connection, payload) in queued {
            self.apply_frame(queued_connection, payload);
        }
    }

    fn dispatch_authoritative_rpc(&mut self, message: &RpcMessage, channel: Channel) {
        let payload = frame::encode_rpc(message, channel);
        match message.target_client_id {
            Some(target) => {
                if target == self.local_client_id && self.role == SessionRole::Host {
                    self.deliver_rpc_event(message.clone());
                    return;
                }
                let Some(connection) = self.peers.get(&target).copied() else {
                    self.push_diagnostic(
                        message.network_id,
                        format!(
                            "net: {} rpc={} object={} targets unknown participant={target}",
                            self.attribution(
                                self.peer_connection_id(message.sender_client_id),
                                message.sender_client_id
                            ),
                            message.rpc_id,
                            message.network_id
                        ),
                    );
                    return;
                };
                self.send_to(connection, channel, &payload);
                let rpc_id = message.rpc_id;
                let network_id = message.network_id;
                self.push_diagnostic(
                    network_id,
                    format!(
                        "net: {} rpc={rpc_id} object={network_id} targeted participant={target}",
                        self.attribution(connection.raw(), target)
                    ),
                );
            }
            None => {
                if self.role == SessionRole::Host {
                    self.deliver_rpc_event(message.clone());
                }
                self.broadcast(channel, &payload);
            }
        }
    }

    fn handle_authoritative_rpc(
        &mut self,
        connection: ConnectionId,
        mut message: RpcMessage,
        channel: Channel,
    ) {
        let sender = self
            .client_by_connection
            .get(&connection.raw())
            .copied()
            .unwrap_or(message.sender_client_id);
        message.sender_client_id = sender;
        match message.target_client_id {
            None => {
                let owner = self
                    .objects
                    .get(&message.network_id)
                    .map(|object| object.owner_client_id);
                match owner {
                    Some(owner) if owner == sender => {
                        self.deliver_rpc_event(message.clone());
                        self.push_diagnostic(
                            message.network_id,
                            format!(
                                "net: {} rpc={} object={} ran on the server",
                                self.attribution(connection.raw(), sender),
                                message.rpc_id,
                                message.network_id
                            ),
                        );
                    }
                    Some(owner) => {
                        let reason = format!(
                            "rpc {} on network object {} rejected: participant {} does not own the object owned by participant {}",
                            message.rpc_id, message.network_id, sender, owner
                        );
                        self.reject_rpc(connection, &message, reason);
                    }
                    None => {
                        let reason = format!(
                            "rpc {} on network object {} rejected: participant {} does not own the unknown object",
                            message.rpc_id, message.network_id, sender
                        );
                        self.reject_rpc(connection, &message, reason);
                    }
                }
            }
            Some(target) => {
                if target == self.local_client_id && self.role == SessionRole::Host {
                    self.deliver_rpc_event(message.clone());
                    return;
                }
                let Some(target_connection) = self.peers.get(&target).copied() else {
                    let reason = format!(
                        "rpc {} on network object {} rejected: participant {} targets the unknown participant {}",
                        message.rpc_id, message.network_id, sender, target
                    );
                    self.reject_rpc(connection, &message, reason);
                    return;
                };
                let payload = frame::encode_rpc(&message, channel);
                self.send_to(target_connection, channel, &payload);
                self.push_diagnostic(
                    message.network_id,
                    format!(
                        "net: {} rpc={} object={} relayed to participant={target}",
                        self.attribution(target_connection.raw(), target),
                        message.rpc_id,
                        message.network_id
                    ),
                );
            }
        }
    }

    fn deliver_rpc(&mut self, connection: ConnectionId, message: RpcMessage) {
        let addressed_elsewhere = message
            .target_client_id
            .is_some_and(|target| target != self.local_client_id);
        if addressed_elsewhere {
            return;
        }
        self.deliver_rpc_event(message.clone());
        let rpc_id = message.rpc_id;
        let network_id = message.network_id;
        let sender_client_id = message.sender_client_id;
        self.push_diagnostic(
            network_id,
            format!(
                "net: {} rpc={rpc_id} object={network_id} sender={sender_client_id} delivered",
                self.attribution(connection.raw(), sender_client_id)
            ),
        );
    }

    fn deliver_rpc_event(&mut self, message: RpcMessage) {
        self.push_event(NetworkEvent::RpcReceived(message));
    }

    fn reject_rpc(&mut self, connection: ConnectionId, message: &RpcMessage, reason: String) {
        self.push_event(NetworkEvent::RpcRejected {
            network_id: message.network_id,
            rpc_id: message.rpc_id,
            sender_client_id: message.sender_client_id,
            reason: reason.clone(),
        });
        let payload = frame::encode_rejected(
            message.network_id,
            message.rpc_id,
            message.sender_client_id,
            &reason,
        );
        self.send_to(connection, Channel::Reliable, &payload);
        self.push_diagnostic(
            message.network_id,
            format!(
                "net: {} {reason}",
                self.attribution(connection.raw(), message.sender_client_id)
            ),
        );
    }

    fn remove_object(&mut self, network_id: u64) {
        self.objects.remove(&network_id);
        self.variables.retain(|(id, _), _| *id != network_id);
        self.push_event(NetworkEvent::ObjectDespawned { network_id });
    }

    fn flush_variable_batch(&mut self) {
        if !self.is_authority() || self.pending_variables.is_empty() {
            return;
        }
        let batch = std::mem::take(&mut self.pending_variables);
        let payload = frame::encode_variables(&batch);
        self.broadcast(Channel::Unreliable, &payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, SocketAddrV4};
    use std::time::Instant;

    fn loopback() -> SocketAddr {
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
    }

    struct Harness {
        runtimes: Vec<NetworkRuntime>,
        events: Vec<(usize, NetworkEvent)>,
        diagnostics: Vec<(EntityId, String)>,
        time: f64,
    }

    impl Harness {
        fn new(runtimes: Vec<NetworkRuntime>) -> Self {
            Self {
                runtimes,
                events: Vec::new(),
                diagnostics: Vec::new(),
                time: 0.0,
            }
        }

        fn tick(&mut self) {
            let time = self.time + 0.01;
            self.time = time;
            let mut collected = Vec::new();
            let mut diagnostics = Vec::new();
            for (index, runtime) in self.runtimes.iter_mut().enumerate() {
                runtime.tick(time);
                for event in runtime.drain_events() {
                    collected.push((index, event));
                }
                diagnostics.extend(runtime.drain_diagnostics());
            }
            self.events.extend(collected);
            self.diagnostics.extend(diagnostics);
        }

        fn tick_rounds(&mut self, rounds: usize) {
            for _ in 0..rounds {
                self.tick();
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        fn wait_for(
            &mut self,
            mut predicate: impl FnMut(&[(usize, NetworkEvent)]) -> bool,
        ) -> bool {
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                self.tick();
                if predicate(&self.events) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            false
        }
    }

    fn connected_to(events: &[(usize, NetworkEvent)], index: usize) -> bool {
        events.iter().any(|(event_index, event)| {
            *event_index == index
                && matches!(
                    event,
                    NetworkEvent::ConnectionOutcome {
                        outcome: ConnectionOutcome::Connected,
                        ..
                    }
                )
        })
    }

    fn spawned(
        events: &[(usize, NetworkEvent)],
        index: usize,
        network_id: u64,
    ) -> Option<(u64, u64)> {
        events.iter().find_map(|(event_index, event)| {
            if *event_index != index {
                return None;
            }
            match event {
                NetworkEvent::ObjectSpawned {
                    network_id: id,
                    owner_client_id,
                    prefab_id,
                } if *id == network_id => Some((*owner_client_id, *prefab_id)),
                _ => None,
            }
        })
    }

    fn variable(
        events: &[(usize, NetworkEvent)],
        index: usize,
        network_id: u64,
        var_id: u32,
    ) -> Option<Vec<u8>> {
        events.iter().find_map(|(event_index, event)| {
            if *event_index != index {
                return None;
            }
            match event {
                NetworkEvent::VariableChanged {
                    network_id: id,
                    var_id: vid,
                    value,
                    ..
                } if *id == network_id && *vid == var_id => Some(value.clone()),
                _ => None,
            }
        })
    }

    fn has_variable(
        events: &[(usize, NetworkEvent)],
        index: usize,
        network_id: u64,
        var_id: u32,
        value: &[u8],
    ) -> bool {
        events.iter().any(|(event_index, event)| {
            if *event_index != index {
                return false;
            }
            match event {
                NetworkEvent::VariableChanged {
                    network_id: id,
                    var_id: vid,
                    value: observed,
                    ..
                } if *id == network_id && *vid == var_id => observed.as_slice() == value,
                _ => false,
            }
        })
    }

    fn rejected(
        events: &[(usize, NetworkEvent)],
        index: usize,
        rpc_id: u32,
    ) -> Option<(u64, u64, String)> {
        events.iter().find_map(|(event_index, event)| {
            if *event_index != index {
                return None;
            }
            match event {
                NetworkEvent::RpcRejected {
                    network_id,
                    rpc_id: id,
                    sender_client_id,
                    reason,
                } if *id == rpc_id => Some((*network_id, *sender_client_id, reason.clone())),
                _ => None,
            }
        })
    }

    fn received_rpc(
        events: &[(usize, NetworkEvent)],
        index: usize,
        rpc_id: u32,
    ) -> Option<RpcMessage> {
        events.iter().find_map(|(event_index, event)| {
            if *event_index != index {
                return None;
            }
            match event {
                NetworkEvent::RpcReceived(message) if message.rpc_id == rpc_id => {
                    Some(message.clone())
                }
                _ => None,
            }
        })
    }

    fn start_host() -> (NetworkRuntime, SocketAddr) {
        let mut host = NetworkRuntime::new();
        let started = host.start_host(loopback(), 4);
        assert!(started.is_ok(), "the host must start: {started:?}");
        assert!(
            host.local_addr().is_some(),
            "the host must have a bound address"
        );
        let addr = host.local_addr().unwrap_or_else(loopback);
        (host, addr)
    }

    fn start_client(addr: SocketAddr) -> NetworkRuntime {
        let mut client = NetworkRuntime::new();
        let started = client.start_client(addr);
        assert!(started.is_ok(), "the client must start: {started:?}");
        client
    }

    #[test]
    fn nine_connection_outcomes_are_distinct() {
        let outcomes = [
            ConnectionOutcome::Connected,
            ConnectionOutcome::Refused,
            ConnectionOutcome::Unreachable,
            ConnectionOutcome::Full,
            ConnectionOutcome::AuthFailed,
            ConnectionOutcome::VersionMismatch,
            ConnectionOutcome::Timeout,
            ConnectionOutcome::HostDeparture,
            ConnectionOutcome::Left,
        ];
        for (i, a) in outcomes.iter().enumerate() {
            for (j, b) in outcomes.iter().enumerate() {
                if i == j {
                    assert_eq!(a, b);
                } else {
                    assert_ne!(a, b);
                }
            }
        }
    }

    #[test]
    fn spawn_variable_and_late_join_snapshot_roundtrip() {
        let mut net = NetworkRuntime::new();
        let nid = net.spawn_object(1, 42, [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]);
        net.set_variable(nid, 7, vec![10, 20, 30]);
        let snapshot = net.build_late_join_snapshot();

        let mut joiner = NetworkRuntime::new();
        joiner.apply_late_join_snapshot(snapshot);
        let obj = joiner.get_object(nid);
        assert_eq!(
            obj.map(|object| (object.owner_client_id, object.prefab_id)),
            Some((1, 42))
        );
        assert_eq!(joiner.get_variable(nid, 7), Some(&[10, 20, 30][..]));
    }

    #[test]
    fn net_host_and_client_replicate_a_server_spawn() {
        let (host, addr) = start_host();
        let client = start_client(addr);
        let mut harness = Harness::new(vec![host, client]);
        assert!(
            harness.wait_for(|events| connected_to(events, 1)),
            "the client must connect to the host"
        );
        assert_eq!(harness.runtimes[0].role(), SessionRole::Host);
        assert_eq!(harness.runtimes[1].role(), SessionRole::Client);
        let client_id = harness.runtimes[1].local_client_id();
        assert_ne!(client_id, 0, "the client must learn its participant id");

        let network_id =
            harness.runtimes[0].spawn_object(client_id, 42, [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]);
        assert_ne!(network_id, 0, "the server must spawn the object");
        assert!(
            harness.wait_for(|events| spawned(events, 1, network_id).is_some()),
            "the client must observe the spawn"
        );
        assert_eq!(
            spawned(&harness.events, 1, network_id),
            Some((client_id, 42))
        );
        assert_eq!(
            harness.runtimes[1].get_object(network_id).map(|object| (
                object.network_id,
                object.prefab_id,
                object.position
            )),
            Some((network_id, 42, [1.0, 2.0, 3.0]))
        );
    }

    #[test]
    fn net_a_client_cannot_spawn_or_despawn() {
        let (host, addr) = start_host();
        let client = start_client(addr);
        let mut harness = Harness::new(vec![host, client]);
        assert!(
            harness.wait_for(|events| connected_to(events, 1)),
            "the client must connect to the host"
        );
        let refused = harness.runtimes[1].try_spawn_object(1, 42, [0.0; 3], [0.0; 4]);
        assert!(
            refused.is_err(),
            "a client must not spawn network objects: {refused:?}"
        );
        let reason = refused.err().unwrap_or_default();
        assert!(
            reason.contains("42"),
            "the refusal must name the object: {reason}"
        );
        assert_eq!(
            harness.runtimes[1].spawn_object(1, 42, [0.0; 3], [0.0; 4]),
            0
        );
        assert!(
            !harness.runtimes[1].despawn_object(1),
            "a client must not despawn network objects"
        );
    }

    #[test]
    fn net_server_variable_change_reaches_the_client() {
        let (host, addr) = start_host();
        let client = start_client(addr);
        let mut harness = Harness::new(vec![host, client]);
        assert!(
            harness.wait_for(|events| connected_to(events, 1)),
            "the client must connect to the host"
        );
        let client_id = harness.runtimes[1].local_client_id();
        let network_id = harness.runtimes[0].spawn_object(client_id, 7, [0.0; 3], [0.0; 4]);
        let written = harness.runtimes[0].set_variable(network_id, 3, vec![10, 20, 30]);
        assert!(written, "the server must write the variable");
        assert!(
            harness.wait_for(|events| variable(events, 1, network_id, 3).is_some()),
            "the client must observe the variable change"
        );
        assert_eq!(
            variable(&harness.events, 1, network_id, 3),
            Some(vec![10, 20, 30])
        );
        assert_eq!(
            harness.runtimes[1].get_variable(network_id, 3),
            Some(&[10, 20, 30][..])
        );
    }

    #[test]
    fn net_non_owner_server_rpc_is_rejected() {
        let (host, addr) = start_host();
        let client = start_client(addr);
        let mut harness = Harness::new(vec![host, client]);
        assert!(
            harness.wait_for(|events| connected_to(events, 1)),
            "the client must connect to the host"
        );
        let client_id = harness.runtimes[1].local_client_id();
        let network_id = harness.runtimes[0].spawn_object(0, 42, [0.0; 3], [0.0; 4]);
        let sent =
            harness.runtimes[1].send_rpc(network_id, 99, None, Channel::Reliable, vec![1, 2, 3]);
        assert!(sent.is_ok(), "the client must send the rpc: {sent:?}");
        assert!(
            harness.wait_for(|events| rejected(events, 1, 99).is_some()),
            "the caller must observe the rejection"
        );
        let rejection = rejected(&harness.events, 1, 99);
        assert!(rejection.is_some(), "the caller must observe the rejection");
        let (rejected_network_id, sender, reason) = rejection.unwrap_or_default();
        assert_eq!(rejected_network_id, network_id);
        assert_eq!(sender, client_id);
        assert!(
            reason.contains("99"),
            "the rejection must name the rpc: {reason}"
        );
        assert!(
            reason.contains(client_id.to_string().as_str()),
            "the rejection must name the caller: {reason}"
        );
    }

    #[test]
    fn net_targeted_rpc_reaches_only_its_target() {
        let (host, addr) = start_host();
        let first = start_client(addr);
        let mut harness = Harness::new(vec![host, first]);
        assert!(
            harness.wait_for(|events| connected_to(events, 1)),
            "the first client must connect to the host"
        );
        let second = start_client(addr);
        harness.runtimes.push(second);
        assert!(
            harness.wait_for(|events| connected_to(events, 2)),
            "the second client must connect to the host"
        );
        let target = harness.runtimes[1].local_client_id();
        let network_id = harness.runtimes[0].spawn_object(0, 42, [0.0; 3], [0.0; 4]);
        let sent = harness.runtimes[0].send_rpc(
            network_id,
            5,
            Some(target),
            Channel::Reliable,
            vec![7, 7],
        );
        assert!(sent.is_ok(), "the host must send the rpc: {sent:?}");
        assert!(
            harness.wait_for(|events| received_rpc(events, 1, 5).is_some()),
            "the targeted client must observe the rpc"
        );
        harness.tick_rounds(10);
        assert!(
            received_rpc(&harness.events, 2, 5).is_none(),
            "the other participant must not observe the targeted rpc"
        );
    }

    #[test]
    fn net_late_joiner_receives_the_snapshot_before_the_deltas() {
        let (host, addr) = start_host();
        let first = start_client(addr);
        let mut harness = Harness::new(vec![host, first]);
        assert!(
            harness.wait_for(|events| connected_to(events, 1)),
            "the first client must connect to the host"
        );
        let network_id = harness.runtimes[0].spawn_object(0, 42, [0.0; 3], [0.0; 4]);
        assert!(harness.runtimes[0].set_variable(network_id, 5, vec![1]));
        harness.tick_rounds(5);

        let late = start_client(addr);
        harness.runtimes.push(late);
        assert!(
            harness.wait_for(|events| connected_to(events, 2)),
            "the late joiner must connect to the host"
        );
        assert_eq!(
            spawned(&harness.events, 2, network_id),
            Some((0, 42)),
            "the late joiner must receive the spawn table"
        );
        assert_eq!(
            variable(&harness.events, 2, network_id, 5),
            Some(vec![1]),
            "the late joiner must receive the current variable values"
        );
        assert!(harness.runtimes[0].set_variable(network_id, 5, vec![2]));
        assert!(
            harness.wait_for(|events| has_variable(events, 2, network_id, 5, &[2])),
            "the late joiner must observe the delta"
        );
        let snapshot_index = harness
            .events
            .iter()
            .position(|(index, event)| {
                *index == 2
                    && matches!(
                        event,
                        NetworkEvent::VariableChanged { value, .. } if value.as_slice() == [1]
                    )
            })
            .unwrap_or_default();
        let delta_index = harness
            .events
            .iter()
            .position(|(index, event)| {
                *index == 2
                    && matches!(
                        event,
                        NetworkEvent::VariableChanged { value, .. } if value.as_slice() == [2]
                    )
            })
            .unwrap_or_default();
        assert!(
            snapshot_index < delta_index,
            "the snapshot must arrive before the delta"
        );
    }

    #[test]
    fn net_idle_timeout_produces_the_timeout_outcome() {
        let mut server = NetworkRuntime::new();
        let started = server.start_server(loopback(), 4);
        assert!(started.is_ok(), "the server must start: {started:?}");
        assert!(
            server.local_addr().is_some(),
            "the server must have a bound address"
        );
        let addr = server.local_addr().unwrap_or_else(loopback);
        server.set_timeouts(Duration::from_secs(5), Duration::from_millis(150));
        let mut client = NetworkRuntime::new();
        let connected = client.start_client(addr);
        assert!(connected.is_ok(), "the client must start: {connected:?}");

        let mut time = 0.0;
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && client.local_client_id() == 0 {
            time += 0.01;
            server.tick(time);
            client.tick(time);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_ne!(
            client.local_client_id(),
            0,
            "the client must connect to the server"
        );

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut outcomes = Vec::new();
        while Instant::now() < deadline {
            time += 0.01;
            server.tick(time);
            for event in server.drain_events() {
                if let NetworkEvent::ConnectionOutcome { outcome: value, .. } = event {
                    outcomes.push(value);
                }
            }
            if outcomes.contains(&ConnectionOutcome::Timeout) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            outcomes.contains(&ConnectionOutcome::Timeout),
            "the idle timeout must produce the timeout outcome: {outcomes:?}"
        );
    }

    #[test]
    fn the_player_loop_network_update_entry_drives_two_runtime_sessions() {
        use crate::runtime::Runtime;

        let built = Runtime::new();
        assert!(built.is_ok(), "the host runtime must build");
        let mut host = match built {
            Ok(runtime) => runtime,
            Err(_) => return,
        };
        let built = Runtime::new();
        assert!(built.is_ok(), "the client runtime must build");
        let mut client = match built {
            Ok(runtime) => runtime,
            Err(_) => return,
        };
        let started = host.network.start_host(loopback(), 4);
        assert!(started.is_ok(), "the host must start: {started:?}");
        let addr = host.network.local_addr();
        assert!(addr.is_some(), "the host must have a bound address");
        let addr = addr.unwrap_or_else(loopback);
        let joined = client.network.start_client(addr);
        assert!(joined.is_ok(), "the client must start: {joined:?}");

        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && client.network.local_client_id() == 0 {
            let ticked = host.tick(0.01);
            assert!(ticked.is_ok(), "the host runtime must tick");
            let ticked = client.tick(0.01);
            assert!(ticked.is_ok(), "the client runtime must tick");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_ne!(
            client.network.local_client_id(),
            0,
            "the PlayerLoop NetworkUpdate entry must connect the client to the host"
        );

        let client_id = client.network.local_client_id();
        let network_id = host.network.spawn_object(client_id, 42, [0.0; 3], [0.0; 4]);
        assert_ne!(network_id, 0, "the host must spawn the network object");
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && client.network.get_object(network_id).is_none() {
            let ticked = host.tick(0.01);
            assert!(ticked.is_ok(), "the host runtime must tick");
            let ticked = client.tick(0.01);
            assert!(ticked.is_ok(), "the client runtime must tick");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            client.network.get_object(network_id).is_some(),
            "the replicated spawn must reach the client through the PlayerLoop"
        );
    }

    #[test]
    fn net_every_attribution_record_names_the_connection() {
        let (host, addr) = start_host();
        let client = start_client(addr);
        let mut harness = Harness::new(vec![host, client]);
        assert!(
            harness.wait_for(|events| connected_to(events, 1)),
            "the client must connect to the host"
        );
        let client_id = harness.runtimes[1].local_client_id();
        let network_id = harness.runtimes[0].spawn_object(client_id, 42, [0.0; 3], [0.0; 4]);
        assert!(harness.runtimes[0].set_variable(network_id, 3, vec![1]));
        let sent = harness.runtimes[0].send_rpc(network_id, 5, None, Channel::Reliable, vec![1]);
        assert!(sent.is_ok(), "the host must send the rpc: {sent:?}");
        harness.tick_rounds(10);
        assert!(
            !harness.diagnostics.is_empty(),
            "the session must produce attribution records"
        );
        for (_, message) in &harness.diagnostics {
            assert!(
                message.contains("conn="),
                "the record must name the connection: {message}"
            );
            assert!(
                message.contains("participant="),
                "the record must name the participant: {message}"
            );
        }
    }

    #[test]
    fn a_runtime_that_does_not_serve_a_development_build_refuses_the_simulator() {
        let profile = NetSimProfile {
            delay_ms: 100,
            jitter_ms: 0,
            loss_rate: 0.0,
            duplication_rate: 0.0,
        };

        let mut release = NetworkRuntime::new();
        release.set_development_build(false);
        assert!(
            !release.set_sim_profile(Some(profile)),
            "a release build must hold no active simulator"
        );

        let mut development = NetworkRuntime::new();
        development.set_development_build(true);
        if development.is_development_build() {
            assert!(
                development.set_sim_profile(Some(profile)),
                "a development build must activate the simulator"
            );
        } else {
            assert!(
                !development.set_sim_profile(Some(profile)),
                "a build that carries no simulator must refuse the profile"
            );
        }
    }

    #[test]
    fn a_build_that_carries_no_simulator_refuses_the_profile_with_an_honest_reason() {
        let profile = NetSimProfile {
            delay_ms: 100,
            jitter_ms: 0,
            loss_rate: 0.0,
            duplication_rate: 0.0,
        };

        let mut runtime = NetworkRuntime::new();
        runtime.set_development_build(true);
        runtime.set_simulator_compiled(false);

        assert!(
            !runtime.is_development_build(),
            "a build that carries no simulator is not a development build"
        );
        assert!(
            !runtime.set_sim_profile(Some(profile)),
            "a build that carries no simulator must refuse the profile"
        );
        assert_eq!(
            runtime.simulator_refusal_reason(),
            Some("the network simulator is not compiled into this build"),
            "the refusal must name the missing simulator"
        );
    }

    #[test]
    fn a_runtime_without_a_development_build_names_that_refusal() {
        let mut runtime = NetworkRuntime::new();
        runtime.set_development_build(false);
        assert_eq!(
            runtime.simulator_refusal_reason(),
            Some("the runtime does not serve a development build"),
            "the refusal must name the missing development build"
        );
    }

    #[test]
    fn the_pending_event_queue_is_capped_and_drops_the_oldest_event() {
        let mut runtime = NetworkRuntime::new();
        for index in 0..MAX_PENDING_EVENTS + 2 {
            runtime.push_event(NetworkEvent::RpcReceived(RpcMessage {
                network_id: index as u64,
                rpc_id: 1,
                sender_client_id: 0,
                target_client_id: None,
                payload: Vec::new(),
            }));
        }
        let events = runtime.drain_events();
        assert_eq!(
            events.len(),
            MAX_PENDING_EVENTS,
            "the queue must hold no more than the cap"
        );
        assert!(
            matches!(
                events.first(),
                Some(NetworkEvent::RpcReceived(message)) if message.network_id == 2
            ),
            "the oldest events must be the ones dropped"
        );
        assert!(
            runtime
                .drain_diagnostics()
                .iter()
                .any(|(_, message)| message.contains("capped at")),
            "the drop must be reported through the diagnostic channel"
        );
    }
}
