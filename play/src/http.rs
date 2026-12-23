//! A small HTTP/1.1 server for one local player: static assets, one event stream, a few commands.

use std::io;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::net::Shutdown;
use std::net::SocketAddr;
use std::net::TcpListener;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::contract::ApiError;
use crate::contract::ApiErrorCode;
use crate::contract::CommandAccepted;
use crate::contract::NewBattleCommand;
use crate::contract::ReviewCommand;
use crate::feed::Position;
use crate::table::Table;

const MAX_CONNECTIONS: usize = 64;
const MAX_HEAD_BYTES: u64 = 16 * 1024;
const MAX_BODY_BYTES: usize = 4 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// How often an idle event stream is written to, which is also how soon a closed one is noticed.
const HEARTBEAT: Duration = Duration::from_secs(15);

const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
    img-src 'self' data: https://play.pokemonshowdown.com; connect-src 'self'; base-uri 'none'; \
    form-action 'none'; frame-ancestors 'none'";

#[derive(Clone, Copy, Debug)]
pub struct Asset {
    pub path: &'static str,
    pub content_type: &'static str,
    pub body: &'static [u8],
}

/// A running server. Dropping it closes every connection and joins every thread.
#[derive(Debug)]
pub struct Server {
    address: SocketAddr,
    stopping: Arc<AtomicBool>,
    acceptor: Option<JoinHandle<()>>,
}

struct Site {
    port: u16,
    assets: &'static [Asset],
    table: Arc<Table>,
}

struct Connection {
    stream: Arc<TcpStream>,
    thread: JoinHandle<()>,
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

struct Response {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

impl Server {
    /// Serves on loopback only; port 0 picks a free one.
    pub fn start(port: u16, assets: &'static [Asset], table: Arc<Table>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let address = listener.local_addr()?;
        let stopping = Arc::new(AtomicBool::new(false));
        let site = Arc::new(Site { port: address.port(), assets, table });
        let stop = Arc::clone(&stopping);
        let acceptor =
            thread::Builder::new().name("http".into()).spawn(move || accept(&listener, &site, &stop))?;
        Ok(Self { address, stopping, acceptor: Some(acceptor) })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn url(&self) -> String {
        format!("http://{}/", self.address)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        if let Some(acceptor) = self.acceptor.take() {
            // A connection wakes the acceptor. It can fail while the host is out of descriptors.
            while !acceptor.is_finished() && TcpStream::connect(self.address).is_err() {
                thread::sleep(Duration::from_millis(50));
            }
            let _ = acceptor.join();
        }
    }
}

fn accept(listener: &TcpListener, site: &Arc<Site>, stopping: &AtomicBool) {
    let mut connections: Vec<Connection> = Vec::new();
    for stream in listener.incoming() {
        if stopping.load(Ordering::Acquire) {
            break;
        }
        connections.retain(|connection| !connection.thread.is_finished());
        let Ok(stream) = stream else {
            // Out of descriptors, most likely: let open connections finish.
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        if connections.len() >= MAX_CONNECTIONS {
            continue;
        }
        let stream = Arc::new(stream);
        let site = Arc::clone(site);
        let ours = Arc::clone(&stream);
        let spawned = thread::Builder::new().name("http-connection".into()).spawn(move || {
            // A broken connection costs only itself.
            let _ = site.answer(&ours);
            let _ = ours.shutdown(Shutdown::Both);
        });
        if let Ok(thread) = spawned {
            connections.push(Connection { stream, thread });
        }
    }
    site.table.feed().close();
    for connection in &connections {
        let _ = connection.stream.shutdown(Shutdown::Both);
    }
    for connection in connections {
        let _ = connection.thread.join();
    }
}

impl Site {
    fn answer(&self, stream: &TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(IO_TIMEOUT))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        stream.set_nodelay(true)?;
        let request = match read_request(stream) {
            Ok(request) => request,
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                let error = ApiError::new(ApiErrorCode::BadRequest, error.to_string());
                return write_response(stream, &Response::error(&error));
            }
            Err(error) => return Err(error),
        };
        if let Err(error) = self.check_origin(&request) {
            return write_response(stream, &Response::error(&error));
        }
        let response = match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/api/events") => return self.stream_events(stream, &request),
            ("POST", "/api/choice") => command(&request, |choice| self.table.choose(choice)),
            ("POST", "/api/new") => {
                command(&request, |new: NewBattleCommand| self.table.new_battle(&new.battle))
            }
            ("POST", "/api/review") => {
                command(&request, |review: ReviewCommand| self.table.review(&review.battle))
            }
            ("GET", path) => self.asset(path),
            _ => Err(ApiError::new(ApiErrorCode::NotFound, "no such resource")),
        };
        write_response(stream, &response.unwrap_or_else(|error| Response::error(&error)))
    }

    /// Refuses requests another site makes a browser send, including through a rebound DNS name.
    fn check_origin(&self, request: &Request) -> Result<(), ApiError> {
        let port = self.port;
        let ours = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        let host_is_ours = request.header("host").is_some_and(|host| ours.iter().any(|our| our == host));
        let origin_is_ours = request.header("origin").is_none_or(|origin| {
            origin.strip_prefix("http://").is_some_and(|origin| ours.iter().any(|our| our == origin))
        });
        let fetch_is_ours = !request.path.starts_with("/api/")
            || request.header("sec-fetch-site").is_none_or(|site| matches!(site, "same-origin" | "none"));
        if host_is_ours && origin_is_ours && fetch_is_ours {
            Ok(())
        } else {
            Err(ApiError::new(ApiErrorCode::Forbidden, "requests from other sites are refused"))
        }
    }

