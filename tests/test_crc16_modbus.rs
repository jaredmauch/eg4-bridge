//! Compare `crc16` (current) with the maintained `crc` crate for CRC-16/MODBUS.
//!
//! Production checksums use little-endian bytes of the u16 result (see
//! `TranslatedData::checksum` / `PacketDecoder::verify_checksum`).

fn crc16_modbus_le(data: &[u8]) -> [u8; 2] {
    crc16::State::<crc16::MODBUS>::calculate(data).to_le_bytes()
}

fn crc_crate_modbus_le(data: &[u8]) -> [u8; 2] {
    crc::Crc::<u16>::new(&crc::CRC_16_MODBUS)
        .checksum(data)
        .to_le_bytes()
}

/// Classic check value for CRC-16/MODBUS over ASCII `"123456789"` is `0x4B37`.
#[test]
fn both_match_modbus_check_value() {
    let data = b"123456789";
    assert_eq!(crc16_modbus_le(data), [0x37, 0x4b]);
    assert_eq!(crc_crate_modbus_le(data), [0x37, 0x4b]);
}

#[test]
fn crc_crate_matches_crc16_on_varied_inputs() {
    let cases: &[&[u8]] = &[
        b"",
        b"\x00",
        b"\xff",
        b"\x00\x00",
        b"\xff\xff",
        b"hello",
        b"123456789",
        &[0u8; 64],
        &[0xffu8; 64],
        // Prefix of a TranslatedData body (device function + serial-like bytes).
        &[1, 3, b'5', b'5', b'5', b'5', b'5', b'5', b'5', b'5', b'5', b'5', 12, 0, 6],
    ];

    for data in cases {
        assert_eq!(
            crc_crate_modbus_le(data),
            crc16_modbus_le(data),
            "mismatch for {data:?}"
        );
    }
}

/// Golden on-wire TranslatedData frames (TCP function 194) store MODBUS CRC in the last two bytes
/// over `frame[20..len-2]` — same slice production checksums use.
#[test]
fn both_match_golden_translated_data_checksums() {
    // Keep in sync with tests/test_packet_tcp_frames/golden.rs TranslatedData vectors.
    let frames: &[&[u8]] = &[
        &[
            161, 26, 2, 0, 37, 0, 1, 194, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 23, 0, 1, 3, 53,
            53, 53, 53, 53, 53, 53, 53, 53, 53, 12, 0, 6, 22, 6, 20, 5, 16, 57, 93, 135,
        ],
        &[
            161, 26, 2, 0, 32, 0, 1, 194, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 18, 0, 1, 6, 53,
            53, 53, 53, 53, 53, 53, 53, 53, 53, 66, 0, 100, 0, 73, 173,
        ],
        &[
            161, 26, 2, 0, 32, 0, 1, 194, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 18, 0, 1, 16, 53,
            53, 53, 53, 53, 53, 53, 53, 53, 53, 12, 0, 3, 0, 226, 187,
        ],
    ];

    for frame in frames {
        assert_eq!(frame[7], 194, "expected TranslatedData tcp function");
        let payload = &frame[20..frame.len() - 2];
        let stored = [frame[frame.len() - 2], frame[frame.len() - 1]];
        let from_crc16 = crc16_modbus_le(payload);
        let from_crc = crc_crate_modbus_le(payload);
        assert_eq!(from_crc16, stored, "crc16 must match on-wire checksum");
        assert_eq!(from_crc, stored, "crc crate must match on-wire checksum");
        assert_eq!(from_crc, from_crc16);
    }
}
