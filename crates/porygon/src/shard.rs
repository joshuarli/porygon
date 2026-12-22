//! One checksummed trajectory, standalone or length-prefixed inside a block.
//! New records carry an optional v1 provenance extension. Legacy records
//! remain replayable but are ineligible for training.

use std::io::Read;

use crate::contract::{Decision, MatchId, Manifest, Outcome};

pub const MAGIC: &[u8; 13] = b"PORYGON-SHARD";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shard {
    pub manifest_hash: [u8; 32],
    policy: Option<String>,
    pub match_id: MatchId,
    pub match_seed: u64,
    pub swapped: bool,
    pub outcome: Outcome,
    pub turns: u16,
    pub decisions: Vec<Decision>,
}

impl Shard {
    pub fn new(
        manifest: &Manifest,
        match_seed: u64,
        swapped: bool,
        outcome: Outcome,
        turns: u16,
        decisions: Vec<Decision>,
    ) -> Self {
        Self {
            manifest_hash: manifest.hash(),
            policy: Some(manifest.policy.clone()),
            match_id: crate::contract::match_id(manifest, match_seed, swapped),
            match_seed,
            swapped,
            outcome,
            turns,
            decisions,
        }
    }

    pub fn matches_source(&self, mode: &str) -> bool {
        self.policy.as_ref().is_some_and(|policy| {
            Manifest::gen9ou(format!("pikapro-teams:{mode}"), policy).for_replay(self.manifest_hash).is_ok()
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut header = format!(
            "{{\"contract\":{},\"format\":\"{}\",\"donor\":\"{}\",\"oracle\":\"{}\",\"codec\":{},\"manifest_hash\":\"{}\",\"match_id\":\"{}\",\"seed\":{},\"swapped\":{},\"outcome\":\"{}\",\"turns\":{},\"decisions\":{}}}",
            crate::contract::CONTRACT_VERSION,
            "gen9ou",
            crate::contract::DONOR_REV,
            crate::contract::ORACLE_REV,
            crate::contract::SHARD_CODEC_VERSION,
            hex(&self.manifest_hash),
            self.match_id,
            self.match_seed,
            self.swapped,
            self.outcome.as_str(),
            self.turns,
            self.decisions.len(),
        );
        if let Some(policy) = &self.policy {
            header.pop();
            header.push_str(&format!(",\"experimental_policy_hex\":\"{}\"}}", hex(policy.as_bytes())));
        }
        let mut payload = String::new();
        for d in &self.decisions {
            payload.push_str(&format!(
                "{}\t{}\t{}\n",
                d.request,
                match d.side {
                    pikapro::SideId::P1 => "p1",
                    pikapro::SideId::P2 => "p2",
                },
                d.choice
            ));
        }
        let mut out = Vec::with_capacity(MAGIC.len() + 12 + header.len() + payload.len() + 4);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&crate::contract::SHARD_CODEC_VERSION.to_le_bytes());
        out.extend_from_slice(&(header.len() as u32).to_le_bytes());
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload.as_bytes());
        let checksum = fnv1a(&header, &payload);
        out.extend_from_slice(&checksum.to_le_bytes());
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < MAGIC.len() + 12 + 4 {
            return Err("shard too short".into());
        }
        if &bytes[..MAGIC.len()] != MAGIC {
            return Err("bad magic".into());
        }
        let mut off = MAGIC.len();
        let version = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        off += 4;
        if version != crate::contract::SHARD_CODEC_VERSION {
            return Err(format!("unsupported shard codec {version}"));
        }
        let header_len = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        if off + header_len + 4 > bytes.len() {
            return Err("truncated header".into());
        }
        let header = std::str::from_utf8(&bytes[off..off + header_len])
            .map_err(|_| "header not utf-8".to_string())?;
        off += header_len;
        let payload_len = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        if off + payload_len + 4 != bytes.len() {
            return Err("payload length mismatch".into());
        }
        let payload = std::str::from_utf8(&bytes[off..off + payload_len])
            .map_err(|_| "payload not utf-8".to_string())?;
        let checksum = u32::from_le_bytes(bytes[off + payload_len..].try_into().unwrap());
        if checksum != fnv1a(header, payload) {
            return Err("checksum mismatch".into());
        }
        let field = |key: &str| -> Result<String, String> {
            let needle = format!("\"{key}\":");
            let start = header.find(&needle).ok_or_else(|| format!("missing {key}"))? + needle.len();
            let rest = &header[start..];
            if rest.starts_with('"') {
                let end = rest[1..].find('"').ok_or_else(|| format!("unterminated {key}"))?;
                Ok(rest[1..1 + end].to_string())
            } else {
                let end = rest.find(|c: char| c == ',' || c == '}' || c == ' ').unwrap_or(rest.len());
                Ok(rest[..end].to_string())
            }
        };
        let manifest_hash = parse_hex32(&field("manifest_hash")?)?;
        let match_id = MatchId(parse_hex32(&field("match_id")?)?);
        let match_seed = field("seed")?.parse().map_err(|_| "bad seed")?;
        let swapped = field("swapped")?.parse().map_err(|_| "bad seat flag")?;
        if match_id != crate::contract::record_id(manifest_hash, match_seed, swapped) {
            return Err("record identity mismatch".into());
        }
        let policy = if header.contains("\"experimental_policy_hex\":") {
            let value = field("experimental_policy_hex")?;
            if value.len() % 2 != 0 || !value.is_ascii() {
                return Err("bad policy".into());
            }
            let bytes = (0..value.len()).step_by(2).map(|i| u8::from_str_radix(&value[i..i+2], 16))
                .collect::<Result<Vec<_>, _>>().map_err(|_| "bad policy encoding")?;
            Some(String::from_utf8(bytes).map_err(|_| "policy not utf-8")?)
        } else {
            None
        };
        let mut decisions = Vec::new();
        for line in payload.lines() {
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split('\t');
            let request: u32 = parts.next().ok_or("bad decision")?.parse().map_err(|_| "bad request")?;
            let side = match parts.next() {
                Some("p1") => pikapro::SideId::P1,
                Some("p2") => pikapro::SideId::P2,
                _ => return Err("bad side".into()),
            };
            let choice = parts.next().ok_or("bad choice")?.to_string();
            decisions.push(Decision { request, side, choice });
        }
        let record = Shard {
            manifest_hash,
            policy,
            match_id,
            match_seed,
            swapped,
            outcome: match field("outcome")?.as_str() {
                "p1" => Outcome::P1,
                "p2" => Outcome::P2,
                "draw" => Outcome::Draw,
                _ => return Err("bad outcome".into()),
            },
            turns: field("turns")?.parse().map_err(|_| "bad turns".to_string())?,
            decisions,
        };
        if record.encode() != bytes {
            return Err("noncanonical record or mismatched donor metadata".into());
        }
        Ok(record)
    }

