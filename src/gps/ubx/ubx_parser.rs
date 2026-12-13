use super::UbxClassId;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UbxMessage<'a> {
    pub class: UbxClassId,
    pub id: u8,
    pub payload: &'a [u8],
}

impl<'a> UbxMessage<'a> {
    pub fn new(class: UbxClassId, id: u8, payload: &'a [u8]) -> Self {
        Self { class, id, payload }
    }
    pub fn new_from_u8_class(class_u8: u8, id: u8, payload: &'a [u8]) -> Option<Self> {
        UbxClassId::try_from_u8(class_u8).map(|class| Self { class, id, payload })
    }
}

#[allow(unused)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum UbxState {
    #[default]
    WaitingForSync1,
    WaitingForSync2,
    Class,
    Id,
    LengthLow,
    LengthHigh(u8),
    Payload(usize),
    ChecksumA,
    ChecksumB(u8),
}

impl UbxState {
    pub const SYNC_BYTE_1: u8 = 0xB5;
    pub const SYNC_BYTE_2: u8 = 0x62;

    pub fn on_data_received(&mut self, packet: &mut UbxPacket, byte: u8) -> bool {
        let mut complete = false;

        *self = match *self {
            Self::WaitingForSync1 => {
                if byte == Self::SYNC_BYTE_1 {
                    Self::WaitingForSync2
                } else {
                    Self::WaitingForSync1
                }
            }
            Self::WaitingForSync2 => {
                if byte == Self::SYNC_BYTE_2 {
                    Self::Class
                } else if byte == Self::SYNC_BYTE_1 {
                    // Stay here so a repeated sync byte can begin a frame.
                    Self::WaitingForSync2
                } else {
                    Self::WaitingForSync1
                }
            }
            Self::Class => {
                packet.class = byte;
                packet.checksum_a = byte;
                packet.checksum_b = byte;
                Self::Id
            }
            Self::Id => {
                packet.id = byte;
                packet.update_checksum(byte);
                Self::LengthLow
            }
            Self::LengthLow => {
                packet.update_checksum(byte);
                Self::LengthHigh(byte)
            }
            Self::LengthHigh(length_low) => {
                packet.payload_length = u16::from_le_bytes([length_low, byte]) as usize;
                packet.update_checksum(byte);
                if packet.payload_length > UbxPacket::MAX_PAYLOAD_SIZE {
                    Self::WaitingForSync1
                } else if packet.payload_length == 0 {
                    Self::ChecksumA
                } else {
                    Self::Payload(0)
                }
            }
            Self::Payload(mut payload_index) => {
                packet.payload[payload_index] = byte;
                payload_index += 1;
                packet.update_checksum(byte);
                if payload_index == packet.payload_length { Self::ChecksumA } else { Self::Payload(payload_index) }
            }
            Self::ChecksumA => Self::ChecksumB(byte),
            Self::ChecksumB(received_checksum_a) => {
                if received_checksum_a == packet.checksum_a && byte == packet.checksum_b {
                    complete = true;
                }
                Self::WaitingForSync1
            }
        };

        complete
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UbxPacket {
    class: u8,
    id: u8,
    payload_length: usize,

    payload: [u8; Self::MAX_PAYLOAD_SIZE],

    checksum_a: u8,
    checksum_b: u8,
}

impl Default for UbxPacket {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(unused)]
impl UbxPacket {
    pub const MAX_PAYLOAD_SIZE: usize = 256;

    pub const fn new() -> Self {
        Self { class: 0, id: 0, payload_length: 0, payload: [0; Self::MAX_PAYLOAD_SIZE], checksum_a: 0, checksum_b: 0 }
    }

    fn reset(&mut self) {
        self.payload_length = 0;
        self.checksum_a = 0;
        self.checksum_b = 0;
    }

    #[inline]
    fn update_checksum(&mut self, byte: u8) {
        self.checksum_a = self.checksum_a.wrapping_add(byte);
        self.checksum_b = self.checksum_b.wrapping_add(self.checksum_a);
    }

    pub fn try_ubx_message(&self) -> Option<UbxMessage<'_>> {
        UbxMessage::new_from_u8_class(self.class, self.id, &self.payload[..self.payload_length])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UbxParser {
    state: UbxState,
    packet: UbxPacket,
}

impl Default for UbxParser {
    fn default() -> Self {
        Self::new()
    }
}

impl UbxParser {
    pub const MAX_PAYLOAD_SIZE: usize = 256;

    pub const fn new() -> Self {
        Self { state: UbxState::WaitingForSync1, packet: UbxPacket::new() }
    }

    fn reset(&mut self) {
        self.state = UbxState::WaitingForSync1;
        self.packet.reset();
    }
}

#[allow(unused)]
impl UbxParser {
    pub fn on_data_received(&mut self, byte: u8) -> Option<UbxMessage<'_>> {
        if self.state.on_data_received(&mut self.packet, byte) { self.packet.try_ubx_message() } else { None }
    }
}

pub struct Parse;

impl Parse {
    #[inline]
    pub fn try_read_u32(bytes: &[u8]) -> Option<u32> {
        let bytes: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    }

    #[inline]
    pub fn try_read_i32(bytes: &[u8]) -> Option<i32> {
        let bytes: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        Some(i32::from_le_bytes(bytes))
    }

    #[inline]
    pub fn try_read_u16(bytes: &[u8]) -> Option<u16> {
        let bytes: [u8; 2] = bytes.get(..2)?.try_into().ok()?;
        Some(u16::from_le_bytes(bytes))
    }

    #[inline]
    pub fn try_read_i16(bytes: &[u8]) -> Option<i16> {
        let bytes: [u8; 2] = bytes.get(..2)?.try_into().ok()?;
        Some(i16::from_le_bytes(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_empty_message_is_received() {
        let frame = [
            0xB5, 0x62, // sync
            0x01, 0x07, // NAV-PVT
            0x00, 0x00, // zero-length payload
            0x08, 0x19, // checksum
        ];
        let mut parser = UbxParser::new();
        let mut result = None;
        for byte in frame {
            result = parser.on_data_received(byte);
        }
        assert_eq!(result, Some(UbxMessage { class: UbxClassId::Nav, id: 0x07, payload: &[] }));
    }
    #[test]
    fn valid_message_with_payload_is_received() {
        let frame = [0xB5, 0x62, 0x01, 0x02, 0x03, 0x00, 0x11, 0x22, 0x33, 0x6C, 0xCC];
        let mut parser = UbxParser::new();
        let mut result = None;
        for byte in frame {
            assert!(result.is_none());
            result = parser.on_data_received(byte);
        }
        assert_eq!(result, Some(UbxMessage { class: UbxClassId::Nav, id: 0x02, payload: &[0x11, 0x22, 0x33] }));
    }
    #[test]
    fn invalid_checksum_is_rejected() {
        let frame = [
            0xB5, 0x62, 0x01, 0x02, 0x03, 0x00, 0x11, 0x22, 0x33, 0x6C, 0xCD, // CK_B deliberately wrong
        ];
        let mut parser = UbxParser::new();
        let mut result = None;
        for byte in frame {
            result = parser.on_data_received(byte);
        }
        assert_eq!(result, None);
    }
    #[test]
    fn parser_recovers_after_invalid_checksum() {
        let bad_frame = [
            0xB5, 0x62, 0x01, 0x02, 0x03, 0x00, 0x11, 0x22, 0x33, 0x6C, 0xCD, // Bad CK_B
        ];
        let good_frame = [
            0xB5, 0x62, 0x01, 0x02, 0x03, 0x00, 0x11, 0x22, 0x33, 0x6C, 0xCC, // Correct checksum
        ];
        let mut parser = UbxParser::new();
        for byte in bad_frame {
            assert!(parser.on_data_received(byte).is_none());
        }
        let mut result = None;
        for byte in good_frame {
            result = parser.on_data_received(byte);
        }
        assert_eq!(result, Some(UbxMessage { class: UbxClassId::Nav, id: 0x02, payload: &[0x11, 0x22, 0x33] }));
    }
    #[test]
    fn oversized_payload_is_rejected() {
        let payload_length = UbxPacket::MAX_PAYLOAD_SIZE + 1;

        let length_bytes = payload_length.to_le_bytes();

        let frame = [
            0xB5,
            0x62, // sync
            0x01,
            0x02, // class, ID
            length_bytes[0],
            length_bytes[1],
        ];
        let mut parser = UbxParser::new();
        for byte in frame {
            assert!(parser.on_data_received(byte).is_none());
        }
    }
    #[test]
    fn oversized_payload_is_rejected_and_parser_recovers() {
        #[allow(clippy::cast_possible_truncation)]
        let length_bytes = (UbxPacket::MAX_PAYLOAD_SIZE as u16 + 1).to_le_bytes();
        let oversized_frame_start = [0xB5, 0x62, 0x01, 0x02, length_bytes[0], length_bytes[1]];
        let good_frame = [0xB5, 0x62, 0x01, 0x02, 0x03, 0x00, 0x11, 0x22, 0x33, 0x6C, 0xCC];
        let mut parser = UbxParser::new();
        for byte in oversized_frame_start {
            assert!(parser.on_data_received(byte).is_none());
        }
        let mut result = None;
        for byte in good_frame {
            result = parser.on_data_received(byte);
        }
        assert_eq!(result, Some(UbxMessage { class: UbxClassId::Nav, id: 0x02, payload: &[0x11, 0x22, 0x33] }));
    }
}
