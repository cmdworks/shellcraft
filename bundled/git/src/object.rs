//! Minimal read-only Git object and `HEAD` tree reader (loose objects + packfile v2, no subprocess).

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;

pub type Oid = [u8; 20];

const MAX_OBJECT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_DELTA_DEPTH: u8 = 32;

pub fn parse_oid_hex(s: &str) -> Option<Oid> {
    let s = s.trim();
    if s.len() < 40 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 20];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn oid_hex(oid: &Oid) -> String {
    oid.iter().map(|b| format!("{b:02x}")).collect()
}

/// Shared git directory (`commondir` inside linked worktrees, otherwise `gitdir` itself).
pub fn common_dir(gitdir: &Path) -> PathBuf {
    if let Ok(rel) = fs::read_to_string(gitdir.join("commondir")) {
        let p = Path::new(rel.trim());
        return if p.is_absolute() {
            p.to_path_buf()
        } else {
            gitdir.join(p)
        };
    }
    gitdir.to_path_buf()
}

pub enum HeadState {
    Unborn,
    Commit(Oid),
}

/// Resolve `HEAD` to its commit OID, or `Unborn` on a freshly initialised repository.
pub fn resolve_head(gitdir: &Path, common: &Path) -> Option<HeadState> {
    let head = fs::read_to_string(gitdir.join("HEAD")).ok()?;
    let head = head.trim();
    if let Some(refname) = head.strip_prefix("ref:") {
        let refname = refname.trim();
        for base in [gitdir, common] {
            if let Ok(t) = fs::read_to_string(base.join(refname)) {
                return parse_oid_hex(&t).map(HeadState::Commit);
            }
        }
        if let Ok(packed) = fs::read_to_string(common.join("packed-refs")) {
            for line in packed.lines() {
                if line.starts_with('#') || line.starts_with('^') {
                    continue;
                }
                let mut parts = line.split_whitespace();
                if let (Some(hex), Some(name)) = (parts.next(), parts.next()) {
                    if name == refname {
                        return parse_oid_hex(hex).map(HeadState::Commit);
                    }
                }
            }
        }
        return Some(HeadState::Unborn);
    }
    parse_oid_hex(head).map(HeadState::Commit)
}

/// Collect every tracked blob/symlink/gitlink `(path -> oid)` in `HEAD`'s commit tree.
pub fn head_tree_entries(
    common: &Path,
    commit_oid: &Oid,
    max_entries: usize,
) -> Option<HashMap<String, Oid>> {
    let mut packs = PackIndex::load_all(&common.join("objects/pack"));
    let commit = read_object(common, &mut packs, commit_oid)?;
    let tree_hex = std::str::from_utf8(&commit)
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("tree "))?;
    let tree_oid = parse_oid_hex(tree_hex)?;
    let mut out = HashMap::new();
    walk_tree(common, &mut packs, &tree_oid, "", max_entries, &mut out)?;
    Some(out)
}

fn walk_tree(
    common: &Path,
    packs: &mut [PackIndex],
    tree_oid: &Oid,
    prefix: &str,
    max_entries: usize,
    out: &mut HashMap<String, Oid>,
) -> Option<()> {
    let data = read_object(common, packs, tree_oid)?;
    let mut pos = 0;
    while pos < data.len() {
        let sp = data[pos..].iter().position(|&b| b == b' ')? + pos;
        let mode = std::str::from_utf8(&data[pos..sp]).ok()?;
        let nul = data[sp + 1..].iter().position(|&b| b == 0)? + sp + 1;
        let name = std::str::from_utf8(&data[sp + 1..nul]).ok()?;
        let oid_bytes = data.get(nul + 1..nul + 21)?;
        let mut entry_oid = [0u8; 20];
        entry_oid.copy_from_slice(oid_bytes);
        pos = nul + 21;

        let path = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        if mode == "40000" || mode == "040000" {
            walk_tree(common, packs, &entry_oid, &path, max_entries, out)?;
        } else {
            if out.len() >= max_entries {
                return None;
            }
            out.insert(path, entry_oid);
        }
    }
    Some(())
}

fn read_object(common: &Path, packs: &mut [PackIndex], oid: &Oid) -> Option<Vec<u8>> {
    if let Some(v) = read_loose(common, oid) {
        return Some(v);
    }
    for i in 0..packs.len() {
        if let Some(offset) = packs[i].find(oid) {
            return read_pack_at(common, packs, i, offset, MAX_DELTA_DEPTH);
        }
    }
    None
}

fn read_loose(common: &Path, oid: &Oid) -> Option<Vec<u8>> {
    let hex = oid_hex(oid);
    let path = common.join("objects").join(&hex[..2]).join(&hex[2..]);
    let file = File::open(path).ok()?;
    let mut raw = Vec::new();
    ZlibDecoder::new(file)
        .take(MAX_OBJECT_BYTES)
        .read_to_end(&mut raw)
        .ok()?;
    let nul = raw.iter().position(|&b| b == 0)?;
    Some(raw[nul + 1..].to_vec())
}

struct PackIndex {
    idx: Vec<u8>,
    pack: File,
}

