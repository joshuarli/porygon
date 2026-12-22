use super::{Agent,BattleRng,CAP,Choice,Cost,Fnv1a,PlayerView,Projection,Result,Screen,SideId,
            State,Stream,Team,TeamGenerator,WORLDS,clock,conditions,elapsed,field,fs,generate,
            generator,hex,interval,map,party,play,points,prior,rng_for};
use crate::{Format,LegalActions,MonView,OwnMoves,PARTY,Request,SpeciesId,compatible,enemy,restrict_replies};
use std::{collections::HashMap,fmt::Write as _,io::{self,Write},path::Path,sync::Mutex};

mod adjudicate;
mod audit;
mod bench;
mod hypotheses;
mod target;

pub(crate) const HELP: &str = "porygon-search random-match reserve
  Check prior and full-game rosters against all earlier Random Battle trials.
porygon-search random-match play STAGE BATCHES BLOCK
  Write a block of full games with both seats and all three players.
  STAGE is smoke (0), calibration or confirmation (0..2), or trial (0..191).
porygon-search random-match verify STAGE BATCHES DIRECTORY
  Replay NNN.tsv files and check paired gains, CPU and coverage in every window.
  Example: porygon-search random-match play smoke 6 0 > 000.tsv
porygon-search random-match replies DIRECTORY
  Rebuild reply menus on the three archived six-batch calibration blocks.
  Write the forecast and the actual action's support after each verified game.
porygon-search random-match support DIRECTORY
  Locate absent switches on the same three archived calibration blocks.
  Example: porygon-search random-match support calibration > support.tsv
porygon-search random-match hypotheses calibration|a|b DIRECTORY
  Compare original, diverse and targeted switch support on retired fitted games.
  Supply all files of the original calibration or trial. Write switch rows to stdout.
  Example: porygon-search random-match hypotheses a trial > a.tsv
porygon-search random-match prior calibration CALIBRATION
porygon-search random-match prior a|b CALIBRATION TRIAL
  Calibrate the full switch prior on the original 768 games, then score one archived panel.
  Example: porygon-search random-match prior a calibration trial > a.tsv
porygon-search random-match adjudicate reserve
  Check all earlier Random Battle rosters and print the Narrow transfer schedule.
porygon-search random-match adjudicate play STAGE BATCHES BLOCK
  Collect one paired block with symmetric process deadlines and retries.
  STAGE is smoke (0), calibration or confirmation (0..2), or trial (0..383).
porygon-search random-match adjudicate verify STAGE BATCHES DIRECTORY
  Verify DIRECTORY/STAGE/NNN.tsv and required earlier stages. Keep failed draws.
  Example: porygon-search random-match adjudicate play smoke 6 0 > smoke/000.tsv";

const WINDOWS: [(&str,u64,usize);13] = [
    ("smoke",956825600,8),
    ("calibration",960102400,128), ("calibration",963379200,128), ("calibration",966656000,128),
    ("confirmation",969932800,128), ("confirmation",973209600,128), ("confirmation",976486400,128),
    ("trial",979763200,2048), ("trial",983040000,2048), ("trial",986316800,2048),
    ("trial",989593600,2048), ("trial",992870400,2048), ("trial",996147200,2048),
];
const HEADER: &str = "draw\tseat\tplayer\tpoints\tdecisions\trefused\ttape\tstates\tchoices";
const BASE: usize = 0;
const VISITS: usize = 1;
const FIT: usize = 2;

struct Pool {
    teams: Vec<Team>,
    members: HashMap<SpeciesId,Vec<(usize,usize)>>,
    candidates:Vec<target::Species>,
}

fn number(s: SpeciesId) -> i16 {
    Format::gen9_random_battle().dex.species(s).num
}

