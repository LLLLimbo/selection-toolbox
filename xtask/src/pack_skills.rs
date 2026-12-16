use anyhow::{bail, Context, Result};
use flate2::write::DeflateEncoder;
use flate2::Compression;
use std::fs;
use std::io::Write;
use std::path::Path;

pub const SKILLS: [&str; 2] = ["ozon-deep-research", "seerfar-ozon-product-selection"];

/// Reads a skill file and normalizes CRLF -> LF for text assets so deterministic
/// `.skill` archives and contract checks produce identical bytes across Windows/macOS/Linux
/// regardless of Git `core.autocrlf`.
pub fn read_normalized_skill_file(path: &Path) -> Result<Vec<u8>> {
    let raw = fs::read(path)?;
    let is_text = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "md" | "js" | "mjs" | "ts" | "json" | "txt" | "yml" | "yaml" | "toml" | "sh" | "ps1"
            )
        })
        .unwrap_or(false);
    if !is_text || !raw.contains(&b'\r') {
        return Ok(raw);
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\r' && raw.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        out.push(raw[i]);
        i += 1;
    }
    Ok(out)
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xedb8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

struct ZipEntry {
    name: String,
    is_dir: bool,
    data: Vec<u8>,
}

fn collect_entries(root: &Path, skill: &str) -> Result<Vec<ZipEntry>> {
    let base_dir = root.join("resources").join("skills").join(skill);
    if !base_dir.is_dir() {
        bail!("Canonical skill directory not found: {}", base_dir.display());
    }

    let mut entries = vec![ZipEntry {
        name: format!("{skill}/"),
        is_dir: true,
        data: Vec::new(),
    }];

    fn walk(dir: &Path, prefix: &str, out: &mut Vec<ZipEntry>) -> Result<()> {
        let mut items: Vec<_> = fs::read_dir(dir)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        items.sort_by_key(|e| e.file_name().to_string_lossy().to_string());

        for entry in items {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".DS_Store" || name == "Thumbs.db" {
                continue;
            }
            let full = entry.path();
            let rel = format!("{prefix}/{name}");
            if full.is_dir() {
                out.push(ZipEntry {
                    name: format!("{rel}/"),
                    is_dir: true,
                    data: Vec::new(),
                });
                walk(&full, &rel, out)?;
            } else {
                out.push(ZipEntry {
                    name: rel,
                    is_dir: false,
                    data: read_normalized_skill_file(&full)?,
                });
            }
        }
        Ok(())
    }

    walk(&base_dir, skill, &mut entries)?;
    Ok(entries)
}

fn build_deterministic_zip(entries: &[ZipEntry]) -> Result<Vec<u8>> {
    let dos_time: u16 = 0x0000;
    let dos_date: u16 = ((2026 - 1980) << 9) | (12 << 5) | 15;

    let mut local_buf = Vec::new();
    let mut central_buf = Vec::new();

    for entry in entries {
        let name_bytes = entry.name.as_bytes();
        let raw = &entry.data;
        let checksum = if entry.is_dir { 0 } else { crc32(raw) };

        let (method, payload): (u16, Vec<u8>) = if !entry.is_dir && !raw.is_empty() {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
            enc.write_all(raw)?;
            let deflated = enc.finish()?;
            if deflated.len() < raw.len() {
                (8, deflated)
            } else {
                (0, raw.clone())
            }
        } else {
            (0, raw.clone())
        };

        let offset = local_buf.len() as u32;

        // Local File Header
        local_buf.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        local_buf.extend_from_slice(&20_u16.to_le_bytes());
        local_buf.extend_from_slice(&0x0800_u16.to_le_bytes());
        local_buf.extend_from_slice(&method.to_le_bytes());
        local_buf.extend_from_slice(&dos_time.to_le_bytes());
        local_buf.extend_from_slice(&dos_date.to_le_bytes());
        local_buf.extend_from_slice(&checksum.to_le_bytes());
        local_buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        local_buf.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        local_buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        local_buf.extend_from_slice(&0_u16.to_le_bytes());
        local_buf.extend_from_slice(name_bytes);
        local_buf.extend_from_slice(&payload);

        // Central Directory Header
        central_buf.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central_buf.extend_from_slice(&20_u16.to_le_bytes());
        central_buf.extend_from_slice(&20_u16.to_le_bytes());
        central_buf.extend_from_slice(&0x0800_u16.to_le_bytes());
        central_buf.extend_from_slice(&method.to_le_bytes());
        central_buf.extend_from_slice(&dos_time.to_le_bytes());
        central_buf.extend_from_slice(&dos_date.to_le_bytes());
        central_buf.extend_from_slice(&checksum.to_le_bytes());
        central_buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        central_buf.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        central_buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central_buf.extend_from_slice(&0_u16.to_le_bytes());
        central_buf.extend_from_slice(&0_u16.to_le_bytes());
        central_buf.extend_from_slice(&0_u16.to_le_bytes());
        central_buf.extend_from_slice(&0_u16.to_le_bytes());
        let ext_attr: u32 = if entry.is_dir { 0x10 } else { 0x00 };
        central_buf.extend_from_slice(&ext_attr.to_le_bytes());
        central_buf.extend_from_slice(&offset.to_le_bytes());
        central_buf.extend_from_slice(name_bytes);
    }

    let cd_offset = local_buf.len() as u32;
    let cd_size = central_buf.len() as u32;
    let count = entries.len() as u16;

    let mut out = Vec::with_capacity(local_buf.len() + central_buf.len() + 22);
    out.extend_from_slice(&local_buf);
    out.extend_from_slice(&central_buf);
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    Ok(out)
}

pub fn run(root: &Path) -> Result<()> {
    for skill in SKILLS {
        let entries = collect_entries(root, skill)?;
        let zip_bytes = build_deterministic_zip(&entries)?;
        let out_path = root.join(format!("{skill}.skill"));
        fs::write(&out_path, &zip_bytes)
            .with_context(|| format!("Failed to write {}", out_path.display()))?;
        let file_count = entries.iter().filter(|e| !e.is_dir).count();
        println!(
            "[PACK] {skill}.skill ({file_count} files, {} bytes)",
            zip_bytes.len()
        );
    }
    Ok(())
}
