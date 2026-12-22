//! Experimental roster and lead decisions from the replayed heuristic opening catalog.
#[path = "arena/interval.rs"]
mod interval;
#[path = "arena/simple.rs"]
mod simple;
#[path = "roster/matrix.rs"]
mod matrix;
#[path = "arena/lead.rs"]
mod lead;
#[path = "roster/trainer.rs"]
mod trainer;

#[path = "roster/catalog.rs"]
mod catalog;

use catalog::{Bank, FINGERPRINT, FIRST, OPTIONS, PAIRS, Result, WEIGHTS, best, check, roster, team};
use pikapro::{BattleRng, Format, Seed, Team, data::Stat};
use pikapro_protocol::details_species;
use porygon::{Teams, contract::{Fnv1a, Stream, stream_seed}, shard::hex};

const HELP: &str = "roster check
  Validate the frozen million-game estimates and check all evaluation rosters for overlap.
roster trial
  Check rosters, score eight teams and all six leads on the first team in both seats.
  Emit one TSV row per draw and paired comparisons to stderr. A failed gate exits nonzero.
  Example: cargo run --release --offline --locked -p porygon --example roster -- trial > scores.tsv
roster leads SLATES.tsv
  Fit the two opening policies from the frozen six-lead interventions.
  Play every available opening in both seats and write scores to stdout.
  Example: roster leads scores.tsv > openings.tsv";

impl Bank {
    fn select(&self, candidates: &[Team]) -> Result<([usize;3],[usize;2])> {
        if candidates.len()!=OPTIONS { return Err("expected eight candidate teams".into()); }
        let dex = Format::gen9_ou().dex;
        let mut rosters = [[0.;OPTIONS];3];
        let mut leads = [[0.;6];2];
        for (i,t) in candidates.iter().enumerate() {
            if t.sets.len()!=6 { return Err("incomplete team".into()); }
            for (j,mon) in t.sets.iter().enumerate() {
                let base = dex.species(mon.species).base_stats;
                rosters[0][i] += Stat::ALL.iter().map(|&s| f64::from(base[s])).sum::<f64>();
                for (k,v) in self.values(mon.species)?.iter().enumerate() {
                    rosters[1+k][i] += v.member;
                    if i==0 { leads[k][j] = v.lead; }
                }
            }
        }
        Ok((rosters.map(best),leads.map(best)))
    }
}

fn main() -> Result<()> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [mode] if mode=="check" || mode=="trial" => {
            let bank = Bank::load(WEIGHTS)?;
            check(&bank)?;
            if mode=="trial" { matrix::run(&bank)?; }
            Ok(())
        }
        [mode,file] if mode=="leads" => {
            let bank = Bank::load(WEIGHTS)?;
            trainer::run(&bank,file)
        }
        [mode] if mode=="--help" || mode=="-h" => { println!("{HELP}"); Ok(()) }
        _ => Err(HELP.into()),
    }
}

#[test]
fn registered_bond_is_scored_as_the_request_displays_it() {
    let source = Teams::gen9ou_sets().unwrap();
    let key = 619315200+9*18;
    let slate = (0..OPTIONS).map(|i| team(&source,key+i as u64).unwrap()).collect::<Vec<_>>();
    let bank = Bank::load(WEIGHTS).unwrap();
    let dex = Format::gen9_ou().dex;
    let bond = dex.species_by_name("Greninja-Bond").unwrap();
    assert!(slate.iter().flat_map(|t| &t.sets).any(|s| s.species==bond));
    assert_eq!(bank.values(bond).unwrap(),bank.values(dex.species_by_name("Greninja").unwrap()).unwrap());
    assert!(bank.select(&slate).is_ok());
}