fn bench<'a>(team:&'a Team, seen:&'a [i16], start:usize) -> impl Iterator<Item=&'a crate::PokemonSet> {
    (0..6).map(move |i|&team.sets[(start+i)%6])
        .filter(move |set|!seen.contains(&number(set.species))).take(6-seen.len())
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Donor {
    team:usize,
    start:usize,
}

struct Sampling {
    numbers:Vec<i16>,
    active:usize,
    tickets:Vec<(usize,usize)>,
    visible:[Vec<(usize,usize)>;WORLDS],
    original:[Donor;WORLDS],
}

impl Pool {
    fn tickets(&self, m:&MonView, lead:bool) -> Option<Vec<(usize,usize)>> {
        let tickets=self.members.get(&m.details_species)?.iter().copied()
            .filter(|&(i,j)| (!lead || j==0) && compatible(m,&self.teams[i].sets[j])).collect::<Vec<_>>();
        (!tickets.is_empty()).then_some(tickets)
    }

    fn build(source: &TeamGenerator, n: usize) -> Result<Self> {
        let mut pool = Self { teams:Vec::with_capacity(n), members:HashMap::new(), candidates:Vec::new() };
        for i in 0..n {
            let team = generate(source,prior::BANK+i as u64)?;
            for (j,set) in team.sets.iter().enumerate() {
                pool.members.entry(set.species).or_default().push((i,j));
            }
            pool.teams.push(team);
        }
        pool.candidates=target::catalogue(&pool);
        Ok(pool)
    }

    fn sampling(&self, v:&PlayerView<'_>, rng:&mut BattleRng) -> Option<Sampling> {
        let seen = v.foe_side();
        let active = usize::from(seen.active(0)?.0);
        let lead = v.public.turn==1 && seen.mons.len()==1;
        if seen.team_size!=6 || seen.mons.len()>6 || active>=seen.mons.len() { return None; }
        let mut numbers = Vec::new();
        let mut candidates = Vec::new();
        for m in &seen.mons {
            let id = number(m.details_species);
            if numbers.contains(&id) { return None; }
            numbers.push(id);
            candidates.push(self.tickets(m,lead)?);
        }
        let mut visible:[Vec<(usize,usize)>;WORLDS]=Default::default();
        let original=std::array::from_fn(|i| {
            visible[i]=candidates.iter().map(|tickets|*rng.sample(tickets)).collect();
            Donor {team:visible[i][active].0,start:rng.random(6) as usize}
        });
        Some(Sampling {numbers,active,tickets:candidates.swap_remove(active),visible,original})
    }

    fn worlds(&self, v:&PlayerView<'_>, legal:&LegalActions, rng:&mut BattleRng) -> Option<Vec<State>> {
        let draws=self.sampling(v,rng)?;
        self.project(v,legal,&draws,&draws.original)
    }

    fn project(&self, v:&PlayerView<'_>, legal:&LegalActions, draws:&Sampling,
               donors:&[Donor;WORLDS]) -> Option<Vec<State>> {
        self.complete(v,legal,draws,donors.map(|d|bench(&self.teams[d.team],&draws.numbers,d.start)))
    }

    fn complete<'a,I:IntoIterator<Item=&'a crate::PokemonSet>>(&self,v:&PlayerView<'_>,legal:&LegalActions,
               draws:&Sampling,benches:[I;WORLDS]) -> Option<Vec<State>> {
        let seen=v.foe_side();
        let mut common = State::default();
        let own = &mut common.side_one;
        party(own,v.own)?;
        own.force_switch = matches!(legal.request(),Request::ForceSwitch { .. }) && own.get_active_immutable().hp>0;
        conditions(own,v.my_side());
        field(&mut common,v)?;
        draws.visible.iter().zip(benches).map(|(tickets,hidden)| {
            let mut state = common.clone();
            let foe = &mut state.side_two;
            for (k,&(i,j)) in tickets.iter().enumerate() {
                foe.pokemon.pkmn[k] = enemy(&seen.mons[k],&self.teams[i].sets[j])?;
            }
            let mut k = draws.numbers.len();
            for set in hidden {
                let m = MonView { species:set.species, details_species:set.species, level:set.level,
                    ..MonView::default() };
                foe.pokemon.pkmn[k] = enemy(&m,set)?;
                k += 1;
            }
            if k!=6 { return None; }
            foe.active_index = PARTY[draws.active];
            conditions(foe,seen);
            restrict_replies(foe,seen);
            state.set_conditional_mechanics();
            Some(state)
        }).collect()
    }
}

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
enum Mode { Base, Forced, Locked, Unsupported, Empty, Searched }

#[derive(Debug,Clone,Copy)]
struct Step {
    mode: Mode,
    index: usize,
    iterations: u64,
    cpu: u64,
}

impl Step {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split(':');
        let mode = match parts.next()? {
            "Base" => Mode::Base, "Forced" => Mode::Forced, "Locked" => Mode::Locked,
            "Unsupported" => Mode::Unsupported, "Empty" => Mode::Empty, "Searched" => Mode::Searched,
            _ => return None,
        };
        let index = parts.next()?.parse().ok()?;
        let iterations = parts.next()?.parse().ok()?;
        let cpu = parts.next()?.parse().ok()?;
        parts.next().is_none().then_some(Self { mode,index,iterations,cpu })
    }

    fn valid(self, rule: Rule) -> bool {
        (rule==Rule::Adjudicate || self.cpu<=CAP) && self.iterations.is_multiple_of(100) && self.iterations<=u64::from(u32::MAX)*10 &&
            match self.mode {
                Mode::Searched => self.iterations>0 && self.cpu>0,
                Mode::Empty => true,
                _ => self.iterations==0,
            }
    }
}

