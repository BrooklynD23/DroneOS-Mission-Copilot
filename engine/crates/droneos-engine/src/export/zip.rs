//! A stored (uncompressed) ZIP writer: enough for a KMZ, no crate needed.
//!
//! ponytail: no ZIP64, so under 4 GiB and 65,535 entries, and ASCII names only.
//! A KMZ here is two XML files of at most 999 waypoints.

/// CRC-32 (IEEE, reflected 0xEDB88320), bit by bit.
pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

/// DOS date 1980-01-01, so the same mission gives the same bytes.
const DATE: u16 = 0x21;

/// The fields local and central headers share: version needed, flags, method
/// (stored), time, date, CRC, both sizes, name length and extra length.
fn common(out: &mut Vec<u8>, name: &str, data: &[u8]) {
    for v in [20, 0, 0, 0, DATE] {
        out.extend(v.to_le_bytes());
    }
    for v in [crc32(data), data.len() as u32, data.len() as u32] {
        out.extend(v.to_le_bytes());
    }
    out.extend((name.len() as u16).to_le_bytes());
    out.extend(0u16.to_le_bytes());
}

/// `files`: (path in the archive, contents).
pub fn stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let offset = out.len() as u32;
        out.extend(0x0403_4b50u32.to_le_bytes());
        common(&mut out, name, data);
        out.extend(name.as_bytes());
        out.extend(*data);

        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes()); // version made by
        common(&mut central, name, data);
        // comment length, disk, internal attributes, external attributes
        central.extend([0u8; 10]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let (start, size) = (out.len() as u32, central.len() as u32);
    let count = files.len() as u16;
    out.extend(central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    for v in [0, 0, count, count] {
        out.extend(v.to_le_bytes());
    }
    out.extend(size.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}
