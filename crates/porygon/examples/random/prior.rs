use pikapro::{Battle, BattleOptions, Format, Request, SideId, Team};
use pikapro_protocol::{Perspective, Renderer};
use pikapro_teams::{Mode, TeamGenerator, random_battle::gen5_seed};
use pikapro_view::{OwnOverlay, PublicTracker};
use porygon::contract::splitmix64;
use std::collections::{HashMap, HashSet};

pub(super) const BANK: u64 = 514457600;
pub(super) const COUNT: usize = 131072;
pub(super) type Result<T> = std::result::Result<T, String>;

pub(super) fn generator() -> Result<TeamGenerator> {
    TeamGenerator::new(&Format::gen9_random_battle(), Mode::Sets).map_err(|e| e.to_string())
}

pub(super) fn generate(source: &TeamGenerator, key: u64) -> Result<Team> {
    let team = source.team(splitmix64(key)).map_err(|e| format!("team {key}: {e}"))?;
    if team.sets.len() != 6 { return Err(format!("short random team {key}")); }
    Ok(team)
}

fn species(team: &Team, index: usize) -> i16 {
    Format::gen9_random_battle().dex.species(team.sets[index].species).num
}

pub(super) fn roster(team: &Team) -> [i16;6] {
    let mut numbers = std::array::from_fn(|i| species(team, i));
    numbers.sort_unstable();
    numbers
}

pub(super) fn opening(own: &Team, foe: &Team, me: SideId, chance: u64) -> Result<Battle> {
    let teams = SideId::BOTH.map(|seat| if seat == me { own.clone() } else { foe.clone() });
    Battle::new(Format::gen9_random_battle(), teams, BattleOptions::new(gen5_seed(chance)))
        .map_err(|e| format!("random battle: {e}"))
}

#[derive(Debug,PartialEq,Eq)]
pub(super) struct Opening {
    me: SideId,
    visible: i16,
    lines: Vec<String>,
    request: OwnOverlay,
}

impl Opening {
    pub(super) fn same_lead(&self, other: &Self) -> bool {
        self.me == other.me && self.visible == other.visible
    }

    pub(super) fn observe(battle: &Battle, me: SideId) -> Result<Self> {
        if battle.format().id != "gen9randombattle" || battle.turn() != 1 || battle.request(me) != Request::Move {
            return Err("expected a first Random Battle move request".into());
        }
        let mut tracker = PublicTracker::for_format(battle.format());
        for event in battle.events() { tracker.apply(event); }
        let side = &tracker.sides[me.foe().index()];
        if side.team_size != 6 || side.mons.len() != 1 {
            return Err("expected one visible lead without preview".into());
        }
        let (_,lead) = side.active(0).ok_or("no visible lead")?;
        let visible = battle.format().dex.species(lead.details_species).num;
        let lines = Renderer::new(battle.format(), Perspective::Player(me)).log(battle.events());
        let request = OwnOverlay::from_request(&battle.request_data(me));
        Ok(Self { me, visible, lines, request })
    }
}

pub(super) struct Bank {
    teams: Vec<Team>,
    leads: HashMap<i16,Vec<usize>>,
}

pub(super) struct Proposals<'a> {
    pub(super) number: Vec<&'a Team>,
    pub(super) matched: Vec<&'a Team>,
}

impl Bank {
    pub(super) fn build(source: &TeamGenerator, count: usize, seen: &mut HashSet<[i16;6]>) -> Result<Self> {
        let mut teams = Vec::with_capacity(count);
        let mut leads = HashMap::<_,Vec<_>>::new();
        let dex = Format::gen9_random_battle().dex;
        for i in 0..count {
            let team = generate(source, BANK+i as u64)?;
            if !seen.insert(roster(&team)) { return Err(format!("repeated prior roster {i}")); }
            let lead = species(&team, 0);
            leads.entry(lead).or_default().push(i);
            if dex.ability(team.sets[0].ability).name == "Illusion" && species(&team, 5) != lead {
                leads.entry(species(&team, 5)).or_default().push(i);
            }
            teams.push(team);
        }
        Ok(Self { teams, leads })
    }

    pub(super) fn condition(&self, own: &Team, observed: &Opening) -> Result<Proposals<'_>> {
        let mut result = Proposals { number: Vec::new(), matched: Vec::new() };
        for &i in self.leads.get(&observed.visible).into_iter().flatten() {
            let team = &self.teams[i];
            result.number.push(team);
            let chance = splitmix64(i as u64 ^ 0x69a1d63be27e041f);
            let battle = opening(own, team, observed.me, chance)?;
            if Opening::observe(&battle, observed.me)? == *observed {
                result.matched.push(team);
            }
        }
        Ok(result)
    }
}
