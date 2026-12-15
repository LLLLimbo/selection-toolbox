#!/usr/bin/env node
/**
 * Deterministically packages canonical bundled skills from `src-tauri/resources/skills/<name>/`
 * into root `<name>.skill` ZIP archives (zero external dependencies, Node 22+).
 */

import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, "..");

const SKILLS = ["ozon-deep-research", "seerfar-ozon-product-selection"];

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
    }
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC32_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function collectEntries(skillName) {
  const baseDir = path.join(ROOT, "src-tauri", "resources", "skills", skillName);
  if (!fs.existsSync(baseDir)) {
    throw new Error(`Canonical skill directory not found: ${baseDir}`);
  }

  const entries = [];
  function walk(dir, relPrefix) {
    const dirents = fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) =>
      a.name.localeCompare(b.name)
    );
    for (const d of dirents) {
      const full = path.join(dir, d.name);
      const rel = `${relPrefix}/${d.name}`;
      if (d.isDirectory()) {
        entries.push({ name: `${rel}/`, isDir: true, data: Buffer.alloc(0) });
        walk(full, rel);
      } else {
        entries.push({ name: rel, isDir: false, data: fs.readFileSync(full) });
      }
    }
  }

  entries.push({ name: `${skillName}/`, isDir: true, data: Buffer.alloc(0) });
  walk(baseDir, skillName);
  return entries;
}

function buildDeterministicZip(entries) {
  // Fixed DOS timestamp: 2026-12-15 00:00:00 for deterministic output
  const dosTime = 0x0000;
  const dosDate = ((2026 - 1980) << 9) | (12 << 5) | 15;

  const localParts = [];
  const centralParts = [];
  let offset = 0;

  for (const entry of entries) {
    const nameBuf = Buffer.from(entry.name, "utf8");
    const raw = entry.data;
    const checksum = entry.isDir ? 0 : crc32(raw);

    let method = 0; // STORE
    let payload = raw;
    if (!entry.isDir && raw.length > 0) {
      const deflated = zlib.deflateRawSync(raw, { level: 9 });
      if (deflated.length < raw.length) {
        method = 8; // DEFLATE
        payload = deflated;
      }
    }

    // Local File Header (30 bytes + name)
    const lfh = Buffer.alloc(30);
    lfh.writeUInt32LE(0x04034b50, 0);
    lfh.writeUInt16LE(20, 4); // version needed
    lfh.writeUInt16LE(0x0800, 6); // UTF-8 filename flag
    lfh.writeUInt16LE(method, 8);
    lfh.writeUInt16LE(dosTime, 10);
    lfh.writeUInt16LE(dosDate, 12);
    lfh.writeUInt32LE(checksum, 14);
    lfh.writeUInt32LE(payload.length, 18);
    lfh.writeUInt32LE(raw.length, 22);
    lfh.writeUInt16LE(nameBuf.length, 26);
    lfh.writeUInt16LE(0, 28); // extra len

    localParts.push(lfh, nameBuf, payload);

    // Central Directory Header (46 bytes + name)
    const cdh = Buffer.alloc(46);
    cdh.writeUInt32LE(0x02014b50, 0);
    cdh.writeUInt16LE(20, 4); // version made by
    cdh.writeUInt16LE(20, 6); // version needed
    cdh.writeUInt16LE(0x0800, 8); // UTF-8 flag
    cdh.writeUInt16LE(method, 10);
    cdh.writeUInt16LE(dosTime, 12);
    cdh.writeUInt16LE(dosDate, 14);
    cdh.writeUInt32LE(checksum, 16);
    cdh.writeUInt32LE(payload.length, 20);
    cdh.writeUInt32LE(raw.length, 24);
    cdh.writeUInt16LE(nameBuf.length, 28);
    cdh.writeUInt16LE(0, 30); // extra len
    cdh.writeUInt16LE(0, 32); // comment len
    cdh.writeUInt16LE(0, 34); // disk number
    cdh.writeUInt16LE(0, 36); // internal attrs
    cdh.writeUInt32LE(entry.isDir ? 0x10 : 0x00, 38); // external attrs
    cdh.writeUInt32LE(offset, 42);

    centralParts.push(cdh, nameBuf);
    offset += lfh.length + nameBuf.length + payload.length;
  }

  const centralDir = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(centralDir.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);

  return Buffer.concat([...localParts, centralDir, eocd]);
}

for (const skill of SKILLS) {
  const entries = collectEntries(skill);
  const zipBuf = buildDeterministicZip(entries);
  const outPath = path.join(ROOT, `${skill}.skill`);
  fs.writeFileSync(outPath, zipBuf);
  const fileCount = entries.filter((e) => !e.isDir).length;
  console.log(`[PACK] ${skill}.skill (${fileCount} files, ${zipBuf.length} bytes)`);
}
