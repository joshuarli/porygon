use super::{BattleRng, LegalActions, Manifest, PlayerView, Projection, Result, SideId, TEACHER,
    TEST, TRAIN, Teams, fit, hex, interrupt};
use crate::{Pokemon, Side, State, Status, Vol, intervention::{dot, estimate, lower_at, solve}};
use pikapro::Seed;
use poke_engine::{choices::MoveCategory, engine::{damage_calc::type_effectiveness_modifier,
    evaluate::evaluate, items::Items}};
use porygon::{Outcome, contract::splitmix64};
use std::{fs, io::Write, path::Path};

pub(super) fn corpus() -> Result<Manifest> {
    let teacher = "visits-selfplay-727d9116ddc65c453e3e60fc8a0e7912dbdb1a36cd433593e2c80296937ddcfb";
    let id = porygon::shard::parse_hex32("c49edde1f98a91223392681a1fda24dc671d64da10091e9a8bf5addb24f79118")?;
    Ok(Manifest::gen9ou("pikapro-teams:sets",teacher).for_replay(id)?)
}

const WIDTH: usize = 32;
type Row = [f64; WIDTH];
const ENDGAME: [usize;16] = [1,2,3,4,5,8,9,11,12,13,14,15,16,17,18,23];
const EXPANDED: usize = WIDTH + ENDGAME.len();

pub(super) struct Position {
    seat: SideId,
    row: [f64;EXPANDED],
}

pub(super) fn project(engine: &Projection, v: &PlayerView<'_>, legal: &LegalActions,
                      seed: u64, call: usize) -> Option<Position> {
    let key = splitmix64(seed ^ 0xc58d6725c290faa2 ^ (call as u64).rotate_left(32));
    let mut rng = BattleRng::new(Seed::fast(key));
    let state = engine.sample(v, legal, &mut rng, &mut [0; 6], 0)?;
    Some(Position { seat: v.me, row: expanded(&state) })
}

fn stage(n: i8) -> f64 {
    let scale = 1. + f64::from(n.unsigned_abs()) * 0.5;
    if n < 0 { 1. / scale } else { scale }
}

fn speed(p: &Pokemon) -> f64 {
    f64::from(p.speed) * (if p.item == Items::CHOICESCARF { 1.5 } else { 1. })
        * (if p.status == Status::PARALYZE { 0.5 } else { 1. })
}

fn coverage(p: &Pokemon, foe: &Pokemon) -> [f64;2] {
    let mut potential = [0.0f64; 2];
    for action in &p.moves {
        if action.pp <= 0 { continue; }
        let m = &action.choice;
        let (offense, defense, boost) = match m.category {
            MoveCategory::Physical => (p.attack,foe.defense,Items::CHOICEBAND),
            MoveCategory::Special => (p.special_attack,foe.special_defense,Items::CHOICESPECS),
            _ => continue,
        };
        let stab = if p.types.0 == m.move_type || p.types.1 == m.move_type {
            if p.terastallized && p.tera_type == m.move_type { 2. } else { 1.5 }
        } else if p.terastallized && p.tera_type == m.move_type { 1.5 } else { 1. };
        let item = if p.item == boost { 1.5 } else if p.item == Items::LIFEORB { 1.3 } else { 1. };
        let power = 0.84 * f64::from(m.base_power) * f64::from(offense) / f64::from(defense.max(1));
        let effect = f64::from(type_effectiveness_modifier(&m.move_type, foe));
        let hit = ((power+2.) * stab * item * effect / f64::from(foe.hp.max(1))).min(1.);
        potential[0] = potential[0].max(hit);
        if m.priority > 0 || (m.priority == 0 && speed(p) > speed(foe)) {
            potential[1] = potential[1].max(hit);
        }
    }
    potential
}

