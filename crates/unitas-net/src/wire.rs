use std::net::SocketAddr;

use crate::error::NetError;

pub const MAGIC: u16 = 0x554E;
pub const VERSION: u8 = 1;
pub const HEADER_LEN: usize = 12;
pub const MAX_PAYLOAD: usize = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    Connect,
    Accept,
    Data,
    Heartbeat,
    Disconnect,
}

impl MessageKind {
    pub fn as_u8(self) -> u8 {
        match self {
            Self::Connect => 1,
            Self::Accept => 2,
            Self::Data => 3,
            Self::Heartbeat => 4,
            Self::Disconnect => 5,
        }
    }

    pub fn from_u8(value: u8) -> Result<Self, NetError> {
        match value {
            1 => Ok(Self::Connect),
            2 => Ok(Self::Accept),
            3 => Ok(Self::Data),
            4 => Ok(Self::Heartbeat),
            5 => Ok(Self::Disconnect),
            other => Err(NetError::MalformedPacket(format!(
                "unknown message kind {other}"
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub kind: MessageKind,
    pub sequence: u32,
    pub payload: Vec<u8>,
}

impl Packet {
    pub fn new(kind: MessageKind, sequence: u32, payload: Vec<u8>) -> Self {
        Self {
            kind,
            sequence,
            payload,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, NetError> {
        if self.payload.len() > MAX_PAYLOAD {
            return Err(NetError::PayloadTooLarge {
                size: self.payload.len(),
                limit: MAX_PAYLOAD,
            });
        }
        let mut bytes = Vec::with_capacity(HEADER_LEN + self.payload.len());
        bytes.extend_from_slice(&MAGIC.to_be_bytes());
        bytes.push(VERSION);
        bytes.push(self.kind.as_u8());
        bytes.extend_from_slice(&self.sequence.to_be_bytes());
        bytes.extend_from_slice(&(self.payload.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&self.payload);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, NetError> {
        if bytes.len() < HEADER_LEN {
            return Err(NetError::MalformedPacket(format!(
                "packet of {} bytes is shorter than the {HEADER_LEN} byte header",
                bytes.len()
            )));
        }
        let magic = u16::from_be_bytes([bytes[0], bytes[1]]);
        if magic != MAGIC {
            return Err(NetError::MalformedPacket(format!(
                "unexpected magic 0x{magic:04X}"
            )));
        }
        let version = bytes[2];
        if version != VERSION {
            return Err(NetError::MalformedPacket(format!(
                "unsupported protocol version {version}"
            )));
        }
        let kind = MessageKind::from_u8(bytes[3])?;
        let sequence = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let length = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let length = usize::try_from(length).map_err(|_| {
            NetError::MalformedPacket("declared payload length is out of range".to_string())
        })?;
        if length > MAX_PAYLOAD {
            return Err(NetError::PayloadTooLarge {
                size: length,
                limit: MAX_PAYLOAD,
            });
        }
        if bytes.len() != HEADER_LEN + length {
            return Err(NetError::MalformedPacket(format!(
                "packet declares {length} payload bytes but carries {}",
                bytes.len() - HEADER_LEN
            )));
        }
        Ok(Self {
            kind,
            sequence,
            payload: bytes[HEADER_LEN..].to_vec(),
        })
    }
}

pub fn local_endpoint(target: &SocketAddr) -> SocketAddr {
    if target.ip().is_loopback() {
        return SocketAddr::new(target.ip(), 0);
    }
    let unspecified = if target.is_ipv4() {
        std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED)
    } else {
        std::net::IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)
    };
    SocketAddr::new(unspecified, 0)
}

#[cfg(test)]
mod tests {
    use crate::error::NetError;
    use crate::wire::{MessageKind, Packet, HEADER_LEN, MAGIC, VERSION};

    #[test]
    fn packet_round_trips_through_the_wire_format() {
        let packet = Packet::new(MessageKind::Data, 7, vec![1, 2, 3]);
        let bytes = packet.encode().unwrap_or_default();
        assert_eq!(bytes.len(), HEADER_LEN + 3);
        assert_eq!(&bytes[..2], &MAGIC.to_be_bytes());
        assert_eq!(bytes[2], VERSION);
        assert_eq!(bytes[3], MessageKind::Data.as_u8());
        assert!(matches!(Packet::decode(&bytes), Ok(decoded) if decoded == packet));
    }

    #[test]
    fn decode_rejects_a_foreign_magic_a_foreign_version_and_a_short_packet() {
        let mut bytes = Packet::new(MessageKind::Data, 1, vec![9])
            .encode()
            .unwrap_or_default();
        bytes[0] = 0;
        assert!(matches!(
            Packet::decode(&bytes),
            Err(NetError::MalformedPacket(_))
        ));
        let mut version = Packet::new(MessageKind::Data, 1, vec![9])
            .encode()
            .unwrap_or_default();
        version[2] = 9;
        assert!(matches!(
            Packet::decode(&version),
            Err(NetError::MalformedPacket(_))
        ));
        assert!(matches!(
            Packet::decode(&[0, 1]),
            Err(NetError::MalformedPacket(_))
        ));
    }

    #[test]
    fn decode_rejects_a_payload_length_that_disagrees_with_the_datagram() {
        let mut bytes = Packet::new(MessageKind::Data, 1, vec![9])
            .encode()
            .unwrap_or_default();
        bytes[11] = 4;
        assert!(matches!(
            Packet::decode(&bytes),
            Err(NetError::MalformedPacket(_))
        ));
    }
}
