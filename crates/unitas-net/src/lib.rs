mod error;
mod sequence;
mod sim;
mod transport;
mod wire;

pub use error::NetError;
pub use sequence::{Message, SequenceWindow, MAX_PENDING_MESSAGES};
pub use sim::{NetSimProfile, SimAlteration};
#[cfg(debug_assertions)]
pub use sim::{SimulatedPacket, SimulatedTransport};
pub use transport::{
    Channel, ConnectionId, DisconnectReason, TransportEvent, TransportHost, CONNECT_TIMEOUT,
    DISCONNECT_TIMEOUT,
};
pub use wire::{MessageKind, Packet, HEADER_LEN, MAGIC, MAX_PAYLOAD, VERSION};

/// Whether this build carries the network simulator. The simulator alters
/// traffic, so it is compiled into development builds only.
pub const SIMULATOR_COMPILED: bool = cfg!(debug_assertions);