struct Trace {
    states: Fnv1a,
    expected: Option<std::vec::IntoIter<Step>>,
    played: Vec<Step>,
}

impl Trace {
    fn new(saved: Option<&str>) -> Result<Self> {
        let expected = match saved {
            None => None,
            Some(row) => Some(row.split('\t').nth(8).ok_or("missing actions")?.split(',')
                .map(Step::parse).collect::<Option<Vec<_>>>().ok_or("invalid actions")?.into_iter()),
        };
        Ok(Self { states:Fnv1a::new(),expected,played:Vec::new() })
    }

    fn actions(&self) -> String {
        let mut out = String::new();
        for s in &self.played {
            if !out.is_empty() { out.push(','); }
            write!(out,"{:?}:{}:{}:{}",s.mode,s.index,s.iterations,s.cpu).unwrap();
        }
        out
    }
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum Rule { Strict, Adjudicate }

struct Player<'a> {
    rule: Rule,
    screen: &'a Screen<Pool>,
    search: Option<&'a Projection>,
    trace: Mutex<Trace>,
}

impl Agent for Player<'_> {
    fn name(&self) -> &str {
        self.search.map_or(self.screen.base.name(),Agent::name)
    }

    fn decide(&self, v: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let start = clock().ok()?;
        let mut trace = self.trace.lock().ok()?;
        let saved = match &mut trace.expected { None => None, Some(it) => Some(it.next()?) };
        let menu = legal.slot(0);
        let choice = |index| menu.get(index).copied().map(Choice::single);
        let index = |action| menu.iter().position(|&a| Choice::single(a)==action);
        let mut step = Step { mode:Mode::Base,index:0,iterations:0,cpu:0 };
        if let Some(engine) = self.search {
            let seed = (u64::from(rng.next_u32())<<32) | u64::from(rng.next_u32());
            let mut local = rng_for(seed,Stream::Teams);
            step.mode = if menu.len()==1 {
                Mode::Forced
            } else if legal.request()==Request::Move && !matches!(v.own.active[0]?.moves,OwnMoves::Moves(_)) {
                Mode::Locked
            } else if let Some(worlds) = self.screen.bank.worlds(v,legal,&mut local) {
                for state in &worlds {
                    trace.states.write(state.serialize().as_bytes());
                    trace.states.write(b"\n");
                }
                if let Some(row) = saved {
                    if !matches!(row.mode,Mode::Empty | Mode::Searched) { return None; }
                    step = row;
                    row.mode
                } else {
                    let ranked = engine.rank_from(v,legal,&mut local,
                        |r| step.iterations+=u64::from(r.iteration_count),None,|_,i| worlds.get(i).cloned());
                    if let Some(best) = ranked.as_ref().and_then(|s|s.iter().max_by(|a,b|a.1.total_cmp(&b.1))) {
                        step.index = index(map(best.0,legal)?)?;
                        Mode::Searched
                    } else { Mode::Empty }
                }
            } else { Mode::Unsupported };
            if !matches!(step.mode,Mode::Forced | Mode::Searched) {
                step.index = index(self.screen.base.decide(v,legal,&mut rng_for(seed,super::stream(v.me)))?)?;
            }
        } else {
            step.index = index(self.screen.base.decide(v,legal,rng)?)?;
        }
        let selected = choice(step.index)?;
        step.cpu = match saved { Some(row) => row.cpu, None => elapsed(start).ok()? };
        if !step.valid(self.rule) {
            eprintln!("invalid decision {step:?}");
            return None;
        }
        trace.played.push(step);
        Some(selected)
    }
}

