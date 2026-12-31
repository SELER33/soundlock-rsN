use std::env;
use std::fs;
use std::path::PathBuf;

/// Standard Windows icon sizes covering 100%..250% DPI (titlebar, taskbar,
/// desktop, Start menu, and File Explorer Extra Large icons).
const ICON_SIZES: &[u32] = &[16, 20, 24, 32, 40, 48, 64, 128, 256];

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const LANG_EN_US: u16 = 0x0409;
const RES_FLAGS_ICON: u16 = 0x1030; // MOVEABLE | PURE | DISCARDABLE

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let manifest_path = manifest_dir.join("app.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest_path.display()
        );

        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let res_path = out_dir.join("app_icon.res");
        let res_bytes = build_icon_res(ICON_SIZES);
        fs::write(&res_path, &res_bytes).expect("failed to write app_icon.res");
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    }
}

/// Renders the SoundLock RSN green limiter-badge icon (matching `IconState::Enabled`
/// in `src/icon.rs`) as straight-alpha RGBA8 pixels (top-down row order) with 4x4 SSAA.
fn render_icon_rgba(size: u32) -> Vec<u8> {
    let w = size as usize;
    let h = size as usize;
    let mut rgba = vec![0u8; w * h * 4];

    let bg_top = (0x10 as f32, 0xB9 as f32, 0x81 as f32);
    let bg_bot = (0x05 as f32, 0x96 as f32, 0x69 as f32);
    let accent = (0xFF as f32, 0xFF as f32, 0xFF as f32);

    let fs = size as f32;
    let cx = fs * 0.5;
    let cy = fs * 0.5;
    let half = fs * 0.44;
    let corner = fs * 0.24;

    const SS: usize = 4;
    const SS_F: f32 = SS as f32;
    const SS_TOTAL: f32 = (SS * SS) as f32;

    for py in 0..h {
        for px in 0..w {
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;
            let mut inside = 0u32;

            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS_F;
                    let y = py as f32 + (sy as f32 + 0.5) / SS_F;

                    // Rounded square SDF
                    let dx = (x - cx).abs() - (half - corner);
                    let dy = (y - cy).abs() - (half - corner);
                    let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - corner;

                    if dist <= 0.0 {
                        let t = (y / fs).clamp(0.0, 1.0);
                        let mut r = bg_top.0 * (1.0 - t) + bg_bot.0 * t;
                        let mut g = bg_top.1 * (1.0 - t) + bg_bot.1 * t;
                        let mut b = bg_top.2 * (1.0 - t) + bg_bot.2 * t;

                        let nx = (x - cx) / half;
                        let ny = (y - cy) / half;

                        let mut fg = false;
                        // Horizontal limiter ceiling bar near top
                        if nx.abs() <= 0.58 && (ny - (-0.42)).abs() <= 0.11 {
                            fg = true;
                        }
                        // 3 vertical equalizer bars below the ceiling bar
                        const BARS: [(f32, f32, f32); 3] = [
                            (-0.40, -0.05, 0.55),
                            (0.00, -0.22, 0.55),
                            (0.40, 0.08, 0.55),
                        ];
                        for &(bx, top, bot) in &BARS {
                            if (nx - bx).abs() <= 0.12 && ny >= top && ny <= bot {
                                fg = true;
                            }
                        }

                        if fg {
                            r = accent.0;
                            g = accent.1;
                            b = accent.2;
                        }

                        acc_r += r;
                        acc_g += g;
                        acc_b += b;
                        inside += 1;
                    }
                }
            }

            let off = (py * w + px) * 4;
            if inside > 0 {
                let inv = 1.0 / inside as f32;
                rgba[off] = (acc_r * inv).round().clamp(0.0, 255.0) as u8;
                rgba[off + 1] = (acc_g * inv).round().clamp(0.0, 255.0) as u8;
                rgba[off + 2] = (acc_b * inv).round().clamp(0.0, 255.0) as u8;
                rgba[off + 3] = ((inside as f32 * 255.0) / SS_TOTAL)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }

    rgba
}

