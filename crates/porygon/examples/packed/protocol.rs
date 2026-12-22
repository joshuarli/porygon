use pikapro::{Battle, BattleOptions, Format, Progress, Request, Seed, SideId, Team};
use pikapro_protocol::{Perspective, Renderer, TeamSheet, export_sheet, import_sheet, pack_team, unpack_team};
use pikapro_validate::{SetInfo, check_preset};
use pikapro_view::OwnOverlay;
use porygon::{Outcome, contract::{Decision, Stream, stream_seed}, engine::{MAX_REQUESTS, RecordedBattle,replay_choice}};
use std::{fs::File,io::Read};
use super::Result;

pub(super) const TEAM_LIMIT: usize = 65536;
pub(super) const SCRIPT_LIMIT: usize = 262144;

pub(super) struct Registration {
    pub(super) sheet: TeamSheet,
    pub(super) played: Team,
}

impl Registration {
    fn checked(sheet: TeamSheet, format: &Format) -> Result<Self> {
        if sheet.team.sets.len()!=6 || sheet.extras.len()!=6 {
            return Err("expected exactly six sets".into());
        }
        for extra in &sheet.extras {
            if extra.name.contains(['|',']','\u{2028}','\u{2029}']) || extra.name.chars().any(char::is_control) {
                return Err("invalid protocol character in nickname".into());
            }
            if extra.gigantamax || extra.dynamax_level.is_some() || extra.hp_type.is_some() {
                return Err("unsupported registration fields in Gen 9 OU".into());
            }
        }
        let info = sheet.team.sets.iter().zip(&sheet.extras)
            .map(|(s,x)| SetInfo::new(s,&x.name,x.shiny)).collect::<Vec<_>>();
        let checked = check_preset(format,&sheet.team,&info);
        if !checked.messages.is_empty() {
            return Err(format!("illegal Gen 9 OU team: {}",checked.messages.join("; ")));
        }
        Ok(Self { sheet, played:checked.team })
    }

    pub(super) fn packed(text: &str,format: &Format) -> Result<Self> {
        let line = text.strip_suffix("\r\n").or_else(|| text.strip_suffix('\n')).unwrap_or(text);
        if line.contains(['\n','\r']) { return Err("expected one packed line".into()); }
        let sheet = unpack_team(line,format).map_err(|e| e.to_string())?;
        if pack_team(&sheet,format)!=line { return Err("noncanonical or lossy packed team".into()); }
        let exported = export_sheet(&sheet,format);
        if import_sheet(&exported,format).map_err(|e| e.to_string())?!=sheet {
            return Err("cannot export this packed team losslessly".into());
        }
        Self::checked(sheet,format)
    }
}

pub(super) struct Session {
    battle: Battle,
    view: Renderer,
    log: Vec<String>,
    decisions: Vec<Decision>,
    request: u32,
    next: Option<SideId>,
}

impl Session {
    pub(super) fn start(teams: &[Registration;2],seed: u64) -> Result<Self> {
        let format = Format::gen9_ou();
        let view = Renderer::new(&format,Perspective::Spectator).with_sheets(teams.each_ref().map(|t| &t.sheet),&format);
        let rng = Seed::fast(stream_seed(seed,Stream::Battle));
        let battle = Battle::new(format,teams.each_ref().map(|t| t.played.clone()),BattleOptions::new(rng))
            .map_err(|e| format!("initialization: {e:?}"))?;
        let mut game = Self { battle,log:view.header(),view,decisions:Vec::new(),request:0,next:None };
        game.advance()?;
        Ok(game)
    }

    fn advance(&mut self) -> Result<()> {
        self.log.extend(self.view.log(self.battle.events()));
        self.battle.drain_events().for_each(drop);
        if self.battle.result().is_some() {
            self.next = None;
            return Ok(());
        }
        if self.request>=MAX_REQUESTS { return Err("request cap reached".into()); }
        self.request += 1;
        self.next = SideId::BOTH.into_iter().find(|&side| self.battle.request(side)!=Request::Wait);
        if self.next.is_none() { return Err("no pending request".into()); }
        Ok(())
    }

    pub(super) fn pending(&self) -> Option<(u32,SideId)> {
        self.next.map(|side| (self.request,side))
    }

    pub(super) fn apply(&mut self,script:&str) -> Result<()> {
        self.submit(script,|_,_|{})
    }

    pub(super) fn submit(&mut self, script:&str, mut record:impl FnMut(SideId,pikapro::Choice)) -> Result<()> {
        for line in script.lines() {
            let (request,side) = self.pending().ok_or("trailing commands after battle end")?;
            let prefix = if side==SideId::P1 { ">p1 " } else { ">p2 " };
            let text = line.strip_prefix(prefix).ok_or_else(|| format!("request {request} expected {prefix}command"))?;
            let choice = replay_choice(&self.battle,side,text)?;
            let own = OwnOverlay::from_request(&self.battle.request_data(side));
            if !pikapro::legal::shown_actions(&self.battle,side,&own.revealed()).is_legal(&choice)
                || !self.battle.legal_actions(side).is_legal(&choice) {
                return Err(format!("request {request} illegal choice by {side:?}"));
            }
            let step = self.battle.submit(side,choice).map_err(|e| format!("request {request} {side:?}: {e:?}"))?;
            self.decisions.push(Decision { request,side,choice:text.into() });
            record(side,choice);
            match step {
                Progress::Waiting => self.next = Some(side.foe()),
                Progress::Resolved => self.advance()?,
            }
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<(RecordedBattle,String)> {
        let result = self.battle.result().ok_or("incomplete command stream")?;
        let outcome = match result.winner {
            Some(SideId::P1) => Outcome::P1,
            Some(SideId::P2) => Outcome::P2,
            None => Outcome::Draw,
        };
        let game = RecordedBattle { decisions:self.decisions, outcome, turns:result.turns, winner:result.winner, reason:result.reason };
        Ok((game,self.log.join("\n")+"\n"))
    }
}

pub(super) fn replay(teams: &[Registration;2],seed: u64,script: &str) -> Result<(RecordedBattle,String)> {
    let mut game = Session::start(teams,seed)?;
    game.apply(script)?;
    game.finish()
}

pub(super) fn read(path: impl AsRef<std::path::Path>,limit: usize) -> Result<String> {
    let mut text = String::new();
    let path = path.as_ref();
    File::open(path).and_then(|f| f.take(limit as u64+1).read_to_string(&mut text))
        .map_err(|e| format!("{path:?}: {e}"))?;
    if text.len()>limit { return Err(format!("{path:?} exceeds {limit} bytes")); }
    Ok(text)
}
