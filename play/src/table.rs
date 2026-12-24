//! The battle being played: one referee thread owns the authoritative session, one agent thread
//! plays the opponent from its own channel, and commands reach both by message.

use std::fs::File;
use std::io;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::sync::mpsc::SyncSender;
use std::sync::mpsc::TrySendError;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use pikapro::Format;
use pikapro::SideId;
use pikapro_rl::policy::Policy;
use pikapro_teams::TeamGenerator;
use porygon::contract::Outcome;

use crate::agents::AgentKind;
use crate::agents::SeatedAgent;
use crate::contract::ApiError;
use crate::contract::ApiErrorCode;
use crate::contract::BattleResult;
use crate::contract::ChoiceCommand;
use crate::contract::FormatInfo;
use crate::contract::OpponentInfo;
use crate::contract::PROTOCOL_VERSION;
use crate::contract::PlayerSlot;
use crate::contract::RecordStatus;
use crate::contract::ServerEvent;
use crate::feed::Feed;
use crate::record::BattleRecord;
use crate::record::Played;
use crate::record::ReplayStatus;
use crate::seeds::MatchSeed;
use crate::session;
use crate::session::Session;
use crate::session::Setup;
use crate::session::Step;
use crate::session::SubmitError;
use crate::teams;

const HUMAN: SideId = SideId::P1;
const FOE: SideId = SideId::P2;
const HUMAN_NAME: &str = "You";
/// An honest agent is refused only while hidden traps and disables come to light.
const MAX_FOE_REFUSALS: u32 = 16;
/// Commands or agent updates waiting at once. One battle needs a handful.
const QUEUE: usize = 32;
/// Battles left behind whose opponent may still be finishing a thought.
const MAX_RETIRED: usize = 4;
/// All the player learns about a failure: the details can name the opponent's private choice.
const BATTLE_FAILED: &str = "the battle stopped unexpectedly; the terminal shows why";

/// How the battles of one table are played.
#[derive(Clone, Debug)]
pub struct TableConfig {
    pub format: String,
    pub agent: AgentKind,
    /// The longest the opponent thinks about one choice, if it searches.
    pub budget: Duration,
    pub records: PathBuf,
    /// The player's packed team, for formats with supplied teams.
    pub team: Option<String>,
}

pub struct Table {
    config: TableConfig,
    policy: Arc<dyn Policy>,
    generator: Option<Arc<TeamGenerator>>,
    format: FormatInfo,
    feed: Arc<Feed>,
    battles: Mutex<Battles>,
}

struct Battles {
    /// Absent once the table is closed.
    current: Option<Battle>,
    retired: Vec<Battle>,
}

/// A battle and the thread that referees it. Dropping it abandons the battle and waits for the
/// thread, which first finishes a record it is writing.
struct Battle {
    id: String,
    commands: SyncSender<Command>,
    referee: Option<JoinHandle<()>>,
}

impl Battle {
    fn abandon(&self) {
        // A battle that already ended no longer listens.
        let _ = self.commands.send(Command::Abandon);
    }

