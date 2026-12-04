mod error;
mod sequence;
mod sim;
mod transport;
mod wire;

pub use error::NetError;
pub use sequence::{Message, SequenceWindow, MAX_PENDING_MESSAGES};
pub use sim::{NetSimProfile, SimAlteration, SimulatedPacket, SimulatedTransport};
pub use transport::{
    Channel, ConnectionId, DisconnectReason, TransportEvent, TransportHost, CONNECT_TIMEOUT,
    DISCONNECT_TIMEOUT,
};
pub use wire::{MessageKind, Packet, HEADER_LEN, MAGIC, MAX_PAYLOAD, VERSION};
