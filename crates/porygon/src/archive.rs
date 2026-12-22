//! Experimental sets-only blocks. Each inner record keeps its own checksum.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use crate::contract::{Fnv1a, Manifest, MatchId, match_id};
use crate::shard::Shard;

pub const BLOCK: u64 = 128;
const MAGIC: &[u8] = b"PORYGON-EXPERIMENTAL-LZ4-1";
const MAX_RAW: usize = 32 << 20;

fn digest(bytes: &[u8]) -> [u8; 32] {
    let mut h = Fnv1a::new();
    h.write(bytes);
    h.digest()
}

fn encode(records: &[Shard]) -> Result<Vec<u8>, String> {
    let mut raw = Vec::new();
    for record in records {
        let bytes = record.encode();
        if raw.len() + 4 + bytes.len() > MAX_RAW {
            return Err("block size limit".into());
        }
        raw.extend((bytes.len() as u32).to_le_bytes());
        raw.extend(bytes);
    }
    let mut bytes = MAGIC.to_vec();
    bytes.extend(lz4_flex::block::compress_prepend_size(&raw));
    bytes.extend(digest(&bytes));
    Ok(bytes)
}

fn take_size(bytes: &[u8]) -> Result<usize, String> {
    let word = bytes.first_chunk::<4>().ok_or("missing length")?;
    Ok(u32::from_le_bytes(*word) as usize)
}

fn decode(bytes: &[u8]) -> Result<Vec<Shard>, String> {
    let end = bytes.len().checked_sub(32).ok_or("truncated block")?;
    if digest(&bytes[..end]) != bytes[end..] {
        return Err("block checksum mismatch".into());
    }
    let packed = bytes[..end].strip_prefix(MAGIC).ok_or("unknown block format")?;
    let size = take_size(packed)?;
    if size > MAX_RAW {
        return Err("block exceeds size limit".into());
    }
    let raw = lz4_flex::block::decompress_size_prepended(packed).map_err(|e| e.to_string())?;
    if raw.len() != size || raw.is_empty() {
        return Err("invalid block size".into());
    }
    let mut rest = &raw[..];
    let mut records: Vec<Shard> = Vec::new();
    while !rest.is_empty() {
        if records.len() >= BLOCK as usize {
            return Err("too many records".into());
        }
        let end = 4 + take_size(rest)?;
        let record = Shard::decode(rest.get(4..end).ok_or("truncated record")?)?;
        if record.swapped {
            return Err("invalid experimental record identity".into());
        }
        if let Some(prev) = records.last() {
            if prev.manifest_hash != record.manifest_hash || prev.match_seed.checked_add(1) != Some(record.match_seed) {
                return Err("noncontiguous block".into());
            }
        }
        records.push(record);
        rest = &rest[end..];
    }
    Ok(records)
}

