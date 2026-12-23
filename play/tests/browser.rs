//! Plays whole battles by clicking the real page in a real browser.
//!
//! Run with `make play-browser-test`; it needs the `agent-browser` command.

use std::collections::BTreeMap;
use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

use pikapro::BattleRng;
use pikapro::Seed;
use serde::Deserialize;

const BATTLES: u32 = 4;
const WIDTHS: [&str; 4] = ["320", "390", "768", "1440"];
const BATTLE_LIMIT: Duration = Duration::from_secs(600);

const LOOK: &str = r"JSON.stringify({
  phase: document.body.dataset.phase,
  result: document.body.dataset.result,
  trouble: document.querySelector('#trouble').textContent,
  notice: document.querySelector('#notice').textContent,
  prompt: document.querySelector('#prompt').textContent,
  turn: document.querySelector('#turn').textContent,
  arena: [...document.querySelectorAll('.plate, #foe-team')].map(node => node.innerText).join('\n'),
  buttons: [...document.querySelectorAll('.command button:not(:disabled)')].map((node, index) => {
    node.dataset.clickable = String(index);
    return {
      selector: '[data-clickable=\'' + index + '\']',
      kind: ['move', 'target', 'member', 'boost-toggle', 'primary', 'secondary', 'decision'].find(name => node.classList.contains(name)),
      text: node.innerText,
    };
  }),
  overflow: document.documentElement.scrollWidth > window.innerWidth,
  ids: document.querySelectorAll('[id]').length - new Set([...document.querySelectorAll('[id]')].map(node => node.id)).size,
})";

#[derive(Clone, Debug, Deserialize)]
struct Page {
    phase: Option<String>,
    result: Option<String>,
    trouble: String,
    notice: String,
    prompt: String,
    turn: String,
    arena: String,
    buttons: Vec<Clickable>,
    overflow: bool,
    ids: i32,
}

#[derive(Clone, Debug, Deserialize)]
struct Clickable {
    selector: String,
    kind: String,
    text: String,
}

#[derive(Deserialize)]
struct Evaluated {
    data: EvaluatedData,
}

#[derive(Deserialize)]
struct EvaluatedData {
    result: String,
}

struct Game {
    service: Child,
    url: String,
    records: PathBuf,
    session: String,
}

