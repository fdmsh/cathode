//! QR codes as PNG (Telegram can't show SVG): a tiny grayscale PNG encoder on flate2.

use std::io::Write;

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.sum().to_be_bytes());
}

/// 8-bit grayscale image, `px` = width*height bytes.
pub fn encode_gray(width: u32, height: u32, px: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(px.len() + height as usize);
    for row in px.chunks(width as usize) {
        raw.push(0); // filter: none
        raw.extend_from_slice(row);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let _ = z.write_all(&raw);
    let idat = z.finish().unwrap_or_default();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 0, 0, 0, 0]); // 8 bit, grayscale, deflate, no filter, no interlace
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

pub fn qr_png(text: &str, scale: usize) -> Option<Vec<u8>> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M).ok()?;
    let w = code.width();
    let colors = code.to_colors();
    let quiet = 4;
    let size = (w + 2 * quiet) * scale;
    let mut px = vec![255u8; size * size];
    for y in 0..size {
        for x in 0..size {
            let (mx, my) = (x / scale, y / scale);
            if mx >= quiet && my >= quiet && mx < w + quiet && my < w + quiet && colors[(my - quiet) * w + (mx - quiet)] == qrcode::Color::Dark {
                px[y * size + x] = 0;
            }
        }
    }
    Some(encode_gray(size as u32, size as u32, &px))
}

#[cfg(test)]
mod tests {
    #[test]
    fn png_header_and_size() {
        let p = super::qr_png("https://example.com/sub/abc", 4).unwrap();
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&p[12..16], b"IHDR");
        let w = u32::from_be_bytes([p[16], p[17], p[18], p[19]]);
        assert!(w >= (21 + 8) * 4);
        assert_eq!(&p[p.len() - 8..p.len() - 4], b"IEND");
    }
}
