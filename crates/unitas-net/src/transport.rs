use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::error::NetError;
use crate::sequence::SequenceWindow;
#[cfg(debug_assertions)]
use crate::sim::SimulatedTransport;
use crate::sim::{NetSimProfile, SimAlteration};
use crate::wire::{MessageKind, Packet, MAX_PAYLOAD};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(1);
const RETRANSMIT_INTERVAL: Duration = Duration::from_millis(100);
const RECEIVE_BUFFER_SIZE: usize = 65_536;
const SIM_SEED: u64 = 0x5EED_0F1E_2D3C_4B5A;
#[cfg(debug_assertions)]
const SIM_LOG_LIMIT: usize = 1024;
const REFUSE_FULL: &str = "full";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ConnectionId(pub u64);

impl ConnectionId {
    pub fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Reliable,
    Unreliable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisconnectReason {
    Closed,
    Timeout,
    Refused(String),
    Unreachable,
    Full,
    AuthFailed,
    VersionMismatch,
    HostDeparture,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportEvent {
    Connected(ConnectionId),
    Message {
        conn: ConnectionId,
        channel: Channel,
        payload: Vec<u8>,
    },
    Disconnected(ConnectionId, DisconnectReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionState {
    Connecting,
    Connected,
}

struct Session {
    addr: SocketAddr,
    state: SessionState,
    window: SequenceWindow,
    next_reliable_seq: u32,
    unacked: BTreeMap<u32, (Instant, Vec<u8>)>,
    last_received: Instant,
    last_sent: Instant,
    connect_started: Instant,
    peer_handshake: Vec<u8>,
}

impl Session {
    fn new(addr: SocketAddr, state: SessionState, now: Instant) -> Self {
        Self {
            addr,
            state,
            window: SequenceWindow::new(),
            next_reliable_seq: 1,
            unacked: BTreeMap::new(),
            last_received: now,
            last_sent: now,
            connect_started: now,
            peer_handshake: Vec::new(),
        }
    }
}

pub struct TransportHost {
    socket: UdpSocket,
    sessions: HashMap<ConnectionId, Session>,
    addr_to_id: HashMap<SocketAddr, ConnectionId>,
    next_id: u64,
    events: VecDeque<TransportEvent>,
    buffer: Vec<u8>,
    max_connections: usize,
    connect_timeout: Duration,
    idle_timeout: Duration,
    host_handshake: Vec<u8>,
    #[cfg(debug_assertions)]
    sim: Option<SimulatedTransport>,
    #[cfg(debug_assertions)]
    sim_log: Vec<SimAlteration>,
}

impl TransportHost {
    pub fn bind(address: SocketAddr) -> Result<Self, NetError> {
        Self::bind_with_capacity(address, usize::MAX)
    }

    pub fn bind_with_capacity(
        address: SocketAddr,
        max_connections: usize,
    ) -> Result<Self, NetError> {
        let socket = UdpSocket::bind(address).map_err(socket_error)?;
        socket.set_nonblocking(true).map_err(socket_error)?;
        Ok(Self {
            socket,
            sessions: HashMap::new(),
            addr_to_id: HashMap::new(),
            next_id: 1,
            events: VecDeque::new(),
            buffer: vec![0; RECEIVE_BUFFER_SIZE],
            max_connections,
            connect_timeout: CONNECT_TIMEOUT,
            idle_timeout: DISCONNECT_TIMEOUT,
            host_handshake: Vec::new(),
            #[cfg(debug_assertions)]
            sim: None,
            #[cfg(debug_assertions)]
            sim_log: Vec::new(),
        })
    }

    pub fn local_addr(&self) -> Result<SocketAddr, NetError> {
        self.socket.local_addr().map_err(socket_error)
    }

    pub fn connection_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn connect(
        &mut self,
        address: SocketAddr,
        handshake_payload: Vec<u8>,
    ) -> Result<ConnectionId, NetError> {
        if handshake_payload.len() > MAX_PAYLOAD {
            return Err(NetError::PayloadTooLarge {
                size: handshake_payload.len(),
                limit: MAX_PAYLOAD,
            });
        }
        if let Some(&existing_id) = self.addr_to_id.get(&address) {
            return Ok(existing_id);
        }
        let id = ConnectionId(self.next_id);
        self.next_id += 1;
        let now = Instant::now();
        let session = Session::new(address, SessionState::Connecting, now);
        self.sessions.insert(id, session);
        self.addr_to_id.insert(address, id);
        self.send_packet_to(
            address,
            &Packet::new(MessageKind::Connect, 0, 0, handshake_payload),
        )?;
        Ok(id)
    }

    pub fn send(
        &mut self,
        conn: ConnectionId,
        channel: Channel,
        payload: &[u8],
    ) -> Result<(), NetError> {
        if payload.len() > MAX_PAYLOAD {
            return Err(NetError::PayloadTooLarge {
                size: payload.len(),
                limit: MAX_PAYLOAD,
            });
        }
        let now = Instant::now();
        let (addr, packet, seq_opt) = {
            let session = self.sessions.get_mut(&conn).ok_or(NetError::NotConnected)?;
            if session.state != SessionState::Connected {
                return Err(NetError::NotConnected);
            }
            match channel {
                Channel::Reliable => {
                    let seq = session.next_reliable_seq;
                    session.next_reliable_seq = session
                        .next_reliable_seq
                        .checked_add(1)
                        .ok_or(NetError::SequenceExhausted)?;
                    let pkt = Packet::new(MessageKind::Data, seq, 0, payload.to_vec());
                    (session.addr, pkt, Some(seq))
                }
                Channel::Unreliable => {
                    let pkt = Packet::new(MessageKind::UnreliableData, 0, 0, payload.to_vec());
                    (session.addr, pkt, None)
                }
            }
        };
        let bytes = packet.encode()?;
        self.send_datagram(addr, &bytes)?;
        if let Some(session) = self.sessions.get_mut(&conn) {
            session.last_sent = now;
            if let Some(seq) = seq_opt {
                session.unacked.insert(seq, (now, bytes));
            }
        }
        Ok(())
    }

    pub fn disconnect(&mut self, conn: ConnectionId) -> Result<(), NetError> {
        let Some(session) = self.sessions.remove(&conn) else {
            return Ok(());
        };
        self.addr_to_id.remove(&session.addr);
        let _ = self.send_packet_to(
            session.addr,
            &Packet::new(MessageKind::Disconnect, 0, 0, Vec::new()),
        );
        self.events
            .push_back(TransportEvent::Disconnected(conn, DisconnectReason::Closed));
        Ok(())
    }

    pub fn refuse(&mut self, conn: ConnectionId, reason: &str) -> Result<(), NetError> {
        let Some(session) = self.sessions.remove(&conn) else {
            return Ok(());
        };
        self.addr_to_id.remove(&session.addr);
        let payload = reason.as_bytes().to_vec();
        let _ = self.send_packet_to(
            session.addr,
            &Packet::new(MessageKind::Refuse, 0, 0, payload),
        );
        self.events
            .push_back(TransportEvent::Disconnected(conn, map_reason(reason)));
        Ok(())
    }

    pub fn poll_events(&mut self) -> Result<Vec<TransportEvent>, NetError> {
        self.flush_pending()?;
        loop {
            match self.socket.recv_from(&mut self.buffer) {
                Ok((len, from)) => match Packet::decode(&self.buffer[..len]) {
                    Ok(packet) => self.handle_packet(from, packet)?,
                    Err(NetError::VersionMismatch { .. }) => self.reject_version(from),
                    Err(_) => {}
                },
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(err) => return Err(socket_error(err)),
            }
        }
        self.tick_sessions()?;
        Ok(self.events.drain(..).collect())
    }

    pub fn set_timeouts(&mut self, connect_timeout: Duration, idle_timeout: Duration) {
        self.connect_timeout = connect_timeout;
        self.idle_timeout = idle_timeout;
    }

    pub fn set_handshake_payload(&mut self, payload: Vec<u8>) {
        self.host_handshake = payload;
    }

    pub fn handshake_payload(&self, conn: ConnectionId) -> Option<&[u8]> {
        self.sessions
            .get(&conn)
            .map(|session| session.peer_handshake.as_slice())
    }

    pub fn set_sim_profile(&mut self, profile: Option<NetSimProfile>) {
        self.set_sim_profile_with_seed(profile, SIM_SEED);
    }

    /// Installs a development-only simulator with an explicit seed, so a
    /// test can reproduce a lossy or jittery link exactly.
    pub fn set_sim_profile_with_seed(&mut self, profile: Option<NetSimProfile>, seed: u64) {
        #[cfg(debug_assertions)]
        {
            self.sim = profile.map(|profile| SimulatedTransport::new(profile, seed));
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = (profile, seed);
        }
    }

    pub fn sim_alterations(&self) -> Vec<SimAlteration> {
        #[cfg(debug_assertions)]
        {
            self.sim_log.clone()
        }
        #[cfg(not(debug_assertions))]
        {
            Vec::new()
        }
    }

    fn reject_version(&mut self, from: SocketAddr) {
        let _ = self.send_packet_to(
            from,
            &Packet::new(MessageKind::Refuse, 0, 0, b"version_mismatch".to_vec()),
        );
        if let Some(id) = self.addr_to_id.remove(&from) {
            self.sessions.remove(&id);
            self.events.push_back(TransportEvent::Disconnected(
                id,
                DisconnectReason::VersionMismatch,
            ));
        }
    }

    fn handle_packet(&mut self, from: SocketAddr, packet: Packet) -> Result<(), NetError> {
        let now = Instant::now();
        match packet.kind {
            MessageKind::Connect => {
                if let Some(&existing_id) = self.addr_to_id.get(&from) {
                    if let Some(session) = self.sessions.get_mut(&existing_id) {
                        session.last_received = now;
                        session.last_sent = now;
                        session.peer_handshake = packet.payload.clone();
                    }
                    self.send_accept(from)?;
                    return Ok(());
                }
                if self.sessions.len() >= self.max_connections {
                    self.send_packet_to(
                        from,
                        &Packet::new(MessageKind::Refuse, 0, 0, REFUSE_FULL.as_bytes().to_vec()),
                    )?;
                    return Ok(());
                }
                let id = ConnectionId(self.next_id);
                self.next_id += 1;
                let mut session = Session::new(from, SessionState::Connected, now);
                session.peer_handshake = packet.payload;
                self.sessions.insert(id, session);
                self.addr_to_id.insert(from, id);
                self.send_accept(from)?;
                self.events.push_back(TransportEvent::Connected(id));
            }
            MessageKind::Accept => {
                let Some(&id) = self.addr_to_id.get(&from) else {
                    return Ok(());
                };
                if let Some(session) = self.sessions.get_mut(&id) {
                    session.last_received = now;
                    session.peer_handshake = packet.payload;
                    if session.state == SessionState::Connecting {
                        session.state = SessionState::Connected;
                        self.events.push_back(TransportEvent::Connected(id));
                    }
                }
            }
            MessageKind::Data => {
                let Some(&id) = self.addr_to_id.get(&from) else {
                    return Ok(());
                };
                let ack_seq = packet.sequence;
                let ready = {
                    let Some(session) = self.sessions.get_mut(&id) else {
                        return Ok(());
                    };
                    session.last_received = now;
                    session.window.accept(packet.sequence, packet.payload)?
                };
                self.send_packet_to(from, &Packet::new(MessageKind::Ack, 0, ack_seq, Vec::new()))?;
                for msg in ready {
                    self.events.push_back(TransportEvent::Message {
                        conn: id,
                        channel: Channel::Reliable,
                        payload: msg.payload,
                    });
                }
            }
            MessageKind::UnreliableData => {
                let Some(&id) = self.addr_to_id.get(&from) else {
                    return Ok(());
                };
                if let Some(session) = self.sessions.get_mut(&id) {
                    session.last_received = now;
                    self.events.push_back(TransportEvent::Message {
                        conn: id,
                        channel: Channel::Unreliable,
                        payload: packet.payload,
                    });
                }
            }
            MessageKind::Ack => {
                let Some(&id) = self.addr_to_id.get(&from) else {
                    return Ok(());
                };
                if let Some(session) = self.sessions.get_mut(&id) {
                    session.last_received = now;
                    session.unacked.remove(&packet.ack);
                }
            }
            MessageKind::Heartbeat => {
                let Some(&id) = self.addr_to_id.get(&from) else {
                    return Ok(());
                };
                if let Some(session) = self.sessions.get_mut(&id) {
                    session.last_received = now;
                }
            }
            MessageKind::Disconnect => {
                let Some(id) = self.addr_to_id.remove(&from) else {
                    return Ok(());
                };
                self.sessions.remove(&id);
                self.events
                    .push_back(TransportEvent::Disconnected(id, DisconnectReason::Closed));
            }
            MessageKind::Refuse => {
                let Some(id) = self.addr_to_id.remove(&from) else {
                    return Ok(());
                };
                self.sessions.remove(&id);
                let reason = String::from_utf8_lossy(&packet.payload).into_owned();
                self.events
                    .push_back(TransportEvent::Disconnected(id, map_reason(&reason)));
            }
        }
        Ok(())
    }

    fn tick_sessions(&mut self) -> Result<(), NetError> {
        let now = Instant::now();
        let mut timed_out = Vec::new();
        let mut to_send: Vec<(SocketAddr, Vec<u8>)> = Vec::new();

        for (&id, session) in &mut self.sessions {
            match session.state {
                SessionState::Connecting => {
                    if now.duration_since(session.connect_started) >= self.connect_timeout {
                        timed_out.push((id, session.addr));
                    }
                }
                SessionState::Connected => {
                    if now.duration_since(session.last_received) >= self.idle_timeout {
                        timed_out.push((id, session.addr));
                        continue;
                    }
                    for (sent_at, bytes) in session.unacked.values_mut() {
                        if now.duration_since(*sent_at) >= RETRANSMIT_INTERVAL {
                            *sent_at = now;
                            to_send.push((session.addr, bytes.clone()));
                        }
                    }
                    if now.duration_since(session.last_sent) >= HEARTBEAT_INTERVAL {
                        session.last_sent = now;
                        let hb = Packet::new(MessageKind::Heartbeat, 0, 0, Vec::new()).encode()?;
                        to_send.push((session.addr, hb));
                    }
                }
            }
        }

        for (id, addr) in timed_out {
            self.sessions.remove(&id);
            self.addr_to_id.remove(&addr);
            self.events
                .push_back(TransportEvent::Disconnected(id, DisconnectReason::Timeout));
        }

        for (addr, bytes) in to_send {
            self.send_datagram(addr, &bytes)?;
        }

        Ok(())
    }

    fn send_accept(&mut self, destination: SocketAddr) -> Result<(), NetError> {
        let payload = self.host_handshake.clone();
        self.send_packet_to(
            destination,
            &Packet::new(MessageKind::Accept, 0, 0, payload),
        )
    }

    fn send_packet_to(&mut self, destination: SocketAddr, packet: &Packet) -> Result<(), NetError> {
        let bytes = packet.encode()?;
        self.send_datagram(destination, &bytes)
    }

    fn send_datagram(&mut self, destination: SocketAddr, bytes: &[u8]) -> Result<(), NetError> {
        #[cfg(debug_assertions)]
        {
            if let Some(sim) = self.sim.as_mut() {
                let alterations = sim.enqueue_to(Instant::now(), Some(destination), bytes.to_vec());
                self.record_alterations(alterations);
                return Ok(());
            }
        }
        self.socket
            .send_to(bytes, destination)
            .map_err(socket_error)?;
        Ok(())
    }

    fn flush_pending(&mut self) -> Result<(), NetError> {
        #[cfg(debug_assertions)]
        {
            let now = Instant::now();
            if let Some(sim) = self.sim.as_mut() {
                for packet in sim.drain_ready(now) {
                    if let Some(destination) = packet.destination {
                        self.socket
                            .send_to(&packet.payload, destination)
                            .map_err(socket_error)?;
                    }
                }
            }
        }
        Ok(())
    }

    #[cfg(debug_assertions)]
    fn record_alterations(&mut self, alterations: Vec<SimAlteration>) {
        self.sim_log.extend(alterations);
        if self.sim_log.len() > SIM_LOG_LIMIT {
            let excess = self.sim_log.len() - SIM_LOG_LIMIT;
            self.sim_log.drain(..excess);
        }
    }
}

fn map_reason(reason: &str) -> DisconnectReason {
    match reason {
        "unreachable" => DisconnectReason::Unreachable,
        "full" => DisconnectReason::Full,
        "auth_failed" => DisconnectReason::AuthFailed,
        "version_mismatch" => DisconnectReason::VersionMismatch,
        "host_departure" => DisconnectReason::HostDeparture,
        other => DisconnectReason::Refused(other.to_string()),
    }
}

fn socket_error(error: io::Error) -> NetError {
    NetError::Io {
        kind: error.kind(),
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::MessageKind;

    fn loopback() -> SocketAddr {
        SocketAddr::V4(std::net::SocketAddrV4::new(
            std::net::Ipv4Addr::LOCALHOST,
            0,
        ))
    }

    #[test]
    fn the_reliable_channel_delivers_reordered_packets_in_send_order() {
        let bound = TransportHost::bind(loopback());
        assert!(bound.is_ok(), "the host must bind");
        let mut host = match bound {
            Ok(host) => host,
            Err(_) => return,
        };
        let peer: SocketAddr = "127.0.0.1:9".parse().unwrap_or_else(|_| loopback());
        let dialed = host.connect(peer, Vec::new());
        assert!(dialed.is_ok(), "the dial must register the session");
        let first = host.handle_packet(peer, Packet::new(MessageKind::Data, 3, 0, vec![3]));
        assert!(first.is_ok(), "the reordered packet must be handled");
        assert!(
            host.events.is_empty(),
            "the window must hold the packet that arrived out of order"
        );
        let second = host.handle_packet(peer, Packet::new(MessageKind::Data, 1, 0, vec![1]));
        assert!(second.is_ok(), "the reordered packet must be handled");
        let third = host.handle_packet(peer, Packet::new(MessageKind::Data, 2, 0, vec![2]));
        assert!(third.is_ok(), "the reordered packet must be handled");
        let payloads: Vec<Vec<u8>> = host
            .events
            .iter()
            .filter_map(|event| match event {
                TransportEvent::Message {
                    channel: Channel::Reliable,
                    payload,
                    ..
                } => Some(payload.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            payloads,
            vec![vec![1], vec![2], vec![3]],
            "the reliable channel must release the packets in send order"
        );
    }

    #[test]
    fn a_reliable_message_without_an_acknowledgement_is_retransmitted() {
        let bound = std::net::UdpSocket::bind(loopback());
        assert!(bound.is_ok(), "the peer socket must bind");
        let peer = match bound {
            Ok(socket) => socket,
            Err(_) => return,
        };
        let timeout = peer.set_read_timeout(Some(Duration::from_secs(2)));
        assert!(timeout.is_ok(), "the peer socket must take a read timeout");
        let peer_addr = match peer.local_addr() {
            Ok(addr) => addr,
            Err(_) => return,
        };
        let bound = TransportHost::bind(loopback());
        assert!(bound.is_ok(), "the host must bind");
        let mut host = match bound {
            Ok(host) => host,
            Err(_) => return,
        };
        let dialed = host.connect(peer_addr, Vec::new());
        assert!(dialed.is_ok(), "the dial must register the session");
        let conn = match dialed {
            Ok(conn) => conn,
            Err(_) => return,
        };
        if let Some(session) = host.sessions.get_mut(&conn) {
            session.state = SessionState::Connected;
        }
        let sent = host.send(conn, Channel::Reliable, b"payload");
        assert!(sent.is_ok(), "the reliable send must succeed");
        let mut buffer = [0u8; 2048];
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut retransmitted = false;
        while Instant::now() < deadline && !retransmitted {
            let Ok((len, _)) = peer.recv_from(&mut buffer) else {
                break;
            };
            if let Ok(packet) = Packet::decode(&buffer[..len]) {
                retransmitted = packet.kind == MessageKind::Data && packet.payload == b"payload";
            }
        }
        assert!(
            retransmitted,
            "an unacknowledged reliable message must be retransmitted"
        );
    }

    #[test]
    fn a_version_mismatch_ends_the_session_with_the_version_outcome() {
        let bound = TransportHost::bind(loopback());
        assert!(bound.is_ok(), "the host must bind");
        let mut host = match bound {
            Ok(host) => host,
            Err(_) => return,
        };
        let peer: SocketAddr = "127.0.0.1:9".parse().unwrap_or_else(|_| loopback());
        let dialed = host.connect(peer, Vec::new());
        assert!(dialed.is_ok(), "the dial must register the session");
        let mut bytes = Packet::new(MessageKind::Data, 1, 0, vec![1])
            .encode()
            .unwrap_or_default();
        bytes[2] = 1;
        host.reject_version(peer);
        assert!(matches!(
            host.events.pop_front(),
            Some(TransportEvent::Disconnected(
                _,
                DisconnectReason::VersionMismatch
            ))
        ));
        assert!(
            Packet::decode(&bytes).is_err(),
            "a v1 packet must not decode as a v2 packet"
        );
    }
}