    fn has_stopped(&self) -> bool {
        self.referee.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Battle {
    fn drop(&mut self) {
        self.abandon();
        if let Some(referee) = self.referee.take() {
            // A panic was already reported to the player by the referee itself.
            let _ = referee.join();
        }
    }
}

enum Command {
    Choose { request: u32, choice: String, reply: Sender<Result<(), ApiError>> },
    FoeChose(String),
    FoeStopped(String),
    Abandon,
}

impl Table {
    /// Sets up the table and starts its first battle.
    pub fn open(config: TableConfig, first_seed: MatchSeed) -> Result<Self, String> {
        let format = session::format_info(&config.format)
            .ok_or_else(|| format!("the engine does not play {}", config.format))?;
        let battle = fresh_battle_id().map_err(|error| error.to_string())?;
        let feed = Arc::new(Feed::new(battle.clone()));
        let policy = config.agent.policy(&config.format, config.budget)?;
        let generator = match Format::by_id(&config.format).filter(|format| teams::champions(format).is_some()) {
            Some(format) => Some(Arc::new(teams::rental_generator(&format)?)),
            None => None,
        };
        let current = start_battle(&config, &policy, generator.as_ref(), &format, &feed, battle, first_seed)?;
        let battles = Battles { current: Some(current), retired: Vec::new() };
        Ok(Self { config, policy, generator, format, feed, battles: Mutex::new(battles) })
    }

    pub fn feed(&self) -> &Feed {
        &self.feed
    }

    pub fn choose(&self, command: ChoiceCommand) -> Result<String, ApiError> {
        let (reply, answer) = mpsc::channel();
        {
            let battles = self.battles.lock().map_err(|_| unavailable())?;
            let current = battles.current.as_ref().ok_or_else(unavailable)?;
            if current.id != command.battle {
                return Err(stale_battle());
            }
            let choose = Command::Choose { request: command.request, choice: command.choice, reply };
            current.commands.try_send(choose).map_err(|error| match error {
                TrySendError::Full(_) => ApiError::new(ApiErrorCode::Unavailable, "too many choices at once"),
                TrySendError::Disconnected(_) => battle_over(),
            })?;
        }
        answer.recv().map_err(|_| battle_over())??;
        Ok(command.battle)
    }

    /// Leaves battle `leaving` and starts another with fresh teams. `team`
    /// is the player's team text for this one battle, checked as a
    /// `--team` file is.
    pub fn new_battle(&self, leaving: &str, team: Option<&str>) -> Result<String, ApiError> {
        let player_team = match team {
            Some(text) => {
                let bad = |message: String| ApiError::new(ApiErrorCode::BadRequest, message);
                let format = Format::by_id(&self.config.format)
                    .filter(|format| teams::champions(format).is_some())
                    .ok_or_else(|| bad("importing a team needs a Champions format".into()))?;
                Some(teams::import_validated(&format, text).map_err(bad)?)
            }
            None => None,
        };
        let mut battles = self.battles.lock().map_err(|_| unavailable())?;
        if battles.current.as_ref().ok_or_else(unavailable)?.id != leaving {
            return Err(stale_battle());
        }
        let failed = |message: String| ApiError::new(ApiErrorCode::Unavailable, message);
        let seed = MatchSeed::fresh().map_err(|error| failed(error.to_string()))?;
        let battle = fresh_battle_id().map_err(|error| failed(error.to_string()))?;
        let mut config = self.config.clone();
        if player_team.is_some() {
            config.team = player_team;
        }
        let next = start_battle(&config, &self.policy, self.generator.as_ref(), &self.format, &self.feed, battle.clone(), seed)
            .map_err(failed)?;
        battles.retired.retain(|battle| !battle.has_stopped());
        let oldest = (battles.retired.len() == MAX_RETIRED).then(|| battles.retired.remove(0));
        if let Some(left) = battles.current.replace(next) {
            left.abandon();
            battles.retired.push(left);
        }
        drop(battles);
        drop(oldest);
        Ok(battle)
    }

    /// Stops every battle and event stream. A record being written is finished first.
    pub fn close(&self) {
        let stopped = self
            .battles
            .lock()
            .map(|mut battles| (battles.current.take(), std::mem::take(&mut battles.retired)));
        drop(stopped);
        self.feed.close();
    }
}

fn start_battle(
    config: &TableConfig,
    policy: &Arc<dyn Policy>,
    generator: Option<&Arc<TeamGenerator>>,
    format: &FormatInfo,
    feed: &Arc<Feed>,
    battle: String,
    seed: MatchSeed,
) -> Result<Battle, String> {
    let opponent = config.agent.info(&config.format, config.budget);
    let seeds = seed.battle_seeds();
    let teams = match (generator, Format::by_id(&format.id)) {
        (Some(generator), Some(champions)) if teams::champions(&champions).is_some() => {
            let player = match &config.team {
                Some(team) => team.clone(),
                None => teams::rental_team(generator, &seeds.teams[0])?,
            };
            let foe = teams::rental_team(generator, &seeds.teams[1])?;
            Some([player, foe])
        }
        _ => None,
    };
    let setup = Setup {
        format: format.id.clone(),
        names: [HUMAN_NAME.into(), opponent.name.clone()],
        seeds,
        teams,
    };
    let (session, first) = Session::start(&setup)?;
    let agent = SeatedAgent::try_new(&setup.format, &setup.names[1], Arc::clone(policy), setup.seeds.agent)?;
    let (commands, inbox) = mpsc::sync_channel(QUEUE);
    let (to_agent, agent_lines) = mpsc::sync_channel(QUEUE);
    let agent_commands = commands.clone();
    let agent = thread::Builder::new()
        .name("opponent".into())
        .spawn(move || play_foe(agent, &agent_lines, &agent_commands))
        .map_err(|error| error.to_string())?;
    let referee = Referee {
        battle: battle.clone(),
        started_unix: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs()),
        seed,
        setup,
        opponent,
        records: config.records.clone(),
        feed: Arc::clone(feed),
        session,
        to_agent: Some(to_agent),
        agent: Some(agent),
        request: 0,
        answered: true,
        foe_thinking: false,
        foe_refusals: 0,
    };
    let format = format.clone();
    let (begin, begun) = mpsc::channel();
    let referee = thread::Builder::new()
        .name("referee".into())
        .spawn(move || {
            if begun.recv().is_ok() {
                referee.run(format, first, inbox);
            }
        })
        .map_err(|error| error.to_string())?;
    feed.switch_to(battle.clone());
    begin.send(()).map_err(|error| error.to_string())?;
    Ok(Battle { id: battle, commands, referee: Some(referee) })
}

fn play_foe(mut agent: SeatedAgent, lines: &Receiver<Vec<String>>, commands: &SyncSender<Command>) {
    struct Leaving<'a> {
        commands: &'a SyncSender<Command>,
        reason: String,
    }
    impl Drop for Leaving<'_> {
        fn drop(&mut self) {
            let _ = self.commands.send(Command::FoeStopped(std::mem::take(&mut self.reason)));
        }
    }
    let mut leaving = Leaving { commands, reason: "the opponent stopped unexpectedly".into() };
    for batch in lines {
        match agent.read(&batch) {
            Ok(Some(choice)) => {
                if commands.send(Command::FoeChose(choice)).is_err() {
                    return;
                }
            }
            Ok(None) => {}
            Err(reason) => {
                leaving.reason = format!("the opponent could not choose: {reason}");
                return;
            }
        }
    }
}