impl PackIndex {
    fn load_all(dir: &Path) -> Vec<Self> {
        let Ok(rd) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("idx") {
                continue;
            }
            let Ok(pack) = File::open(p.with_extension("pack")) else {
                continue;
            };
            if let Ok(idx) = fs::read(&p) {
                if idx.get(..8) == Some(b"\xfftOc\x00\x00\x00\x02") && idx.len() >= 8 + 256 * 4 {
                    out.push(Self { idx, pack });
                }
            }
        }
        out
    }

    fn u32_at(&self, off: usize) -> Option<u32> {
        let b = self.idx.get(off..off + 4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn find(&self, oid: &Oid) -> Option<u64> {
        let first = oid[0] as usize;
        let lo = if first == 0 {
            0
        } else {
            self.u32_at(8 + (first - 1) * 4)? as usize
        };
        let hi = self.u32_at(8 + first * 4)? as usize;
        let total = self.u32_at(8 + 255 * 4)? as usize;
        let names_off = 8 + 256 * 4;
        let crc_off = names_off + total * 20;
        let off32_off = crc_off + total * 4;
        let off64_off = off32_off + total * 4;

        let (mut left, mut right) = (lo, hi);
        while left < right {
            let mid = left + (right - left) / 2;
            let entry = self
                .idx
                .get(names_off + mid * 20..names_off + (mid + 1) * 20)?;
            match entry.cmp(oid) {
                std::cmp::Ordering::Less => left = mid + 1,
                std::cmp::Ordering::Greater => right = mid,
                std::cmp::Ordering::Equal => {
                    let raw = self.u32_at(off32_off + mid * 4)?;
                    if raw & 0x8000_0000 == 0 {
                        return Some(u64::from(raw));
                    }
                    let i64_idx = (raw & 0x7fff_ffff) as usize;
                    let hi32 = u64::from(self.u32_at(off64_off + i64_idx * 8)?);
                    let lo32 = u64::from(self.u32_at(off64_off + i64_idx * 8 + 4)?);
                    return Some((hi32 << 32) | lo32);
                }
            }
        }
        None
    }
}

fn read_pack_at(
    common: &Path,
    packs: &mut [PackIndex],
    pack_idx: usize,
    offset: u64,
    depth: u8,
) -> Option<Vec<u8>> {
    if depth == 0 {
        return None;
    }
    let f = &mut packs[pack_idx].pack;
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut b = [0u8; 1];
    f.read_exact(&mut b).ok()?;
    let kind = (b[0] >> 4) & 0x07;
    let mut size = u64::from(b[0] & 0x0f);
    let mut shift = 4;
    while b[0] & 0x80 != 0 {
        f.read_exact(&mut b).ok()?;
        size |= u64::from(b[0] & 0x7f) << shift;
        shift += 7;
    }
    if size > MAX_OBJECT_BYTES {
        return None;
    }
    match kind {
        1..=4 => inflate_stream(f, size),
        6 => {
            // OBJ_OFS_DELTA
            f.read_exact(&mut b).ok()?;
            let mut back = u64::from(b[0] & 0x7f);
            while b[0] & 0x80 != 0 {
                f.read_exact(&mut b).ok()?;
                back = ((back + 1) << 7) | u64::from(b[0] & 0x7f);
            }
            let delta = inflate_stream(f, size)?;
            let base_off = offset.checked_sub(back)?;
            let base = read_pack_at(common, packs, pack_idx, base_off, depth - 1)?;
            apply_delta(&base, &delta)
        }
        7 => {
            // OBJ_REF_DELTA
            let mut base_oid = [0u8; 20];
            f.read_exact(&mut base_oid).ok()?;
            let delta = inflate_stream(f, size)?;
            let base = read_object(common, packs, &base_oid)?;
            apply_delta(&base, &delta)
        }
        _ => None,
    }
}

fn inflate_stream(f: &mut File, expected: u64) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(expected as usize);
    ZlibDecoder::new(f)
        .take(MAX_OBJECT_BYTES)
        .read_to_end(&mut out)
        .ok()?;
    Some(out)
}

fn read_varint(data: &[u8], pos: &mut usize) -> Option<usize> {
    let mut val = 0usize;
    let mut shift = 0;
    loop {
        let b = *data.get(*pos)?;
        *pos += 1;
        val |= ((b & 0x7f) as usize) << shift;
        if b & 0x80 == 0 {
            return Some(val);
        }
        shift += 7;
    }
}

fn apply_delta(base: &[u8], delta: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0;
    let src_len = read_varint(delta, &mut pos)?;
    if src_len != base.len() {
        return None;
    }
    let dst_len = read_varint(delta, &mut pos)?;
    if dst_len as u64 > MAX_OBJECT_BYTES {
        return None;
    }
    let mut out = Vec::with_capacity(dst_len);
    while pos < delta.len() {
        let cmd = *delta.get(pos)?;
        pos += 1;
        if cmd & 0x80 != 0 {
            let mut off = 0usize;
            for i in 0..4 {
                if cmd & (1 << i) != 0 {
                    off |= (*delta.get(pos)? as usize) << (i * 8);
                    pos += 1;
                }
            }
            let mut len = 0usize;
            for i in 0..3 {
                if cmd & (0x10 << i) != 0 {
                    len |= (*delta.get(pos)? as usize) << (i * 8);
                    pos += 1;
                }
            }
            if len == 0 {
                len = 0x10000;
            }
            out.extend_from_slice(base.get(off..off + len)?);
        } else if cmd != 0 {
            let len = cmd as usize;
            out.extend_from_slice(delta.get(pos..pos + len)?);
            pos += len;
        } else {
            return None;
        }
    }
    (out.len() == dst_len).then_some(out)
}
