//! A plain HTTP client for the service, and a player that uses only what it is sent.

use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::net::SocketAddr;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use pikapro::BattleRng;
use pikapro::Seed;
use pikapro_rl::policy::Policy;
use pikapro_rl::policy::RandomPolicy;
use pikapro_rl::session::ChannelSession;
use pikapro_rl::session::SessionOptions;
use porygon_play::agents::AgentKind;
use porygon_play::contract::ApiError;
use porygon_play::contract::ChoiceCommand;
use porygon_play::contract::CommandAccepted;
use porygon_play::contract::Envelope;
use porygon_play::contract::NewBattleCommand;
use porygon_play::contract::ServerEvent;
use porygon_play::http::Asset;
use porygon_play::http::Server;
use porygon_play::seeds::MatchSeed;
use porygon_play::table::Table;
use porygon_play::table::TableConfig;
use serde::Serialize;

pub const FORMAT: &str = "gen9randomdoublesbattle";
const ASSETS: &[Asset] =
    &[Asset { path: "/index.html", content_type: "text/html; charset=utf-8", body: b"<!doctype html>" }];

/// A running service whose records disappear with it.
pub struct Service {
    pub address: SocketAddr,
    pub records: PathBuf,
    pub table: Arc<Table>,
    server: Option<Server>,
}

impl Service {
    pub fn start(name: &str, agent: AgentKind, seed: u64) -> Self {
        Self::serve(name, agent, |config| Table::open(config, MatchSeed(seed)))
    }

    pub fn serve(name: &str, agent: AgentKind, open: impl FnOnce(TableConfig) -> Result<Table, String>) -> Self {
        let records = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&records);
        let config = TableConfig {
            format: FORMAT.into(),
            agent,
            budget: Duration::from_millis(20),
            records: records.clone(),
        };
        let table = Arc::new(open(config).expect("a table"));
        let server = Server::start(0, ASSETS, Arc::clone(&table)).expect("a server");
        Self { address: server.address(), records, table, server: Some(server) }
    }

    pub fn stop(&mut self) {
        self.server = None;
        self.table.close();
    }

    pub fn host(&self) -> String {
        self.address.to_string()
    }

    /// Sends raw request text and returns the status code and body.
    pub fn send(&self, request: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(self.address).expect("a connection");
        stream.set_read_timeout(Some(Duration::from_secs(20))).expect("a timeout");
        stream.write_all(request.as_bytes()).expect("a sent request");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("a complete response");
        let (head, body) = response.split_once("\r\n\r\n").expect("a head and a body");
        let status = head.split(' ').nth(1).and_then(|status| status.parse().ok()).expect("a status");
        (status, body.to_owned())
    }

    pub fn post(&self, path: &str, body: &impl Serialize) -> Result<CommandAccepted, ApiError> {
        let body = serde_json::to_string(body).expect("JSON");
        let (status, answer) = self.send(&format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.host(),
            body.len(),
        ));
        if status == 200 {
            Ok(serde_json::from_str(&answer).expect("an acceptance"))
        } else {
            Err(serde_json::from_str(&answer).expect("an API error"))
        }
    }

    pub fn choose(&self, battle: &str, request: u32, choice: &str) -> Result<CommandAccepted, ApiError> {
        self.post("/api/choice", &ChoiceCommand { battle: battle.into(), request, choice: choice.into() })
    }

    pub fn new_battle(&self, leaving: &str) -> Result<CommandAccepted, ApiError> {
        self.post("/api/new", &NewBattleCommand { battle: leaving.into() })
    }

    pub fn events(&self, last_event: Option<&str>) -> Events {
        let mut stream = TcpStream::connect(self.address).expect("a connection");
        stream.set_read_timeout(Some(Duration::from_secs(60))).expect("a timeout");
        let resume = last_event.map(|id| format!("Last-Event-ID: {id}\r\n")).unwrap_or_default();
        write!(stream, "GET /api/events HTTP/1.1\r\nHost: {}\r\n{resume}\r\n", self.host()).expect("a request");
        Events { reader: BufReader::new(stream) }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
        let _ = fs::remove_dir_all(&self.records);
    }
}

pub struct Events {
    reader: BufReader<TcpStream>,
}

impl Iterator for Events {
    type Item = Envelope;

    fn next(&mut self) -> Option<Envelope> {
        loop {
            let mut line = String::new();
            if self.reader.read_line(&mut line).expect("an event before the timeout") == 0 {
                return None;
            }
            let data = line.strip_prefix("data: ").map(str::trim_end);
            if let Some(data) = data.filter(|data| !data.is_empty()) {
                return Some(serde_json::from_str(data).expect("an envelope"));
            }
        }
    }
}

/// Plays random legal choices from the event stream until the battle ends, and returns every event.
pub fn play_to_the_end(service: &Service, seed: u64) -> Vec<Envelope> {
    let options = SessionOptions::default().with_username(Some("You".into()));
    let mut seat = ChannelSession::new(FORMAT, options).expect("a seat");
    let mut rng = BattleRng::new(Seed::fast(seed));
    let mut played = Vec::new();
    let mut refusals = 0;
    for envelope in service.events(None) {
        played.push(envelope.clone());
        match envelope.event {
            ServerEvent::Update { lines } => seat.feed_many(&lines),
            ServerEvent::Request { request, needs_choice, payload } => {
                seat.feed_many(&[format!("|request|{payload}")]);
                if !needs_choice {
                    continue;
                }
                loop {
                    let legal = seat.legal();
                    let choice = RandomPolicy.choose(&seat.view(), &legal, &mut rng);
                    let text = seat.choice_text(&choice).expect("a choice");
                    match service.choose(&envelope.battle, request, &text) {
                        Ok(_) => break,
                        Err(error) => {
                            refusals += 1;
                            assert!(refusals < 200, "refused too often: {text}: {error:?}");
                            if error.message.starts_with("[Unavailable choice]") {
                                break;
                            }
                        }
                    }
                }
            }
            ServerEvent::BattleEnded { .. } | ServerEvent::BattleFailed { .. } => return played,
            _ => {}
        }
    }
    panic!("the event stream closed during the battle");
}