/// Why the player's choice was not played.
enum Unplayed {
    Refused(ApiError),
    /// The engine broke. The details are for the terminal only.
    Failed(String),
}

struct Referee {
    battle: String,
    started_unix: u64,
    seed: MatchSeed,
    setup: Setup,
    opponent: OpponentInfo,
    records: PathBuf,
    feed: Arc<Feed>,
    session: Session,
    /// Closing this channel ends the agent's thread.
    to_agent: Option<SyncSender<Vec<String>>>,
    agent: Option<JoinHandle<()>>,
    /// The number of the last request sent to the player.
    request: u32,
    answered: bool,
    foe_thinking: bool,
    foe_refusals: u32,
}

impl Drop for Referee {
    fn drop(&mut self) {
        if thread::panicking() {
            self.publish(ServerEvent::BattleFailed { message: BATTLE_FAILED.into() });
        }
        self.to_agent = None;
        if let Some(agent) = self.agent.take() {
            // An agent that panicked has already sent `FoeStopped`.
            let _ = agent.join();
        }
    }
}

impl Referee {
    fn run(mut self, format: FormatInfo, first: Step, inbox: Receiver<Command>) {
        self.publish(ServerEvent::BattleStarted {
            protocol_version: PROTOCOL_VERSION,
            format,
            player: PlayerSlot::P1,
            opponent: self.opponent.clone(),
        });
        self.deliver(first);
        for command in &inbox {
            let played = match command {
                Command::Choose { request, choice, reply } => {
                    let answer = self.choose(request, &choice);
                    let (answer, engine_failure) = match answer {
                        Err(Unplayed::Refused(error)) => (Err(error), Ok(())),
                        Err(Unplayed::Failed(details)) => {
                            (Err(ApiError::new(ApiErrorCode::Unavailable, BATTLE_FAILED)), Err(details))
                        }
                        Ok(()) => (Ok(()), Ok(())),
                    };
                    // The player may have disconnected; the choice still stands.
                    let _ = reply.send(answer);
                    engine_failure
                }
                Command::FoeChose(choice) => self.choose_for_foe(&choice),
                Command::FoeStopped(reason) => Err(reason),
                Command::Abandon => return,
            };
            if let Err(details) = played {
                eprintln!("battle {} failed: {details}", self.battle);
                self.publish(ServerEvent::BattleFailed { message: BATTLE_FAILED.into() });
                return;
            }
            if self.finish() {
                return;
            }
        }
    }

    fn choose(&mut self, request: u32, choice: &str) -> Result<(), Unplayed> {
        let refused = |code, message: String| Err(Unplayed::Refused(ApiError::new(code, message)));
        if request != self.request {
            return refused(ApiErrorCode::StaleRequest, "that request is no longer open".into());
        }
        if self.answered {
            return refused(ApiErrorCode::AlreadyAnswered, "that request needs no further choice".into());
        }
        match self.session.submit(HUMAN, choice) {
            Ok(step) => {
                self.answered = true;
                self.publish(ServerEvent::ChoiceAccepted { request });
                self.deliver(step);
                Ok(())
            }
            Err(SubmitError::Refused { message, step }) => {
                self.deliver(step);
                refused(ApiErrorCode::IllegalChoice, message)
            }
            Err(SubmitError::Malformed) => {
                refused(ApiErrorCode::BadRequest, SubmitError::Malformed.to_string())
            }
            Err(SubmitError::Engine(details)) => Err(Unplayed::Failed(details)),
        }
    }