fn side_features(own: &Side, foe: &Side) -> Row {
    let mut x = [0.0f64; WIDTH];
    let traps = &own.side_conditions;
    let targets = foe.pokemon.pkmn.iter().filter(|p| p.hp > 0).count().max(1) as f64;
    for (i,mon) in own.pokemon.pkmn.iter().enumerate() {
        if mon.terastallized { x[4] = 1.; }
        if mon.hp <= 0 { continue; }
        let fraction = f64::from(mon.hp) / f64::from(mon.maxhp.max(1));
        x[1] += 1.;
        x[2] += fraction;
        x[3] += fraction.sqrt();
        x[5] += speed(mon)/300.;
        x[6] += f64::from(mon.attack.max(mon.special_attack))/300.;
        x[7] += f64::from(mon.hp) * (f64::from(mon.defense)+f64::from(mon.special_defense)) / 150000.;
        x[8] += f64::from(mon.status != Status::NONE);
        x[9] += f64::from(matches!(mon.status,Status::SLEEP | Status::FREEZE));
        x[10] += f64::from(mon.item != Items::NONE);
        let mut average = [0.;2];
        for (j,target) in foe.pokemon.pkmn.iter().enumerate() {
            if target.hp <= 0 { continue; }
            let threat = coverage(mon, target);
            for k in 0..2 { average[k] += threat[k] / targets; }
            if i == own.active_index as usize && j == foe.active_index as usize {
                x[15] = threat[0];
                x[16] = threat[1];
                x[17] = f64::from(speed(mon)*stage(own.speed_boost) > speed(target)*stage(foe.speed_boost));
            }
        }
        for k in 0..2 {
            x[11+k] += average[k];
            x[13+k] = x[13+k].max(average[k]);
        }
        if i == own.active_index as usize {
            x[18] = fraction;
            x[19] = f64::from(own.attack_boost) * f64::from(mon.attack)/300.;
            x[20] = f64::from(own.special_attack_boost) * f64::from(mon.special_attack)/300.;
            x[21] = f64::from(own.defense_boost) + f64::from(own.special_defense_boost);
            x[22] = f64::from(own.speed_boost);
            x[23] = f64::from(own.volatile_statuses.contains(&Vol::SUBSTITUTE));
            x[24] = f64::from(own.volatile_statuses.contains(&Vol::LEECHSEED));
            x[25] = f64::from(own.volatile_statuses.contains(&Vol::MUSTRECHARGE));
            x[26] = 1.;
        }
    }
    x[27] = f64::from(traps.stealth_rock) * x[1];
    x[28] = f64::from(traps.spikes) * x[1];
    x[29] = f64::from(traps.toxic_spikes) * x[1];
    x[30] = f64::from(traps.sticky_web) * x[1];
    x[31] = f64::from(traps.reflect) + f64::from(traps.light_screen) + 2.*f64::from(traps.aurora_veil);
    x
}

pub(crate) fn features(state: &State) -> Row {
    let own = side_features(&state.side_one, &state.side_two);
    let rival = side_features(&state.side_two, &state.side_one);
    let mut x = std::array::from_fn(|i| own[i] - rival[i]);
    x[0] = f64::from(evaluate(state))/100.;
    x
}

pub(crate) fn expanded(state: &State) -> [f64;EXPANDED] {
    let row = features(state);
    let alive = |s: &Side| s.pokemon.pkmn.iter().filter(|m| m.hp>0).count();
    let phase = (12-alive(&state.side_one)-alive(&state.side_two)).min(10) as f64/10.;
    let mut result = [0.;EXPANDED];
    result[..WIDTH].copy_from_slice(&row);
    for (x,i) in result[WIDTH..].iter_mut().zip(ENDGAME) { *x = phase * row[i]; }
    result
}

struct Game {
    seed: u64,
    outcome: Outcome,
    positions: Vec<Position>,
    unavailable: usize,
}

fn read(engine: &Projection, path: &Path, train: bool) -> Result<(Vec<Game>, String)> {
    read_split(path,&corpus()?,if train { TRAIN } else { TEST },fit::Purpose::Value(engine))
}