#[derive(Default,Debug)]
struct Meter {
    cpu: u128,
    peak: u64,
    iterations: u64,
    forced: usize,
    locked: usize,
    unsupported: usize,
    empty: usize,
    searched: usize,
}

impl Meter {
    fn record(&mut self, trace: &Trace) {
        for s in &trace.played {
            self.cpu += u128::from(s.cpu);
            self.peak = self.peak.max(s.cpu);
            self.iterations += s.iterations;
            match s.mode {
                Mode::Base => (),
                Mode::Forced => self.forced+=1,
                Mode::Locked => self.locked+=1,
                Mode::Unsupported => self.unsupported+=1,
                Mode::Empty => self.empty+=1,
                Mode::Searched => self.searched+=1,
            }
        }
    }

    fn covered(&self) -> bool {
        self.searched>0 && self.searched>=9*(self.locked+self.unsupported+self.empty)
    }
}

#[derive(Default,Clone)]
struct Endpoint {
    scores: [usize;3],
    hist: [[usize;9];2],
}

impl Endpoint {
    fn add(&mut self, pair: [usize;3]) {
        for i in 0..3 { self.scores[i]+=pair[i]; }
        for i in [BASE,VISITS] { self.hist[i][4+pair[FIT]-pair[i]]+=1; }
    }
}

#[derive(Default)]
struct Summary {
    cost: Cost,
    terminal: Endpoint,
    meters: [Meter;3],
}

impl Summary {

    fn report(&self, name: &str, first: u64, n: usize, stage: &str) -> bool {
        let a = self.meters[VISITS].cpu;
        let b = self.meters[FIT].cpu;
        let matched = a>0 && a.abs_diff(b)*20<=a;
        let covered = self.meters[VISITS..].iter().all(Meter::covered);
        println!("{name} start={first} pairs={n} matched={matched} covered={covered} {:?}",self.cost);
        for (i,m) in self.meters.iter().enumerate() {
            println!("player={i} points={} {m:?}",self.terminal.scores[i]);
        }
        let mut passed = true;
        if stage=="trial" {
            for i in [BASE,VISITS] {
                let gain = (self.terminal.scores[FIT] as f64-self.terminal.scores[i] as f64)/(4*n) as f64;
                let hist = &self.terminal.hist[i];
                let lower = interval::lower_at(hist,1200.);
                println!("fit vs player={i} gain={gain:.8} lower={lower:.8} hist={hist:?}");
                passed &= lower>0.;
            }
        }
        stage=="smoke" || (matched && (stage!="trial" || (passed && covered)))
    }
}

#[derive(Clone,Copy)]
struct Block {
    window: usize,
    start: u64,
    pairs: usize,
}

fn order(draw:u64, me:SideId) -> [usize;3] {
    if draw.is_multiple_of(2)==(me==SideId::P1) { [BASE,VISITS,FIT] } else { [BASE,FIT,VISITS] }
}

fn blocks(stage: &str) -> impl Iterator<Item=Block>+'_ {
    schedule(&WINDOWS,stage)
}

fn schedule<'s>(windows: &'s [(&str,u64,usize)], stage: &'s str) -> impl Iterator<Item=Block>+'s {
    windows.iter().copied().enumerate().filter(move |(_,w)|w.0==stage).flat_map(|(window,(_,start,n))| {
        let pairs = if n>128 { 64 } else { n };
        (0..n/pairs).map(move |i|Block { window,start:start+(i*pairs) as u64,pairs })
    })
}

impl Screen<Pool> {
    fn full(batches: &str, count: usize) -> Result<Self> {
        crate::pace(batches)?;
        let source = generator()?;
        let bank = Pool::build(&source,count)?;
        Self::with_prior(batches,source,bank)
    }

    fn opponent(&self, window: usize) -> &dyn Agent {
        self.rival(if window==0 { 4 } else { 3+(window-1)%3 })
    }

    fn header(&self, rival: &dyn Agent, b: Block) -> String {
        let mut h = Fnv1a::new();
        h.write(self.label(rival).as_bytes());
        h.write(include_bytes!("matches.rs"));
        h.write(&(self.bank.teams.len() as u64).to_le_bytes());
        format!("gen9randombattle-match-1\t{}\t{}\t{}\t{}\n{HEADER}\n",
                hex(&h.digest()),rival.name(),b.start,b.pairs)
    }

