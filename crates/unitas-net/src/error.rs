use std::fmt;
use std::io;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetError {
    Io {
        kind: io::ErrorKind,
        message: String,
    },
    Timeout,
    NotConnected,
    MalformedPacket(String),
    VersionMismatch {
        version: u8,
    },
    PayloadTooLarge {
        size: usize,
        limit: usize,
    },
    SequenceExhausted,
    SequenceWindowFull,
}

impl fmt::Display for NetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { kind, message } => write!(formatter, "socket error {kind}: {message}"),
            Self::Timeout => write!(formatter, "the operation timed out"),
            Self::NotConnected => write!(formatter, "the transport has no peer"),
            Self::MalformedPacket(detail) => write!(formatter, "malformed packet: {detail}"),
            Self::VersionMismatch { version } => {
                write!(formatter, "the peer speaks protocol version {version}")
            }
            Self::PayloadTooLarge { size, limit } => {
                write!(
                    formatter,
                    "payload of {size} bytes exceeds the {limit} byte limit"
                )
            }
            Self::SequenceExhausted => write!(formatter, "the sequence number space is exhausted"),
            Self::SequenceWindowFull => write!(formatter, "the reorder window is full"),
        }
    }
}

impl std::error::Error for NetError {}