fn read_split(path: &Path, manifest: &Manifest, seeds: std::ops::Range<u64>, purpose: fit::Purpose<'_>)
        -> Result<(Vec<Game>, String)> {
    let source = Teams::gen9ou_sets()?;
    let mut games = Vec::new();
    let id = fit::read(&source,manifest,path,seeds,purpose,|seed, report| {
        let outcome = report.outcome.ok_or("missing final outcome")?;
        if outcome == Outcome::Aborted || report.positions.is_empty() {
            return Err(format!("unscorable game {seed}").into());
        }
        games.push(Game { seed, outcome, positions: report.positions, unavailable: report.unavailable });
        Ok(())
    })?;
    Ok((games, hex(&id.digest())))
}

fn target(seat: SideId, outcome: Outcome) -> f64 {
    match outcome {
        Outcome::P1 => f64::from(seat == SideId::P1),
        Outcome::P2 => f64::from(seat == SideId::P2),
        Outcome::Draw => 0.5,
        Outcome::Aborted => unreachable!("validated complete game"),
    }
}

fn sigmoid(score: f64) -> f64 { 1. / (1. + (-score).exp()) }

fn logistic<const N: usize>(games: &[Game]) -> Result<[f64; N]> {
    let mut weights = [0.; N];
    let penalty = 2.;
    for _ in 0..10 {
        interrupt::checkpoint();
        let mut gram = [[0.;N];N];
        let mut rhs = weights.map(|w| -penalty*w);
        for game in games {
            let mass = 1. / game.positions.len() as f64;
            for position in &game.positions {
                let x: &[f64;N] = position.row.first_chunk().ok_or("feature dimension")?;
                let value = sigmoid(dot(x, &weights));
                let error = (target(position.seat, game.outcome) - value)*mass;
                let curvature = value*(1.-value)*mass;
                for i in 0..N {
                    rhs[i] += error * x[i];
                    for j in 0..N { gram[i][j] += curvature * x[i] * x[j]; }
                }
            }
        }
        let step = solve(gram, rhs, penalty)?;
        for i in 0..N { weights[i] += step[i]; }
        if step.iter().all(|w| w.abs() < 1e-9) { break; }
    }
    if !weights.iter().all(|w| w.is_finite()) { return Err("non-finite value coefficients".into()); }
    Ok(weights)
}

fn loss(game: &Game, slope: f64, weights: &Row) -> [f64;3] {
    let mut errors = [0.;3];
    for p in &game.positions {
        let y = target(p.seat, game.outcome);
        for (sum, x) in errors.iter_mut().zip([1.25*p.row[0], slope*p.row[0], dot(weights,p.row.first_chunk().unwrap())]) {
            *sum += (sigmoid(x)-y).powi(2);
        }
    }
    errors.map(|x| x / game.positions.len() as f64)
}

fn report(summary: &mut fs::File, scores: &[[f64;3]], bounds: bool) -> Result<()> {
    let [raw,calibrated,value]: [f64;3] = std::array::from_fn(|i| {
        scores.iter().map(|row| row[i]).sum::<f64>() / scores.len() as f64
    });
    writeln!(summary, "donor={raw:.8} calibrated={calibrated:.8} value={value:.8}")?;
    if bounds {
        let mut pass = true;
        for (i,label) in ["donor","calibrated"].into_iter().enumerate() {
            let delta = scores.iter().map(|x| x[i]-x[2]).collect::<Vec<_>>();
            let (gain,se) = estimate(&delta);
            let lower = lower_at(&delta, 40.);
            pass &= lower > 0.;
            writeln!(summary, "vs {label} gain={gain:.8} se={se:.8} lower={lower:.8}")?;
        }
        writeln!(summary, "passed={pass}")?;
    }
    Ok(())
}

fn compare(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    fit::distinct(&Teams::gen9ou_sets()?)?;
    let engine = Projection::new(TEACHER)?;
    let (fitting, corpus) = read(&engine, train, true)?;
    let [slope] = logistic(&fitting)?;
    let weights = logistic::<WIDTH>(&fitting)?;
    let mut model = fs::File::create_new(dir.join("value.txt"))?;
    writeln!(model, "visits-value-1 {corpus} {slope}")?;
    for w in weights { writeln!(model, "{w}")?; }
    let mut summary = fs::File::create_new(dir.join("comparison.txt"))?;
    let (testing, validation) = read(&engine, test, false)?;
    for (games,name,id) in [(&fitting,"train",corpus),(&testing,"test",validation)] {
        let mut out = fs::File::create_new(dir.join(format!("{name}.tsv")))?;
        writeln!(out, "seed\toutcome\tpositions\tunavailable\tdonor\tcalibrated\tvalue")?;
        let mut scores = Vec::new();
        for game in games {
            let losses = loss(game, slope, &weights);
            scores.push(losses);
            writeln!(out, "{}\t{}\t{}\t{}\t{}\t{}\t{}", game.seed, game.outcome.as_str(),
                game.positions.len(),game.unavailable,losses[0],losses[1],losses[2])?;
        }
        let positions: usize = games.iter().map(|g| g.positions.len()).sum();
        let unavailable: usize = games.iter().map(|g| g.unavailable).sum();
        writeln!(summary, "{name} {id} games={} positions={positions} unavailable={unavailable}", games.len())?;
        report(&mut summary, &scores, name == "test")?;
    }
    Ok(())
}

pub(super) fn run(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    fit::publish(dir, |staging| compare(train, test, staging))
}

#[cfg(porygon_leaf)]
pub(super) fn refit(train: &Path, test: &Path, dir: &Path) -> Result<()> {
    use super::generation;
    let manifest = generation::corpus()?;
    let filter = generation::parent()?;
    let split = |name,path| read_split(path,&manifest,generation::seeds(name)?,fit::Purpose::Generation(Some(&filter)));
    let (training,id) = split("train",train)?;
    let (_,old) = decode(FROZEN)?;
    let base = logistic::<WIDTH>(&training)?;
    let late = logistic::<EXPANDED>(&training)?;
    let mut model = fs::File::create_new(dir.join("model.txt"))?;
    writeln!(model,"reply-value-1 {id}")?;
    for w in base.into_iter().chain(late) { writeln!(model,"{w}")?; }
    let mut summary = fs::File::create_new(dir.join("comparison.txt"))?;
    let mut score = |label:&str, games:&[Game], digest:&str| -> Result<()> {
        let mut out = fs::File::create_new(dir.join(format!("{label}.tsv")))?;
        writeln!(out,"seed\toutcome\tpositions\tunavailable\tdonor\tfrozen\trefit\texpanded")?;
        let mut losses = Vec::with_capacity(games.len());
        let (mut positions,mut unavailable,mut donor) = (0,0,0.);
        for g in games {
            let mut errors = [0.;4];
            for p in &g.positions {
                let x = p.row.first_chunk().unwrap();
                let y = target(p.seat,g.outcome);
                let predictions = [1.25*p.row[0],dot(&old,x),dot(&base,x),dot(&late,&p.row)];
                for (sum,z) in errors.iter_mut().zip(predictions) { *sum += (sigmoid(z)-y).powi(2); }
            }
            let [a,b,c,d] = errors.map(|s| s/g.positions.len() as f64);
            positions+=g.positions.len();
            unavailable+=g.unavailable;
            donor+=a;
            losses.push([b,c,d]);
            writeln!(out,"{}\t{}\t{}\t{}\t{a}\t{b}\t{c}\t{d}",g.seed,g.outcome.as_str(),g.positions.len(),g.unavailable)?;
        }
        writeln!(summary,"{label} {digest} games={} positions={positions} unavailable={unavailable} donor={:.9}",
                 games.len(),donor/games.len() as f64)?;
        if label=="test" { generation::contrasts(&mut summary,&losses,1.)?; }
        Ok(())
    };
    score("train",&training,&id)?;
    drop(training);
    let (validation,test_id) = split("test",test)?;
    score("test",&validation,&test_id)
}

const FROZEN: &str = include_str!("../../evidence/value/value.txt");

fn decode(text: &str) -> Result<(f64, Row)> {
    let mut lines = text.lines();
    let mut header = lines.next().ok_or("missing value header")?.split_whitespace();
    if header.next() != Some("visits-value-1")
        || header.next() != Some("b3371b5ff93180daa3e69f3dfa374de9701ed9bfa84b7a8dc4a8da6ddbd20b28") {
        return Err("unknown value model".into());
    }
    let slope = header.next().ok_or("missing slope")?.parse::<f64>()?;
    let mut weights = [0.;WIDTH];
    for w in &mut weights {
        *w = lines.next().ok_or("missing value coefficient")?.parse::<f64>()?;
    }
    if !slope.is_finite() || weights.iter().any(|w| !w.is_finite())
        || header.next().is_some() || lines.next().is_some() {
        return Err("invalid value parameters".into());
    }
    Ok((slope,weights))
}

pub(crate) enum Forecast {
    Calibrated(f64),
    Learned(Row),
}

impl Forecast {
    pub(crate) fn frozen(learned: bool) -> std::result::Result<Self, String> {
        let (slope,weights) = decode(FROZEN).map_err(|e| e.to_string())?;
        Ok(if learned { Self::Learned(weights) } else { Self::Calibrated(slope) })
    }

    pub(crate) fn logit(&self, state: &State) -> f64 {
        match self {
            Self::Calibrated(slope) => slope * (f64::from(evaluate(state))/100.),
            Self::Learned(weights) => dot(weights, &features(state)),
        }
    }

    pub(crate) fn probability(&self, state: &State) -> f64 {
        sigmoid(self.logit(state))
    }
}

fn external(dir: &Path) -> Result<()> {
    use crate::{continuations, reanalysis::{V10,games}};
    use pikapro::Request;
    let source = Teams::gen9ou_sets()?;
    let engine = Projection::new(TEACHER)?;
    let (slope, weights) = decode(FROZEN)?;
    let mut out = fs::File::create_new(dir.join("v10.tsv"))?;
    writeln!(out, "seed\tseat\toutcome\tpositions\tunavailable\tdonor\tcalibrated\tvalue")?;
    let mut scores = Vec::new();
    let (mut total,mut omitted) = (0,0);
    let tapes = games(&V10, 0..u64::MAX)?;
    for pair in tapes.chunks_exact(2) {
        let mut score = [0.;3];
        for (seat,tape) in pair {
            let seed = tape.match_seed;
            let teams = continuations::matchup(&source, seed)?;
            let mut game = Game { seed, outcome: tape.outcome, positions: Vec::new(), unavailable: 0 };
            continuations::replay(teams, tape, *seat, |request, view, shown, _, played| {
                interrupt::checkpoint();
                if played.is_some() && !view.own.updated && !matches!(shown.request(), Request::TeamPreview { .. }) {
                    if let Some(p) = project(&engine, view, shown, seed, request as usize) {
                        game.positions.push(p);
                    } else { game.unavailable += 1; }
                }
                Ok(())
            })?;
            if game.positions.is_empty() { return Err(format!("unscorable {seed} {seat:?}").into()); }
            let len = game.positions.len();
            total += len;
            omitted += game.unavailable;
            let losses = loss(&game, slope, &weights);
            for i in 0..3 { score[i] += 0.5 * losses[i]; }
            writeln!(out, "{seed}\t{seat:?}\t{}\t{len}\t{}\t{}\t{}\t{}", game.outcome.as_str(),
                game.unavailable,losses[0],losses[1],losses[2])?;
        }
        scores.push(score);
    }
    let mut summary = fs::File::create_new(dir.join("comparison.txt"))?;
    writeln!(summary, "v10 {} pairs={} positions={total} unavailable={omitted}", V10.manifest, scores.len())?;
    report(&mut summary, &scores, true)
}

pub(super) fn transfer(dir: &Path) -> Result<()> {
    fit::publish(dir, external)
}

#[test]
fn frozen_calibration_requires_complete_finite_weights_and_known_source() {
    let (slope, weights) = decode(FROZEN).unwrap();
    assert!((slope - 0.99841136).abs() < 1e-7);
    assert!(weights[0] > 0. && weights[0] < slope);
    for bad in [FROZEN.replace("b3371b5f", "00000000"), FROZEN.replace("0.9984113617717456", "NaN"),
        format!("{FROZEN}0\n"), FROZEN.lines().take(WIDTH).collect::<Vec<_>>().join("\n")] {
        assert!(decode(&bad).is_err());
    }
}

#[test]
fn seat_complements_and_material_reverse_together() {
    for outcome in [Outcome::P1, Outcome::P2, Outcome::Draw] {
        assert_eq!(target(SideId::P1, outcome) + target(SideId::P2, outcome), 1.);
    }
    assert_eq!(target(SideId::P2, Outcome::P2), 1.);
    assert_eq!(target(SideId::P1, Outcome::Draw), 0.5);
    let mut state = State::default();
    state.side_one.pokemon.pkmn[1].hp = 0;
    state.side_one.attack_boost = 2;
    state.side_two.side_conditions.stealth_rock = 1;
    let row = features(&state);
    assert_eq!(row[1], -1.);
    assert!(row[19] > 0.);
    assert_eq!(row[27], -6.);
    std::mem::swap(&mut state.side_one, &mut state.side_two);
    let reverse = features(&state);
    assert!((row[0] + reverse[0]).abs() < 1e-4);
    for i in 1..WIDTH { assert_eq!(row[i], -reverse[i]); }
}

#[test]
fn equal_game_weight_survives_long_and_mirrored_trajectories() {
    let game = |outcome, length| {
        let positions = (0..length).map(|i| {
            let mut row = [0.; EXPANDED];
            row[0] = if i%2 == 0 { 1. } else { -1. };
            Position { seat: SideId::BOTH[i%2], row }
        }).collect();
        Game { seed: 1, outcome, positions, unavailable: 0 }
    };
    let [a] = logistic(&[game(Outcome::P1, 1), game(Outcome::P2, 100)]).unwrap();
    assert!(a.abs() < 1e-12);
    let games = [game(Outcome::P1, 1), game(Outcome::P1, 80), game(Outcome::P2, 2)];
    let weights = logistic::<WIDTH>(&games).unwrap();
    assert!(weights[0] > 0.);
    assert!(weights[1..].iter().all(|w| *w == 0.));
    assert!((2. - 3.*sigmoid(weights[0]) - 2.*weights[0]).abs() < 1e-10);
    let errors = loss(&games[1], 0., &weights);
    assert_eq!(errors[1], 0.25);
    assert!(errors[2] < errors[1]);
    assert!(logistic::<{EXPANDED+1}>(&games).is_err());
}

#[test]
fn late_terms_use_both_parties_and_reverse_with_the_player() {
    let mut state = State::default();
    assert!(expanded(&state)[WIDTH..].iter().all(|x| *x==0.));
    state.side_one.pokemon.pkmn[2].hp = 0;
    state.side_two.pokemon.pkmn[3].hp = 0;
    state.side_two.pokemon.pkmn[4].hp = 0;
    let x = expanded(&state);
    assert_eq!(&x[..WIDTH],features(&state).as_slice());
    assert_eq!(x[WIDTH],0.3);
    std::mem::swap(&mut state.side_one,&mut state.side_two);
    let other = expanded(&state);
    for i in WIDTH..EXPANDED { assert!((x[i]+other[i]).abs()<1e-12); }
}