    fn block_games(&self, b: Block, saved: Option<&str>, stats: &mut Summary) -> Result<()> {
        let rival = self.opponent(b.window);
        let header = self.header(rival,b);
        let mut rows = match saved {
            Some(text) => Some(text.strip_prefix(&header).ok_or("changed match identity")?.split_terminator('\n')),
            None => { print!("{header}"); None },
        };
        for draw in b.start..b.start+b.pairs as u64 {
            let teams = [generate(&self.source,2*draw)?,generate(&self.source,2*draw+1)?];
            let mut pair = [0;3];
            for me in SideId::BOTH {
                for id in order(draw,me) {
                    let line = match &mut rows { None => None, Some(it) => Some(it.next().ok_or("short block")?) };
                    let search = [None,Some(&self.visits),Some(&self.fit)][id];
                    let player = Player { rule:Rule::Strict,screen:self,search,trace:Mutex::new(Trace::new(line)?) };
                    let mut players = [rival;2];
                    players[me.index()] = &player;
                    let game = play::verified(&teams,draw,players)
                        .map_err(|e|format!("draw {draw} {me:?} player {id}: {e}"))?;
                    let trace = player.trace.into_inner().map_err(|_|"lost trace")?;
                    let score = points(&game,me);
                    let output = format!("{draw}\t{me:?}\t{id}\t{score}\t{}\t{}\t{}\t{}\t{}",game.decisions,
                        game.refused,hex(&game.digest),hex(&trace.states.digest()),trace.actions());
                    if let Some(text) = line {
                        if text!=output { return Err(format!("mismatch at {draw} {me:?} player {id}")); }
                    } else { println!("{output}"); }
                    stats.cost.add(&game);
                    stats.meters[id].record(&trace);
                    pair[id]+=usize::from(score);
                }
            }
            stats.terminal.add(pair);
        }
        if rows.is_some_and(|mut it|it.next().is_some()) { return Err("trailing games".into()); }
        Ok(())
    }
}

fn reserve(extra: &[(&str,u64,usize)]) -> Result<()> {
    let mut windows = prior::FOLLOW.map(|start|(start,prior::FOLLOW_PAIRS)).to_vec();
    windows.extend(super::WINDOWS.map(|(_,start,n)|(start,n)));
    windows.extend(WINDOWS.map(|(_,start,n)|(start,n)));
    windows.extend(extra.iter().map(|&(_,start,n)|(start,n)));
    prior::through_pilot(&windows)?;
    Ok(())
}