impl Game {
    fn start() -> Self {
        let name = format!("porygon-play-{}", std::process::id());
        let records = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&name);
        let mut service = Command::new(env!("CARGO_BIN_EXE_porygon-play"))
            .args(["--no-open", "--seed", "20", "--records"])
            .arg(&records)
            .stdout(Stdio::piped())
            .spawn()
            .expect("the service starts");
        let mut line = String::new();
        BufReader::new(service.stdout.take().expect("stdout")).read_line(&mut line).expect("the URL line");
        let url = line.trim().strip_prefix("Porygon Play: ").expect("a URL").to_owned();
        Self { service, url, records, session: name }
    }

    fn browser(&self, arguments: &[&str]) -> String {
        let output = Command::new("agent-browser")
            .args(["--session", &self.session])
            .args(arguments)
            .output()
            .expect("agent-browser runs");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(output.status.success(), "{arguments:?}: {text}{}", String::from_utf8_lossy(&output.stderr));
        text
    }

    fn look(&self) -> Page {
        let text = self.browser(&["eval", "--json", LOOK]);
        let evaluated: Evaluated = serde_json::from_str(&text).expect("an evaluation");
        let page: Page = serde_json::from_str(&evaluated.data.result).expect("a page");
        assert_eq!(page.trouble, "", "{page:?}");
        assert_eq!(page.ids, 0, "every id is unique");
        page
    }

    fn click(&self, target: &Clickable) {
        self.browser(&["click", &target.selector]);
    }

    fn wait_for(&self, wanted: impl Fn(&Page) -> bool) -> Page {
        let started = Instant::now();
        loop {
            let page = self.look();
            if wanted(&page) {
                return page;
            }
            assert!(started.elapsed() < Duration::from_secs(60), "still waiting: {page:?}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        let _ = Command::new("agent-browser").args(["--session", &self.session, "close"]).output();
        let _ = self.service.kill();
        let _ = self.service.wait();
        let _ = fs::remove_dir_all(&self.records);
    }
}

struct Player {
    rng: BattleRng,
    clicks: BTreeMap<String, u32>,
}

impl Player {
    fn count(&mut self, what: &str) {
        *self.clicks.entry(what.to_owned()).or_default() += 1;
    }

    fn one_in(&mut self, chances: u32) -> bool {
        self.rng.random(chances) == 0
    }

    /// Clicks one thing the page offers.
    fn act(&mut self, game: &Game, page: &Page) {
        let offered = |kind: &str| -> Vec<&Clickable> {
            page.buttons.iter().filter(|button| button.kind == kind).collect()
        };
        let (moves, targets, members) = (offered("move"), offered("target"), offered("member"));
        let back = offered("secondary");
        if let Some(play) = offered("primary").first() {
            if self.one_in(6) && !back.is_empty() {
                self.count("back");
                game.click(back[0]);
            } else {
                self.count("play");
                game.click(play);
            }
            return;
        }
        if let Some(tera) = offered("boost-toggle").iter().find(|toggle| toggle.text.ends_with("off"))
            && self.one_in(4)
        {
            self.count("terastallize");
            game.click(tera);
            return;
        }
        let (what, choices) = if !targets.is_empty() {
            ("target", targets)
        } else if moves.is_empty() {
            ("replacement", members)
        } else if !members.is_empty() && self.one_in(8) {
            ("switch", members)
        } else {
            ("move", moves)
        };
        assert!(!choices.is_empty(), "nothing to click: {page:?}");
        let index = self.rng.random(u32::try_from(choices.len()).expect("few buttons")) as usize;
        if choices[index].text.contains("Partner") {
            self.count("partner target");
        }
        self.count(what);
        game.click(choices[index]);
    }
}

/// Looks back at the finished battle, from its first decision to its last.
fn review(game: &Game, end: &Page) {
    let offered = |page: &Page, text: &str| page.buttons.iter().find(|button| button.text == text).cloned();
    game.click(&offered(end, "Review battle").expect("a finished battle can be reviewed"));
    let done = game.wait_for(|page| page.notice.starts_with("These are estimates"));
    assert_eq!(done.phase.as_deref(), Some("reviewing"));
    assert!(done.prompt.starts_with("Turn 1: "), "{}", done.prompt);
    assert!(offered(&done, "Previous").is_none(), "nothing comes before the first decision");
    for width in WIDTHS {
        game.browser(&["set", "viewport", width, "900"]);
        assert!(!game.look().overflow, "the review scrolls sideways at {width} px");
    }
    let mut last = done.clone();
    let mut decisions = 1;
    while let Some(next) = offered(&last, "Next") {
        game.click(&next);
        last = game.look();
        decisions += 1;
    }
    assert!(decisions > 1);
    assert_ne!(last.arena, done.arena, "the arena shows the position under review");
    game.browser(&["reload"]);
    let again = game.wait_for(|page| page.notice.starts_with("These are estimates"));
    assert_eq!((again.arena, again.prompt), (done.arena, done.prompt), "a reload keeps the review");
}

#[test]
#[ignore = "needs the agent-browser command"]
fn whole_battles_can_be_played_by_clicking() {
    let game = Game::start();
    let mut player = Player { rng: BattleRng::new(Seed::fast(41)), clicks: BTreeMap::new() };
    game.browser(&["open", &game.url]);

    let first = game.wait_for(|page| page.phase.as_deref() == Some("choosing"));
    for width in WIDTHS {
        game.browser(&["set", "viewport", width, "900"]);
        assert!(!game.look().overflow, "the page scrolls sideways at {width} px");
    }
    game.browser(&["reload"]);
    let again = game.wait_for(|page| page.phase.as_deref() == Some("choosing"));
    assert_eq!((again.arena, again.prompt), (first.arena.clone(), first.prompt), "a reload keeps the battle");

    game.browser(&["click", "#new-battle"]);
    game.browser(&["click", "#leave-cancel"]);
    assert_eq!(game.look().arena, first.arena, "cancelling keeps the battle");
    game.browser(&["click", "#new-battle"]);
    game.browser(&["click", "#leave-confirm"]);
    let mut opening =
        game.wait_for(|page| page.phase.as_deref() == Some("choosing") && page.arena != first.arena).arena;

    for battle in 1..=BATTLES {
        let started = Instant::now();
        let end = loop {
            assert!(started.elapsed() < BATTLE_LIMIT, "battle {battle} does not end");
            let page = game.look();
            match page.phase.as_deref() {
                Some("ended") => break page,
                Some("choosing") => player.act(&game, &page),
                Some("failed") => panic!("the battle failed: {}", page.prompt),
                _ => {
                    // Later battles skip the animations, so both ways of watching are covered.
                    let skip = page.buttons.iter().find(|button| button.text == "Skip ahead");
                    if let Some(skip) = skip.filter(|_| battle > 1) {
                        // The turn may finish between looking and clicking.
                        let _ = Command::new("agent-browser")
                            .args(["--session", &game.session, "eval"])
                            .arg(format!("document.querySelector(\"{}\")?.click()", skip.selector))
                            .output();
                    } else {
                        std::thread::sleep(Duration::from_millis(150));
                    }
                }
            }
        };
        assert!(end.prompt.contains("The replay was saved and verified."), "{}", end.prompt);
        assert!(end.notice.starts_with("Seed "), "{}", end.notice);
        println!("battle {battle}: {:?}, {}, {:?}", end.result, end.turn, started.elapsed());
        assert_eq!(fs::read_dir(&game.records).expect("records").count(), battle as usize);
        if battle == 1 {
            review(&game, &end);
        }
        let end = game.look();
        let leave = end.buttons.iter().find(|button| button.text == "New battle").expect("a way on");
        game.click(leave);
        let next = game.wait_for(|page| page.phase.as_deref() == Some("choosing"));
        assert_ne!(next.arena, opening, "a new battle has new teams");
        opening = next.arena;
    }
    println!("clicks: {:?}", player.clicks);
    for needed in ["move", "target", "partner target", "switch", "replacement", "terastallize", "back", "play"] {
        assert!(player.clicks.contains_key(needed), "no battle needed a {needed}: {:?}", player.clicks);
    }
    for record in fs::read_dir(&game.records).expect("records") {
        let path = record.expect("a record").path();
        let replay = Command::new(env!("CARGO_BIN_EXE_porygon-play")).arg("replay").arg(&path).status();
        assert!(replay.expect("the replay runs").success(), "{}", path.display());
    }
}
