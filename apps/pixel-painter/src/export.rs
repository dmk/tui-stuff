use super::state::Document;

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320_u32 & 0_u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}
/// RGBA PNG with lossless stored DEFLATE blocks. No filesystem or platform APIs.
pub fn png(doc: &Document) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..doc.height {
        raw.push(0); // PNG filter: none
        for x in 0..doc.width {
            raw.extend_from_slice(&doc.composite(x, y));
        }
    }
    let mut zlib = vec![0x78, 0x01];
    let count = raw.chunks(65535).len();
    for (i, block) in raw.chunks(65535).enumerate() {
        zlib.push(u8::from(i + 1 == count));
        let size = block.len() as u16;
        zlib.extend_from_slice(&size.to_le_bytes());
        zlib.extend_from_slice(&(!size).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut a, mut b) = (1_u32, 0_u32);
    for byte in raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend_from_slice(&(doc.width as u32).to_be_bytes());
    header.extend_from_slice(&(doc.height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}