fn read(path: &Path) -> Result<Vec<Shard>, String> {
    let mut bytes = Vec::new();
    File::open(path).and_then(|f| f.take((MAX_RAW * 2) as u64).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() >= MAX_RAW * 2 {
        return Err("oversized file".into());
    }
    decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Commit a complete seed range without replacing an existing result.
pub fn ensure_block(dir: &Path, manifest: &Manifest, first: u64, count: u64,
    generate: impl Fn(u64) -> Result<Shard, String>) -> Result<(), String> {
    if !manifest.current() { return Err("cannot append to a historical runtime".into()); }
    if !(1..=BLOCK).contains(&count) || first.checked_add(count - 1).is_none() {
        return Err("invalid block range".into());
    }
    let id = match_id(manifest, first, false);
    let dst = dir.join(format!("experimental-{id}-{count}.pblock"));
    if dst.try_exists().map_err(|e| e.to_string())? {
        let records = read(&dst)?;
        if records.len() != count as usize || records[0].match_id != id {
            return Err("existing block has wrong range".into());
        }
        return Ok(());
    }
    let records = (0..count).map(|i| generate(first + i)).collect::<Result<Vec<_>, _>>()?;
    if records.iter().enumerate().any(|(i, r)| r.match_seed != first + i as u64
        || r.swapped || r.manifest_hash != manifest.hash() || r.match_id != match_id(manifest, r.match_seed, false)) {
        return Err("generated record identity mismatch".into());
    }
    let bytes = encode(&records)?;
    let tmp = dst.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = File::create_new(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all()).and_then(|_| fs::hard_link(&tmp, &dst));
    if let Err(cleanup) = fs::remove_file(tmp) {
        return Err(format!("publish {dst:?}: {result:?}, cleanup {cleanup}"));
    }
    match result {
        Ok(()) => File::open(dir).and_then(|f| f.sync_all()).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && read(&dst)? == records => Ok(()),
        Err(e) => Err(format!("publish {}: {e}", dst.display())),
    }
}

fn records(path: &Path) -> Result<Vec<Shard>, String> {
    match path.extension().and_then(|s| s.to_str()) {
        Some("pblock") => read(path),
        Some("shard") => Ok(vec![Shard::read(path)?]),
        _ => Ok(Vec::new()),
    }
}

/// Merge by starting seed, rejecting conflicting record fingerprints.
/// A first pass reads the ranges so renames cannot change training order.
pub fn visit(dir: &Path, mut consume: impl FnMut(&Shard, bool) -> Result<(), String>) -> Result<u64, String> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        if let Some(first) = records(&path)?.first() {
            paths.push((first.match_seed, first.match_id, path));
        }
    }
    paths.sort();
    let mut seen = BTreeMap::<MatchId, [u8; 32]>::new();
    for (seed, id, path) in paths {
        let records = records(&path)?;
        if records.first().is_none_or(|r| (r.match_seed, r.match_id) != (seed, id)) {
            return Err(format!("archive changed during merge: {}", path.display()));
        }
        let mut sample = true;
        for record in &records {
            let hash = digest(&record.encode());
            if let Some(old) = seen.insert(record.match_id, hash) {
                if old != hash {
                    return Err(format!("conflicting match {}", record.match_id));
                }
                continue;
            }
            consume(record, sample)?;
            sample = false;
        }
    }
    Ok(seen.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::Outcome;

    #[test]
    fn historical_manifests_only_verify_exact_recordings() {
        let id = crate::shard::parse_hex32("bcbfaf1842f1a53101002fbeb0d46c357d684290a1ce083099a732e07011c77c").unwrap();
        let current = Manifest::gen9ou("pikapro-teams:sets","heuristic-v2");
        assert_eq!(current.clone().for_replay(current.hash()).unwrap(),current);
        let old = current.clone().for_replay(id).unwrap();
        assert_ne!(old,current);
        assert_eq!(old.hash(),id);
        let tape = Shard::new(&old,589824000,false,Outcome::P1,10,vec![]);
        assert!(tape.matches_source("sets"));
        assert!(!tape.matches_source("uniform"));
        assert!(ensure_block(Path::new("."),&old,589824000,1,|_| panic!("must not generate")).is_err());
        assert!(Manifest::gen9ou("pikapro-teams:sets","random").for_replay(id).is_err());
        assert!(current.for_replay([0;32]).is_err());
    }

    #[test]
    fn resume_merge_corruption_and_conflict() {
        let dir = std::env::temp_dir().join(format!("archive-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let m = Manifest::gen9ou("sets", "control");
        let make = |seed| Ok(Shard::new(&m, seed, false, Outcome::P1, 5, vec![]));
        assert!(ensure_block(&dir, &m, 1, 3, |_| Err("interrupted".into())).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        ensure_block(&dir, &m, 1, 3, make).unwrap();
        ensure_block(&dir, &m, 1, 3, |_| panic!("regenerated")).unwrap();
        ensure_block(&dir, &m, 3, 2, make).unwrap();
        let path = |seed, count| dir.join(format!("experimental-{}-{count}.pblock", match_id(&m, seed, false)));
        fs::rename(path(1, 3), dir.join("z.pblock")).unwrap();
        fs::copy(path(3, 2), dir.join("a.pblock")).unwrap();
        let mut order = Vec::new();
        assert_eq!(visit(&dir, |r, _| { order.push(r.match_seed); Ok(()) }).unwrap(), 4);
        assert_eq!(order, [1, 2, 3, 4]);
        let mut bad = make(3).unwrap();
        bad.turns += 1;
        bad.write_atomic(&dir).unwrap();
        assert!(visit(&dir, |_, _| Ok(())).is_err());
        let mut bytes = encode(&[bad]).unwrap();
        bytes[MAGIC.len() + 5] ^= 1;
        assert!(decode(&bytes).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