/// Encodes an icon entry as a standard 32-bit BGRA bottom-up DIB + 1-bit AND mask.
fn encode_ico_dib(size: u32, rgba: &[u8]) -> Vec<u8> {
    let w = size as usize;
    let h = size as usize;
    let and_stride = ((w + 31) / 32) * 4;
    let mut out = Vec::with_capacity(40 + w * h * 4 + and_stride * h);

    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&0u32.to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    // XOR color bitmap: bottom-up, straight BGRA
    for py in (0..h).rev() {
        for px in 0..w {
            let off = (py * w + px) * 4;
            out.push(rgba[off + 2]); // B
            out.push(rgba[off + 1]); // G
            out.push(rgba[off]); // R
            out.push(rgba[off + 3]); // A
        }
    }

    // AND monochrome mask: bottom-up, 1 = transparent, 0 = opaque, DWORD-aligned rows
    for py in (0..h).rev() {
        let mut row = vec![0u8; and_stride];
        for px in 0..w {
            let alpha = rgba[(py * w + px) * 4 + 3];
            if alpha == 0 {
                row[px / 8] |= 1u8 << (7 - (px % 8));
            }
        }
        out.extend_from_slice(&row);
    }

    out
}

/// Encodes a 256x256 (or any size) icon image as a valid 8-bit RGBA PNG using
/// PNG Sub filter + RFC 1951 fixed-Huffman RLE deflate to keep the executable tiny.
fn encode_png_rgba(size: u32, rgba: &[u8]) -> Vec<u8> {
    let w = size as usize;
    let h = size as usize;
    let row_bytes = w * 4;

    // Apply PNG filter type 1 (Sub) per scanline so flat horizontal spans become zeros
    let mut raw = Vec::with_capacity(h * (1 + row_bytes));
    for py in 0..h {
        raw.push(1u8); // Filter type 1 = Sub
        let row = &rgba[py * row_bytes..(py + 1) * row_bytes];
        for i in 0..row_bytes {
            let left = if i >= 4 { row[i - 4] } else { 0 };
            raw.push(row[i].wrapping_sub(left));
        }
    }

    let zlib_data = zlib_compress_fixed_rle(&raw);

    let mut png = Vec::with_capacity(64 + zlib_data.len());
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    // IHDR
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // color type: RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut png, *b"IHDR", &ihdr);

    // IDAT
    write_png_chunk(&mut png, *b"IDAT", &zlib_data);

    // IEND
    write_png_chunk(&mut png, *b"IEND", &[]);
    png
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    let crc = crc32_ieee(&chunk_type, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32_ieee(chunk_type: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

struct BitWriter {
    out: Vec<u8>,
    buf: u32,
    bits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            buf: 0,
            bits: 0,
        }
    }

    fn write_lsb(&mut self, val: u32, count: u32) {
        self.buf |= val << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.bits -= 8;
        }
    }

    fn write_msb(&mut self, val: u32, count: u32) {
        let mut rev = 0u32;
        for i in 0..count {
            if (val & (1 << (count - 1 - i))) != 0 {
                rev |= 1 << i;
            }
        }
        self.write_lsb(rev, count);
    }

    fn write_fixed_sym(&mut self, sym: u32) {
        if sym <= 143 {
            self.write_msb(0x30 + sym, 8);
        } else if sym <= 255 {
            self.write_msb(0x190 + (sym - 144), 9);
        } else if sym <= 279 {
            self.write_msb(sym - 256, 7);
        } else {
            self.write_msb(0xC0 + (sym - 280), 8);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.buf & 0xFF) as u8);
        }
        self.out
    }
}

/// RFC 1951 length code table: (base_length, extra_bits, symbol)
const LEN_TABLE: [(usize, u32, u32); 29] = [
    (3, 0, 257), (4, 0, 258), (5, 0, 259), (6, 0, 260),
    (7, 0, 261), (8, 0, 262), (9, 0, 263), (10, 0, 264),
    (11, 1, 265), (13, 1, 266), (15, 1, 267), (17, 1, 268),
    (19, 2, 269), (23, 2, 270), (27, 2, 271), (31, 2, 272),
    (35, 3, 273), (43, 3, 274), (51, 3, 275), (59, 3, 276),
    (67, 4, 277), (83, 4, 278), (99, 4, 279), (115, 4, 280),
    (131, 5, 281), (163, 5, 282), (195, 5, 283), (227, 5, 284),
    (258, 0, 285),
];

fn encode_length(bw: &mut BitWriter, len: usize) {
    let mut chosen = LEN_TABLE[0];
    for &entry in &LEN_TABLE {
        if len >= entry.0 {
            chosen = entry;
        } else {
            break;
        }
    }
    bw.write_fixed_sym(chosen.2);
    if chosen.1 > 0 {
        bw.write_lsb((len - chosen.0) as u32, chosen.1);
    }
}