    fn asset(&self, path: &str) -> Result<Response, ApiError> {
        let path = if path == "/" { "/index.html" } else { path };
        self.assets
            .iter()
            .find(|asset| asset.path == path)
            .map(|asset| Response {
                status: "200 OK",
                content_type: asset.content_type,
                body: asset.body.to_vec(),
            })
            .ok_or_else(|| ApiError::new(ApiErrorCode::NotFound, "no such resource"))
    }

    fn stream_events(&self, mut stream: &TcpStream, request: &Request) -> io::Result<()> {
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
             X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\nretry: 500\n\n"
        )?;
        let mut position = request.header("last-event-id").and_then(parse_event_id);
        let mut caught_up = false;
        loop {
            let wait = if caught_up { HEARTBEAT } else { Duration::ZERO };
            let batch = self.table.feed().read(position.as_ref(), wait);
            let mut text = String::new();
            for envelope in &batch.envelopes {
                let json = serde_json::to_string(envelope.as_ref())?;
                text.push_str(&format!("id: {}:{}\ndata: {json}\n\n", envelope.battle, envelope.sequence));
            }
            if !caught_up {
                // Everything before this event already happened; the client shows it without animation.
                text.push_str("event: live\ndata:\n\n");
                caught_up = true;
            } else if text.is_empty() {
                text.push_str(": idle\n\n");
            }
            stream.write_all(text.as_bytes())?;
            if batch.closed {
                return Ok(());
            }
            position = Some(batch.position);
        }
    }
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

impl Response {
    fn json(status: &'static str, body: &impl Serialize) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: serde_json::to_vec(body).expect("contract types always serialize"),
        }
    }

    fn error(error: &ApiError) -> Self {
        let status = match error.code {
            ApiErrorCode::BadRequest => "400 Bad Request",
            ApiErrorCode::Forbidden => "403 Forbidden",
            ApiErrorCode::NotFound => "404 Not Found",
            ApiErrorCode::StaleBattle
            | ApiErrorCode::StaleRequest
            | ApiErrorCode::AlreadyAnswered
            | ApiErrorCode::BattleOver => "409 Conflict",
            ApiErrorCode::IllegalChoice => "422 Unprocessable Content",
            ApiErrorCode::Unavailable => "503 Service Unavailable",
        };
        Self::json(status, error)
    }
}

fn command<T: DeserializeOwned>(
    request: &Request,
    run: impl FnOnce(T) -> Result<String, ApiError>,
) -> Result<Response, ApiError> {
    let bad_request = |message: String| ApiError::new(ApiErrorCode::BadRequest, message);
    if request.header("content-type") != Some("application/json") {
        return Err(bad_request("commands are application/json".into()));
    }
    let command = serde_json::from_slice(&request.body).map_err(|error| bad_request(error.to_string()))?;
    let battle = run(command)?;
    Ok(Response::json("200 OK", &CommandAccepted { battle }))
}

fn parse_event_id(id: &str) -> Option<Position> {
    let (battle, sequence) = id.split_once(':')?;
    let read = sequence.parse::<usize>().ok()?.checked_add(1)?;
    Some(Position { battle: battle.to_owned(), read })
}

fn read_request(stream: &TcpStream) -> io::Result<Request> {
    let invalid = |message: &str| io::Error::new(io::ErrorKind::InvalidData, message);
    let mut reader = BufReader::new(stream);
    let mut head = (&mut reader).take(MAX_HEAD_BYTES);
    let mut next_line = || -> io::Result<String> {
        let mut line = String::new();
        head.read_line(&mut line)?;
        line.strip_suffix("\r\n").map(str::to_owned).ok_or_else(|| invalid("malformed or oversized request"))
    };
    let start = next_line()?;
    let mut parts = start.split(' ');
    let (Some(method), Some(target), Some("HTTP/1.1"), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid("malformed request line"));
    };
    let path = target.split('?').next().unwrap_or(target).to_owned();
    let mut headers: Vec<(String, String)> = Vec::new();
    loop {
        let line = next_line()?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').ok_or_else(|| invalid("malformed header"))?;
        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let mut request = Request { method: method.to_owned(), path, headers, body: Vec::new() };
    if request.header("transfer-encoding").is_some() {
        return Err(invalid("chunked requests are not supported"));
    }
    if let Some(length) = request.header("content-length") {
        let length: usize = length.parse().map_err(|_| invalid("malformed content length"))?;
        if length > MAX_BODY_BYTES {
            return Err(invalid("the request body is too large"));
        }
        request.body = vec![0; length];
        reader.read_exact(&mut request.body)?;
    }
    Ok(request)
}

fn write_response(mut stream: &TcpStream, response: &Response) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\n\
         Content-Security-Policy: {CONTENT_SECURITY_POLICY}\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\nConnection: close\r\n\r\n",
        response.status,
        response.content_type,
        response.body.len(),
    )?;
    stream.write_all(&response.body)
}