    fn choose_for_foe(&mut self, choice: &str) -> Result<(), String> {
        self.foe_thinking = false;
        match self.session.submit(FOE, choice) {
            Ok(step) => {
                self.foe_refusals = 0;
                self.publish(ServerEvent::OpponentThinking { thinking: false });
                self.deliver(step);
                Ok(())
            }
            Err(SubmitError::Refused { step, .. }) if self.foe_refusals < MAX_FOE_REFUSALS => {
                self.foe_refusals += 1;
                self.foe_thinking = true;
                self.deliver(step);
                Ok(())
            }
            Err(error) => Err(format!("the opponent's choice {choice:?} was refused: {error}")),
        }
    }

    fn deliver(&mut self, step: Step) {
        let [human, foe] = step.sides;
        let mut update = Vec::new();
        for line in human.lines {
            if let Some(payload) = line.strip_prefix("|request|") {
                self.publish_update(&mut update);
                self.request += 1;
                self.answered = !self.session.waiting_for(HUMAN);
                self.publish(ServerEvent::Request {
                    request: self.request,
                    needs_choice: !self.answered,
                    payload: payload.to_owned(),
                });
            } else if !line.starts_with("|error|") {
                update.push(line);
            }
        }
        self.publish_update(&mut update);
        if !self.foe_thinking && self.session.waiting_for(FOE) {
            self.foe_thinking = true;
            self.publish(ServerEvent::OpponentThinking { thinking: true });
        }
        if !foe.lines.is_empty() {
            // An agent that stopped has already reported why.
            let _ = self.to_agent.as_ref().map(|agent| agent.send(foe.lines));
        }
    }

    fn publish_update(&self, lines: &mut Vec<String>) {
        if !lines.is_empty() {
            self.publish(ServerEvent::Update { lines: std::mem::take(lines) });
        }
    }

    fn publish(&self, event: ServerEvent) {
        self.feed.publish(&self.battle, event);
    }

    /// Records and announces the result once the battle is over.
    fn finish(&self) -> bool {
        let Some(finished) = self.session.finished() else {
            return false;
        };
        let result = match finished.outcome {
            Outcome::P1 => BattleResult::Victory,
            Outcome::P2 => BattleResult::Defeat,
            Outcome::Draw | Outcome::Aborted => BattleResult::Draw,
        };
        let played = Played {
            battle: &self.battle,
            started_unix: self.started_unix,
            seed: self.seed,
            setup: &self.setup,
            opponent: &self.opponent,
        };
        let record = match BattleRecord::try_new(&played, &finished) {
            Ok(record) => match record.save(&self.records) {
                Ok(path) => {
                    let file = path.display().to_string();
                    match record.replay {
                        ReplayStatus::Verified => RecordStatus::Verified { file },
                        ReplayStatus::Diverged { reason } => {
                            eprintln!("battle {} does not replay: {reason}", self.battle);
                            RecordStatus::Diverged { file }
                        }
                    }
                }
                Err(error) => {
                    RecordStatus::NotSaved { message: format!("{}: {error}", self.records.display()) }
                }
            },
            Err(message) => RecordStatus::NotSaved { message },
        };
        self.publish(ServerEvent::BattleEnded { result, seed: self.seed.0.to_string(), record });
        true
    }
}

/// Unrelated to the match seed, which stays private until the battle ends.
fn fresh_battle_id() -> io::Result<String> {
    let mut bytes = [0; 12];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(porygon::shard::hex(&bytes))
}

fn unavailable() -> ApiError {
    ApiError::new(ApiErrorCode::Unavailable, "the table is closed")
}

fn stale_battle() -> ApiError {
    ApiError::new(ApiErrorCode::StaleBattle, "that battle is no longer being played")
}

fn battle_over() -> ApiError {
    ApiError::new(ApiErrorCode::BattleOver, "the battle is over")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_battle_does_not_show_the_opponents_choice() {
        let config = TableConfig {
            format: "gen9randomdoublesbattle".into(),
            agent: AgentKind::Random,
            budget: Duration::from_millis(1),
            records: PathBuf::from("unused"),
            team: None,
        };
        let table = Table::open(config, MatchSeed(7)).expect("the table opens");
        {
            let battles = table.battles.lock().expect("the lock is free");
            let current = battles.current.as_ref().expect("a battle is running");
            current.commands.send(Command::FoeChose("private\nchoice".into())).expect("the referee listens");
        }
        let mut position = None;
        let message = loop {
            let batch = table.feed().read(position.as_ref(), Duration::from_secs(10));
            assert!(!batch.envelopes.is_empty(), "the battle reports its failure");
            let failed = batch.envelopes.iter().find_map(|envelope| match &envelope.event {
                ServerEvent::BattleFailed { message } => Some(message.clone()),
                _ => None,
            });
            if let Some(message) = failed {
                break message;
            }
            position = Some(batch.position);
        };
        assert_eq!(message, BATTLE_FAILED);
    }
}
