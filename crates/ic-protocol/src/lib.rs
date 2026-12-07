//! Binary UDP protocol for IController (RG35XX H <-> Windows PC).
//!
//! All multi-byte integers are Little-Endian.

use std::fmt;
use std::io;
use std::net::SocketAddr;

pub const MAGIC: [u8; 2] = [0x49, 0x43]; // "IC"
pub const PROTOCOL_VERSION: u8 = 1;
pub const HEADER_SIZE: usize = 8;

pub const DEFAULT_DISCOVERY_PORT: u16 = 45890;
pub const DEFAULT_DATA_PORT: u16 = 45891;

/// XInput-compatible button bitmask constants.
pub mod buttons {
    pub const DPAD_UP: u16 = 0x0001;
    pub const DPAD_DOWN: u16 = 0x0002;
    pub const DPAD_LEFT: u16 = 0x0004;
    pub const DPAD_RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LEFT_THUMB: u16 = 0x0040;
    pub const RIGHT_THUMB: u16 = 0x0080;
    pub const LEFT_SHOULDER: u16 = 0x0100;
    pub const RIGHT_SHOULDER: u16 = 0x0200;
    pub const GUIDE: u16 = 0x0400;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}

/// Abstract transport trait so Wi-Fi UDP can later be swapped/extended with USB.
pub trait Transport: Send + Sync {
    fn send_to(&self, data: &[u8], addr: SocketAddr) -> io::Result<usize>;
    fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MsgType {
    DiscoverReq = 0x01,
    DiscoverAck = 0x02,
    ConnectReq = 0x03,
    ConnectAck = 0x04,
    InputState = 0x10,
    RumbleCmd = 0x20,
    Ping = 0x30,
    Pong = 0x31,
    Disconnect = 0xFF,
}

impl TryFrom<u8> for MsgType {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0x01 => Ok(Self::DiscoverReq),
            0x02 => Ok(Self::DiscoverAck),
            0x03 => Ok(Self::ConnectReq),
            0x04 => Ok(Self::ConnectAck),
            0x10 => Ok(Self::InputState),
            0x20 => Ok(Self::RumbleCmd),
            0x30 => Ok(Self::Ping),
            0x31 => Ok(Self::Pong),
            0xFF => Ok(Self::Disconnect),
            other => Err(ProtocolError::UnknownMsgType(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    BufferTooShort { expected: usize, actual: usize },
    InvalidMagic([u8; 2]),
    UnsupportedVersion(u8),
    UnknownMsgType(u8),
    InvalidUtf8,
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferTooShort { expected, actual } => {
                write!(f, "buffer too short: expected {expected} bytes, got {actual}")
            }
            Self::InvalidMagic(m) => write!(f, "invalid magic: {:02X?}", m),
            Self::UnsupportedVersion(v) => write!(f, "unsupported protocol version: {v}"),
            Self::UnknownMsgType(t) => write!(f, "unknown message type: 0x{t:02X}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 string in payload"),
        }
    }
}

impl std::error::Error for ProtocolError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub seq: u32,
    pub payload: Payload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    DiscoverReq(DiscoverReq),
    DiscoverAck(DiscoverAck),
    ConnectReq { client_id: u32 },
    ConnectAck { player_index: u8 },
    InputState(InputState),
    RumbleCmd(RumbleCmd),
    Ping { timestamp_ms: u64 },
    Pong { timestamp_ms: u64 },
    Disconnect { client_id: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverReq {
    pub client_id: u32,
    pub battery_pct: u8,
    pub device_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoverAck {
    pub data_port: u16,
    pub host_name: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputState {
    pub client_id: u32,
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub left_x: i16,
    pub left_y: i16,
    pub right_x: i16,
    pub right_y: i16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RumbleCmd {
    pub large_motor: u8,
    pub small_motor: u8,
    pub duration_ms: u16,
    pub flags: u16,
}

pub mod rumble_flags {
    pub const TEST_PULSE: u16 = 0x0001;
    pub const FORCE_STOP: u16 = 0x0002;
}

impl Packet {
    pub fn new(seq: u32, payload: Payload) -> Self {
        Self { seq, payload }
    }

    pub fn msg_type(&self) -> MsgType {
        match &self.payload {
            Payload::DiscoverReq(_) => MsgType::DiscoverReq,
            Payload::DiscoverAck(_) => MsgType::DiscoverAck,
            Payload::ConnectReq { .. } => MsgType::ConnectReq,
            Payload::ConnectAck { .. } => MsgType::ConnectAck,
            Payload::InputState(_) => MsgType::InputState,
            Payload::RumbleCmd(_) => MsgType::RumbleCmd,
            Payload::Ping { .. } => MsgType::Ping,
            Payload::Pong { .. } => MsgType::Pong,
            Payload::Disconnect { .. } => MsgType::Disconnect,
        }
    }

    /// Encode packet into `buf` and return the number of bytes written.
    pub fn encode(&self, buf: &mut Vec<u8>) {
        buf.clear();
        buf.extend_from_slice(&MAGIC);
        buf.push(PROTOCOL_VERSION);
        buf.push(self.msg_type() as u8);
        buf.extend_from_slice(&self.seq.to_le_bytes());

        match &self.payload {
            Payload::DiscoverReq(req) => {
                buf.extend_from_slice(&req.client_id.to_le_bytes());
                buf.push(req.battery_pct);
                let name_bytes = req.device_name.as_bytes();
                let len = name_bytes.len().min(u8::MAX as usize);
                buf.push(len as u8);
                buf.extend_from_slice(&name_bytes[..len]);
            }
            Payload::DiscoverAck(ack) => {
                buf.extend_from_slice(&ack.data_port.to_le_bytes());
                let name_bytes = ack.host_name.as_bytes();
                let len = name_bytes.len().min(u8::MAX as usize);
                buf.push(len as u8);
                buf.extend_from_slice(&name_bytes[..len]);
            }
            Payload::ConnectReq { client_id } => {
                buf.extend_from_slice(&client_id.to_le_bytes());
            }
            Payload::ConnectAck { player_index } => {
                buf.push(*player_index);
            }
            Payload::InputState(st) => {
                buf.extend_from_slice(&st.client_id.to_le_bytes());
                buf.extend_from_slice(&st.buttons.to_le_bytes());
                buf.push(st.left_trigger);
                buf.push(st.right_trigger);
                buf.extend_from_slice(&st.left_x.to_le_bytes());
                buf.extend_from_slice(&st.left_y.to_le_bytes());
                buf.extend_from_slice(&st.right_x.to_le_bytes());
                buf.extend_from_slice(&st.right_y.to_le_bytes());
            }
            Payload::RumbleCmd(cmd) => {
                buf.push(cmd.large_motor);
                buf.push(cmd.small_motor);
                buf.extend_from_slice(&cmd.duration_ms.to_le_bytes());
                buf.extend_from_slice(&cmd.flags.to_le_bytes());
            }
            Payload::Ping { timestamp_ms } | Payload::Pong { timestamp_ms } => {
                buf.extend_from_slice(&timestamp_ms.to_le_bytes());
            }
            Payload::Disconnect { client_id } => {
                buf.extend_from_slice(&client_id.to_le_bytes());
            }
        }
    }

    pub fn decode(data: &[u8]) -> Result<Self, ProtocolError> {
        if data.len() < HEADER_SIZE {
            return Err(ProtocolError::BufferTooShort {
                expected: HEADER_SIZE,
                actual: data.len(),
            });
        }
        let magic = [data[0], data[1]];
        if magic != MAGIC {
            return Err(ProtocolError::InvalidMagic(magic));
        }
        if data[2] != PROTOCOL_VERSION {
            return Err(ProtocolError::UnsupportedVersion(data[2]));
        }
        let msg_type = MsgType::try_from(data[3])?;
        let seq = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        let p = &data[HEADER_SIZE..];

        let payload = match msg_type {
            MsgType::DiscoverReq => {
                ensure_len(p, 6)?;
                let client_id = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                let battery_pct = p[4];
                let len = p[5] as usize;
                ensure_len(p, 6 + len)?;
                let device_name = std::str::from_utf8(&p[6..6 + len])
                    .map_err(|_| ProtocolError::InvalidUtf8)?
                    .to_string();
                Payload::DiscoverReq(DiscoverReq {
                    client_id,
                    battery_pct,
                    device_name,
                })
            }
            MsgType::DiscoverAck => {
                ensure_len(p, 3)?;
                let data_port = u16::from_le_bytes([p[0], p[1]]);
                let len = p[2] as usize;
                ensure_len(p, 3 + len)?;
                let host_name = std::str::from_utf8(&p[3..3 + len])
                    .map_err(|_| ProtocolError::InvalidUtf8)?
                    .to_string();
                Payload::DiscoverAck(DiscoverAck {
                    data_port,
                    host_name,
                })
            }
            MsgType::ConnectReq => {
                ensure_len(p, 4)?;
                let client_id = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                Payload::ConnectReq { client_id }
            }
            MsgType::ConnectAck => {
                ensure_len(p, 1)?;
                Payload::ConnectAck { player_index: p[0] }
            }
            MsgType::InputState => {
                ensure_len(p, 16)?;
                Payload::InputState(InputState {
                    client_id: u32::from_le_bytes([p[0], p[1], p[2], p[3]]),
                    buttons: u16::from_le_bytes([p[4], p[5]]),
                    left_trigger: p[6],
                    right_trigger: p[7],
                    left_x: i16::from_le_bytes([p[8], p[9]]),
                    left_y: i16::from_le_bytes([p[10], p[11]]),
                    right_x: i16::from_le_bytes([p[12], p[13]]),
                    right_y: i16::from_le_bytes([p[14], p[15]]),
                })
            }
            MsgType::RumbleCmd => {
                ensure_len(p, 6)?;
                Payload::RumbleCmd(RumbleCmd {
                    large_motor: p[0],
                    small_motor: p[1],
                    duration_ms: u16::from_le_bytes([p[2], p[3]]),
                    flags: u16::from_le_bytes([p[4], p[5]]),
                })
            }
            MsgType::Ping => {
                ensure_len(p, 8)?;
                let timestamp_ms = u64::from_le_bytes(p[0..8].try_into().unwrap());
                Payload::Ping { timestamp_ms }
            }
            MsgType::Pong => {
                ensure_len(p, 8)?;
                let timestamp_ms = u64::from_le_bytes(p[0..8].try_into().unwrap());
                Payload::Pong { timestamp_ms }
            }
            MsgType::Disconnect => {
                ensure_len(p, 4)?;
                let client_id = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                Payload::Disconnect { client_id }
            }
        };

        Ok(Self { seq, payload })
    }
}

fn ensure_len(slice: &[u8], expected: usize) -> Result<(), ProtocolError> {
    if slice.len() < expected {
        Err(ProtocolError::BufferTooShort {
            expected: HEADER_SIZE + expected,
            actual: HEADER_SIZE + slice.len(),
        })
    } else {
        Ok(())
    }
}

/// Tracks sequence numbers to reject out-of-order / stale UDP packets.
#[derive(Debug, Default)]
pub struct SeqTracker {
    last_seq: Option<u32>,
}

impl SeqTracker {
    pub fn accept(&mut self, seq: u32) -> bool {
        match self.last_seq {
            None => {
                self.last_seq = Some(seq);
                true
            }
            Some(prev) => {
                let diff = seq.wrapping_sub(prev);
                if diff > 0 && diff < 0x8000_0000 {
                    self.last_seq = Some(seq);
                    true
                } else {
                    false
                }
            }
        }
    }

    pub fn reset(&mut self) {
        self.last_seq = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_input_state() {
        let pkt = Packet::new(
            42,
            Payload::InputState(InputState {
                client_id: 0xDEADBEEF,
                buttons: buttons::A | buttons::DPAD_UP | buttons::LEFT_SHOULDER,
                left_trigger: 255,
                right_trigger: 0,
                left_x: -12345,
                left_y: 32767,
                right_x: 0,
                right_y: -32768,
            }),
        );
        let mut buf = Vec::new();
        pkt.encode(&mut buf);
        assert_eq!(buf.len(), 24);
        let decoded = Packet::decode(&buf).unwrap();
        assert_eq!(pkt, decoded);
    }

    #[test]
    fn roundtrip_rumble_cmd() {
        let pkt = Packet::new(
            7,
            Payload::RumbleCmd(RumbleCmd {
                large_motor: 200,
                small_motor: 120,
                duration_ms: 500,
                flags: rumble_flags::TEST_PULSE,
            }),
        );
        let mut buf = Vec::new();
        pkt.encode(&mut buf);
        assert_eq!(buf.len(), 14);
        let decoded = Packet::decode(&buf).unwrap();
        assert_eq!(pkt, decoded);
    }

    #[test]
    fn roundtrip_discover() {
        let req = Packet::new(
            1,
            Payload::DiscoverReq(DiscoverReq {
                client_id: 1234,
                battery_pct: 85,
                device_name: "RG35XX-H".to_string(),
            }),
        );
        let mut buf = Vec::new();
        req.encode(&mut buf);
        assert_eq!(Packet::decode(&buf).unwrap(), req);

        let ack = Packet::new(
            2,
            Payload::DiscoverAck(DiscoverAck {
                data_port: DEFAULT_DATA_PORT,
                host_name: "GAMING-PC".to_string(),
            }),
        );
        ack.encode(&mut buf);
        assert_eq!(Packet::decode(&buf).unwrap(), ack);
    }

    #[test]
    fn seq_tracker_rejects_old_and_duplicate() {
        let mut t = SeqTracker::default();
        assert!(t.accept(10));
        assert!(!t.accept(10));
        assert!(!t.accept(9));
        assert!(t.accept(11));
        assert!(t.accept(15));
        assert!(!t.accept(12));
    }
}