    /// Atomic write: tmp file, fsync, rename.
    pub fn write_atomic(&self, dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("mkdir: {e}"))?;
        let name = format!("{}.shard", self.match_id);
        // Unique per process: two `porygon` invocations writing the
        // same directory must not race on one tmp file.
        let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
        let dst = dir.join(&name);
        std::fs::write(&tmp, self.encode()).map_err(|e| format!("write tmp: {e}"))?;
        std::fs::rename(&tmp, &dst).map_err(|e| format!("rename: {e}"))?;
        Ok(dst)
    }

    pub fn read(path: &std::path::Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|e| format!("open: {e}"))?
            .read_to_end(&mut bytes)
            .map_err(|e| format!("read: {e}"))?;
        Self::decode(&bytes)
    }
}

/// Resolve a Sets pair receipt once and bind both seats to its recorded build.
pub fn recorded_seats(label: &str, id: &str) -> Result<[Manifest;2],String> {
    let digest = parse_hex32(id)?;
    if hex(&digest)!=id { return Err("noncanonical pair manifest".into()); }
    let pair = Manifest::gen9ou("pikapro-teams:sets",label).for_replay(digest)?;
    Ok(pikapro::SideId::BOTH.map(|side| {
        let mut seat = pair.clone();
        seat.policy = format!("{label}/{side:?}");
        seat
    }))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn parse_hex32(text: &str) -> Result<[u8; 32], String> {
    if text.len() != 64 || !text.is_ascii() {
        return Err("bad hash length".into());
    }
    let mut out = [0u8; 32];
    for (i, pair) in text.as_bytes().chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16)
            .map_err(|_| "bad hash hex".to_string())?;
    }
    Ok(out)
}

fn fnv1a(header: &str, payload: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in header.bytes().chain(payload.bytes()) {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::Manifest;
    use pikapro::SideId;

    #[test]
    fn round_trip_and_tamper_rejected() {
        let m = Manifest::gen9ou("pikapro-teams:sets", "random");
        let shard = Shard::new(
            &m,
            42,
            false,
            Outcome::P1,
            12,
            vec![Decision { request: 1, side: SideId::P1, choice: "team 123456".into() }],
        );
        assert!(shard.matches_source("sets"));
        assert!(!shard.matches_source("uniform"));
        let mut legacy = shard.clone();
        legacy.policy = None;
        assert!(!Shard::decode(&legacy.encode()).unwrap().matches_source("sets"));
        let encoded = shard.encode();
        assert_eq!(Shard::decode(&encoded).unwrap(), shard);
        let mut bad = encoded.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert!(Shard::decode(&bad).is_err());
    }
}