/// Compresses `raw` into a valid RFC 1950 zlib stream using a single RFC 1951
/// fixed-Huffman block with distance-1 RLE matching.
fn zlib_compress_fixed_rle(raw: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new();
    bw.write_lsb(1, 1); // BFINAL = 1
    bw.write_lsb(1, 2); // BTYPE = 01 (fixed Huffman)

    let mut i = 0usize;
    while i < raw.len() {
        let b = raw[i];
        let mut run = 1usize;
        while i + run < raw.len() && raw[i + run] == b && run < 259 {
            run += 1;
        }
        // Emit first literal byte
        bw.write_fixed_sym(b as u32);
        i += 1;
        let rem = run - 1;
        if rem >= 3 {
            // Distance-1 match (code 0 = 5 bits 00000, 0 extra bits)
            let match_len = rem.min(258);
            encode_length(&mut bw, match_len);
            bw.write_msb(0, 5);
            i += match_len;
        }
    }

    bw.write_fixed_sym(256); // End of block
    let deflate = bw.finish();

    let mut out = Vec::with_capacity(2 + deflate.len() + 4);
    out.push(0x78); // CMF: deflate, 32K window
    out.push(0x01); // FLG: FCHECK satisfies (0x7801 % 31 == 0)
    out.extend_from_slice(&deflate);
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

/// Appends a single ordinal-type, ordinal-name resource record to a 32-bit `.res` buffer.
fn push_res_entry(buf: &mut Vec<u8>, type_id: u16, name_id: u16, data: &[u8]) {
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes()); // DataSize
    buf.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes()); // TYPE ordinal marker
    buf.extend_from_slice(&type_id.to_le_bytes()); // TYPE ID
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes()); // NAME ordinal marker
    buf.extend_from_slice(&name_id.to_le_bytes()); // NAME ID
    buf.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    buf.extend_from_slice(&RES_FLAGS_ICON.to_le_bytes()); // MemoryFlags
    buf.extend_from_slice(&LANG_EN_US.to_le_bytes()); // LanguageId
    buf.extend_from_slice(&0u32.to_le_bytes()); // Version
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(data);
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

/// Builds a complete 32-bit Win32 `.res` file containing `RT_ICON` entries (IDs 1..=N)
/// and one `RT_GROUP_ICON` entry (ID 1) without touching `RT_MANIFEST`.
fn build_icon_res(sizes: &[u32]) -> Vec<u8> {
    let mut res = Vec::new();

    // Mandatory 32-byte empty header record marking a 32-bit .res file
    res.extend_from_slice(&0u32.to_le_bytes()); // DataSize
    res.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    res.extend_from_slice(&0xFFFFu16.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&0xFFFFu16.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    res.extend_from_slice(&0u16.to_le_bytes()); // MemoryFlags
    res.extend_from_slice(&0u16.to_le_bytes()); // LanguageId
    res.extend_from_slice(&0u32.to_le_bytes()); // Version
    res.extend_from_slice(&0u32.to_le_bytes()); // Characteristics

    let mut group_dir = Vec::with_capacity(6 + 14 * sizes.len());
    group_dir.extend_from_slice(&0u16.to_le_bytes()); // idReserved
    group_dir.extend_from_slice(&1u16.to_le_bytes()); // idType = 1 (Icon)
    group_dir.extend_from_slice(&(sizes.len() as u16).to_le_bytes()); // idCount

    for (idx, &size) in sizes.iter().enumerate() {
        let icon_id = (idx + 1) as u16;
        let rgba = render_icon_rgba(size);
        let payload = if size >= 256 {
            encode_png_rgba(size, &rgba)
        } else {
            encode_ico_dib(size, &rgba)
        };

        push_res_entry(&mut res, RT_ICON, icon_id, &payload);

        let dim_byte = if size >= 256 { 0u8 } else { size as u8 };
        group_dir.push(dim_byte); // bWidth
        group_dir.push(dim_byte); // bHeight
        group_dir.push(0u8); // bColorCount
        group_dir.push(0u8); // bReserved
        group_dir.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        group_dir.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        group_dir.extend_from_slice(&(payload.len() as u32).to_le_bytes()); // dwBytesInRes
        group_dir.extend_from_slice(&icon_id.to_le_bytes()); // nId
    }

    push_res_entry(&mut res, RT_GROUP_ICON, 1, &group_dir);
    res
}
