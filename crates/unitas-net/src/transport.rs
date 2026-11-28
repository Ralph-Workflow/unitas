use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::error::NetError;
use crate::sequence::{Message, SequenceWindow};
use crate::wire::{local_endpoint, MessageKind, Packet, MAX_PAYLOAD};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_SLICE: Duration = Duration::from_millis(50);
const RECEIVE_BUFFER_SIZE: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportState {
    Idle,
    Connecting,
    Connected,
    Disconnected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportEvent {
    Message(Message),
    Heartbeat,
    Disconnected,
}

pub struct Transport {
    socket: UdpSocket,
    state: TransportState,
    peer: Option<SocketAddr>,
    window: SequenceWindow,
    ready: Vec<Message>,
    next_sequence: u32,
    last_received: Option<Instant>,
    closed_locally: bool,
    closed_by_peer: bool,
    buffer: Vec<u8>,
}

impl Transport {
    pub fn bind(address: SocketAddr) -> Result<Self, NetError> {
        let socket = UdpSocket::bind(address).map_err(socket_error)?;
        Ok(Self {
            socket,
            state: TransportState::Idle,
            peer: None,
            window: SequenceWindow::new(),
            ready: Vec::new(),
            next_sequence: 1,
            last_received: None,
            closed_locally: false,
            closed_by_peer: false,
            buffer: vec![0; RECEIVE_BUFFER_SIZE],
        })
    }

    pub fn connect(address: SocketAddr, timeout: Duration) -> Result<Self, NetError> {
        let mut transport = Self::bind(local_endpoint(&address))?;
        transport.peer = Some(address);
        transport.state = TransportState::Connecting;
        transport.send_packet(&Packet::new(MessageKind::Connect, 0, Vec::new()))?;
        let deadline = Instant::now() + timeout;
        loop {
            let Some((from, packet)) = transport.receive(deadline)? else {
                return Err(NetError::Timeout);
            };
            if from != address || packet.kind != MessageKind::Accept {
                continue;
            }
            transport.state = TransportState::Connected;
            transport.last_received = Some(Instant::now());
            return Ok(transport);
        }
    }

    pub fn accept(&mut self, timeout: Duration) -> Result<SocketAddr, NetError> {
        let deadline = Instant::now() + timeout;
        loop {
            let Some((from, packet)) = self.receive(deadline)? else {
                return Err(NetError::Timeout);
            };
            if packet.kind != MessageKind::Connect {
                continue;
            }
            self.peer = Some(from);
            self.state = TransportState::Connected;
            self.send_packet(&Packet::new(MessageKind::Accept, 0, Vec::new()))?;
            return Ok(from);
        }
    }

    pub fn send_message(&mut self, payload: &[u8]) -> Result<u32, NetError> {
        if payload.len() > MAX_PAYLOAD {
            return Err(NetError::PayloadTooLarge {
                size: payload.len(),
                limit: MAX_PAYLOAD,
            });
        }
        let sequence = self.next_sequence;
        self.next_sequence = self
            .next_sequence
            .checked_add(1)
            .ok_or(NetError::SequenceExhausted)?;
        self.send_packet(&Packet::new(MessageKind::Data, sequence, payload.to_vec()))?;
        Ok(sequence)
    }

    pub fn heartbeat(&mut self) -> Result<(), NetError> {
        self.send_packet(&Packet::new(MessageKind::Heartbeat, 0, Vec::new()))
    }

    pub fn disconnect(&mut self) -> Result<(), NetError> {
        if self.closed_locally {
            return Ok(());
        }
        let outcome = self.send_packet(&Packet::new(MessageKind::Disconnect, 0, Vec::new()));
        self.closed_locally = true;
        self.state = TransportState::Disconnected;
        outcome
    }

    pub fn poll(&mut self, timeout: Duration) -> Result<Option<TransportEvent>, NetError> {
        if let Some(event) = self.take_ready() {
            return Ok(Some(event));
        }
        if self.closed_by_peer {
            return Ok(None);
        }
        let deadline = Instant::now() + timeout;
        loop {
            match self.receive(deadline)? {
                None => {
                    return if self.stale() {
                        Err(NetError::Timeout)
                    } else {
                        Ok(None)
                    };
                }
                Some((from, packet)) => {
                    if Some(from) != self.peer {
                        continue;
                    }
                    self.last_received = Some(Instant::now());
                    if let Some(event) = self.handle(packet)? {
                        return Ok(Some(event));
                    }
                }
            }
        }
    }

    pub fn local_addr(&self) -> Result<SocketAddr, NetError> {
        self.socket.local_addr().map_err(socket_error)
    }

    pub fn peer_addr(&self) -> Option<SocketAddr> {
        self.peer
    }

    pub fn state(&self) -> TransportState {
        self.state
    }

    pub fn duplicates_dropped(&self) -> u64 {
        self.window.duplicates()
    }

    pub fn expected_sequence(&self) -> u32 {
        self.window.expected()
    }

    fn handle(&mut self, packet: Packet) -> Result<Option<TransportEvent>, NetError> {
        match packet.kind {
            MessageKind::Data => {
                let messages = self.window.accept(packet.sequence, packet.payload)?;
                self.ready.extend(messages);
                Ok(self.take_ready())
            }
            MessageKind::Heartbeat => Ok(Some(TransportEvent::Heartbeat)),
            MessageKind::Disconnect => {
                self.closed_by_peer = true;
                self.state = TransportState::Disconnected;
                Ok(Some(TransportEvent::Disconnected))
            }
            MessageKind::Connect | MessageKind::Accept => Ok(None),
        }
    }

    fn take_ready(&mut self) -> Option<TransportEvent> {
        if self.ready.is_empty() {
            return None;
        }
        Some(TransportEvent::Message(self.ready.remove(0)))
    }

    fn stale(&self) -> bool {
        match self.last_received {
            Some(time) => time.elapsed() > DISCONNECT_TIMEOUT,
            None => false,
        }
    }

    fn receive(&mut self, deadline: Instant) -> Result<Option<(SocketAddr, Packet)>, NetError> {
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            self.socket
                .set_read_timeout(Some(remaining.min(READ_SLICE)))
                .map_err(socket_error)?;
            match self.socket.recv_from(&mut self.buffer) {
                Ok((length, from)) => {
                    let packet = Packet::decode(&self.buffer[..length])?;
                    return Ok(Some((from, packet)));
                }
                Err(error) if is_timeout(&error) => {}
                Err(error) => return Err(socket_error(error)),
            }
        }
    }

    fn send_packet(&mut self, packet: &Packet) -> Result<(), NetError> {
        let peer = self.peer.ok_or(NetError::NotConnected)?;
        let bytes = packet.encode()?;
        self.socket.send_to(&bytes, peer).map_err(socket_error)?;
        Ok(())
    }
}

fn is_timeout(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

fn socket_error(error: std::io::Error) -> NetError {
    NetError::Io {
        kind: error.kind(),
        message: error.to_string(),
    }
}
