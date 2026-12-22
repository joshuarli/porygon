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

use pikapro::SideId;
use pikapro_rl::policy::Policy;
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

const HUMAN: SideId = SideId::P1;
const FOE: SideId = SideId::P2;
const HUMAN_NAME: &str = "You";
/// An honest agent is refused only while hidden traps and disables come to light.
const MAX_FOE_REFUSALS: u32 = 16;
/// Commands or agent updates waiting at once. One battle needs a handful.
const QUEUE: usize = 32;
/// Battles left behind whose opponent may still be finishing a thought.
const MAX_RETIRED: usize = 4;

/// How the battles of one table are played.
#[derive(Clone, Debug)]
pub struct TableConfig {
    pub format: String,
    pub agent: AgentKind,
    /// The longest the opponent thinks about one choice, if it searches.
    pub budget: Duration,
    pub records: PathBuf,
}

pub struct Table {
    config: TableConfig,
    policy: Arc<dyn Policy>,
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
        let current = start_battle(&config, &policy, &format, &feed, battle, first_seed)?;
        let battles = Battles { current: Some(current), retired: Vec::new() };
        Ok(Self { config, policy, format, feed, battles: Mutex::new(battles) })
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

    /// Leaves battle `leaving` and starts another with fresh teams.
    pub fn new_battle(&self, leaving: &str) -> Result<String, ApiError> {
        let mut battles = self.battles.lock().map_err(|_| unavailable())?;
        if battles.current.as_ref().ok_or_else(unavailable)?.id != leaving {
            return Err(stale_battle());
        }
        let failed = |message: String| ApiError::new(ApiErrorCode::Unavailable, message);
        let seed = MatchSeed::fresh().map_err(|error| failed(error.to_string()))?;
        let battle = fresh_battle_id().map_err(|error| failed(error.to_string()))?;
        let next = start_battle(&self.config, &self.policy, &self.format, &self.feed, battle.clone(), seed)
            .map_err(failed)?;
        battles.retired.retain(|battle| !battle.has_stopped());
        if battles.retired.len() == MAX_RETIRED {
            battles.retired.remove(0);
        }
        if let Some(left) = battles.current.replace(next) {
            left.abandon();
            battles.retired.push(left);
        }
        Ok(battle)
    }

    /// Stops every battle and event stream. A record being written is finished first.
    pub fn close(&self) {
        if let Ok(mut battles) = self.battles.lock() {
            battles.current = None;
            battles.retired.clear();
        }
        self.feed.close();
    }
}

fn start_battle(
    config: &TableConfig,
    policy: &Arc<dyn Policy>,
    format: &FormatInfo,
    feed: &Arc<Feed>,
    battle: String,
    seed: MatchSeed,
) -> Result<Battle, String> {
    let opponent = config.agent.info(config.budget);
    let setup = Setup {
        format: format.id.clone(),
        names: [HUMAN_NAME.into(), opponent.name.clone()],
        seeds: seed.battle_seeds(),
        teams: None,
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
    feed.switch_to(battle.clone());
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
    let referee = thread::Builder::new()
        .name("referee".into())
        .spawn(move || referee.run(format, first, inbox))
        .map_err(|error| error.to_string())?;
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
            self.publish(ServerEvent::BattleFailed { message: "the battle engine stopped unexpectedly".into() });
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
                    let engine_failure = match &answer {
                        Err(error) if error.code == ApiErrorCode::Unavailable => Err(error.message.clone()),
                        _ => Ok(()),
                    };
                    // The player may have disconnected; the choice still stands.
                    let _ = reply.send(answer);
                    engine_failure
                }
                Command::FoeChose(choice) => self.choose_for_foe(&choice),
                Command::FoeStopped(reason) => Err(reason),
                Command::Abandon => return,
            };
            if let Err(message) = played {
                eprintln!("battle {} failed: {message}", self.battle);
                self.publish(ServerEvent::BattleFailed { message });
                return;
            }
            if self.finish() {
                return;
            }
        }
    }

    fn choose(&mut self, request: u32, choice: &str) -> Result<(), ApiError> {
        if request != self.request {
            return Err(ApiError::new(ApiErrorCode::StaleRequest, "that request is no longer open"));
        }
        if self.answered {
            return Err(ApiError::new(ApiErrorCode::AlreadyAnswered, "that request needs no further choice"));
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
                Err(ApiError::new(ApiErrorCode::IllegalChoice, message))
            }
            Err(SubmitError::Malformed) => {
                Err(ApiError::new(ApiErrorCode::BadRequest, SubmitError::Malformed.to_string()))
            }
            Err(SubmitError::Engine(message)) => Err(ApiError::new(ApiErrorCode::Unavailable, message)),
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