pub(crate) fn run(args: &[String]) -> Result<()> {
    if let [cmd,stage,dir] = args && cmd=="hypotheses" {
        return audit::compare(stage,Path::new(dir));
    }
    if let [cmd,rest @ ..] = args && cmd=="prior" {
        return audit::prior(rest);
    }
    if let [cmd,rest @ ..] = args && cmd=="adjudicate" {
        return adjudicate::run(rest);
    }
    if let [cmd,dir] = args {
        match cmd.as_str() {
            "replies" => return audit::run(Path::new(dir),audit::Analysis::Forecast),
            "support" => return audit::run(Path::new(dir),audit::Analysis::Bench),
            _ => (),
        }
    }
    if matches!(args,[cmd] if cmd=="reserve") {
        return reserve(&[]);
    }
    let [cmd,stage,batches,target] = args else { return Err(HELP.into()); };
    if cmd=="play" {
        let b = blocks(stage).nth(target.parse().map_err(|_|HELP)?).ok_or(HELP)?;
        let screen = Screen::full(batches,prior::COUNT)?;
        screen.block_games(b,None,&mut Summary::default())?;
        return io::stdout().flush().map_err(|e|e.to_string());
    }
    if cmd!="verify" || blocks(stage).next().is_none() { return Err(HELP.into()); }
    let screen = Screen::full(batches,prior::COUNT)?;
    let mut stats = Summary::default();
    let mut passed = true;
    for (id,b) in blocks(stage).enumerate() {
        let path = Path::new(target).join(format!("{id:03}.tsv"));
        let saved = fs::read_to_string(&path).map_err(|e|format!("{}: {e}",path.display()))?;
        screen.block_games(b,Some(&saved),&mut stats)?;
        let (_,start,n) = WINDOWS[b.window];
        if b.start+b.pairs as u64==start+n as u64 {
            passed &= stats.report(screen.opponent(b.window).name(),start,n,stage);
            stats = Summary::default();
        }
    }
    if passed { Ok(()) } else { Err("full Random Battle screen failed".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{Root,opening};

    #[test]
    fn trial_blocks_cover_each_pair_once_and_change_rivals() {
        let all = blocks("trial").collect::<Vec<_>>();
        assert_eq!(all.len(),192);
        for (i,b) in all.iter().enumerate() {
            assert_eq!(b.window,7+i/32);
            assert_eq!(b.start,WINDOWS[b.window].1+64*(i as u64%32));
            assert_eq!(b.pairs,64);
        }
        assert_eq!(blocks("calibration").map(|b|b.pairs).collect::<Vec<_>>(),[128;3]);
        assert_eq!(blocks("confirmation").count(),3);
        assert_eq!(blocks("smoke").count(),1);
        assert_eq!(blocks("unknown").count(),0);
    }

    #[test]
    fn synthetic_bench_and_active_are_independent_of_secrets() {
        let source = generator().unwrap();
        let bank = Pool::build(&source,64).unwrap();
        let own = generate(&source,540672000).unwrap();
        let foe = &bank.teams[0];
        let mut change = foe.clone();
        change.sets.swap(2,4);
        change.sets[0].moves.swap(0,1);
        for me in SideId::BOTH {
            let root = |other,seed| Root::capture(&opening(&own,other,me,seed).unwrap(),me).unwrap();
            let project = |r: &Root| {
                let v = PlayerView::new(me,&r.tracker,&r.overlay);
                bank.worlds(&v,&r.menu,&mut rng_for(39,Stream::Teams))
            };
            let mut first = root(foe,17);
            let states = project(&first).unwrap();
            assert_eq!(states.len(),WORLDS);
            let other = project(&root(&change,29)).unwrap();
            for (a,b) in states.iter().zip(other) {
                assert_eq!(a.serialize(),b.serialize());
                let mut ids = std::collections::HashSet::new();
                for mon in &a.side_two.pokemon.pkmn {
                    assert!(mon.hp>0 && mon.hp==mon.maxhp);
                    assert!(ids.insert(mon.id.to_string()));
                }
                assert_eq!(ids.len(),6);
            }
            first.tracker.sides[me.foe().index()].mons[0].level = 0;
            assert!(project(&first).is_none());
        }
    }

    #[test]
    fn work_and_coverage_include_failed_projections() {
        let mut m = Meter { searched:9,unsupported:1,..Meter::default() };
        assert!(m.covered());
        m.forced+=200;
        m.empty+=1;
        assert!(!m.covered());
        for text in ["Searched:1:0:1000","Empty:0:5:1234","Forced:1:100:0",
                     "Searched:3:100:250000001","Unsupported:0:1:0","Searched:0:100:0"] {
            assert!(!Step::parse(text).unwrap().valid(Rule::Strict));
        }
        assert!(Step::parse("Searched:2:100:250000000").unwrap().valid(Rule::Strict));
        assert!(Step::parse("Base:0:0:1:2").is_none());
        assert!(Step::parse("Bad:0:0:1").is_none());
    }

    #[test]
    fn a_missing_prior_cannot_claim_a_search() {
        let screen = Screen::full("6",0).unwrap();
        let teams = [2*WINDOWS[0].1,2*WINDOWS[0].1+1].map(|k|generate(&screen.source,k).unwrap());
        let root = Root::capture(&opening(&teams[0],&teams[1],SideId::P1,7).unwrap(),SideId::P1).unwrap();
        let view = PlayerView::new(root.me,&root.tracker,&root.overlay);
        let player = Player { rule:Rule::Strict,screen:&screen,search:Some(&screen.fit),trace:Mutex::new(Trace::new(None).unwrap()) };
        let play = || player.decide(&view,&root.menu,&mut rng_for(10,Stream::AgentP1));
        let first = play().unwrap();
        let actions = player.trace.lock().unwrap().actions();
        assert!(actions.starts_with("Unsupported:"));
        *player.trace.lock().unwrap() = Trace::new(Some(&format!("\t\t\t\t\t\t\t\t{actions}"))).unwrap();
        assert_eq!(play(),Some(first));
        assert_eq!(play(),None);
    }
}
