//! The public wire contract between the Porygon Play service and its browser client.
//!
//! Battle content travels as standard Showdown protocol text; only the envelope is Porygon's.
//! TypeScript bindings are generated from these types into `web/src/contract.ts`.

use serde::Deserialize;
use serde::Serialize;
#[cfg(test)]
use ts_rs::TS;

pub const PROTOCOL_VERSION: u32 = 1;

/// One ordered event of one battle. `sequence` starts at 0 and has no gaps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(TS))]
pub struct Envelope {
    pub battle: String,
    pub sequence: u32,
    pub event: ServerEvent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(TS))]
pub enum ServerEvent {
    BattleStarted {
        protocol_version: u32,
        format: FormatInfo,
        player: PlayerSlot,
        opponent: OpponentInfo,
    },
    /// Showdown `SIM-PROTOCOL` lines of the player's own channel.
    Update { lines: Vec<String> },
    /// `payload` is the JSON text of a Showdown `|request|`. Only the latest request can be answered.
    /// When `needs_choice` is false the player only waits.
    Request { request: u32, needs_choice: bool, payload: String },
    ChoiceAccepted { request: u32 },
    OpponentThinking { thinking: bool },
    BattleEnded {
        result: BattleResult,
        /// The match seed in decimal. It is a string because it does not fit a JavaScript number.
        seed: String,
        record: RecordStatus,
    },
    /// The battle cannot continue. A new battle can still be started.
    BattleFailed { message: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(TS))]
pub enum PlayerSlot {
    P1,
    P2,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(TS))]
pub struct FormatInfo {
    pub id: String,
    pub active_per_side: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(TS))]
pub struct OpponentInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Absent for agents that do not search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub budget_ms: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(TS))]
pub enum BattleResult {
    Victory,
    Defeat,
    Draw,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
#[cfg_attr(test, derive(TS))]
pub enum RecordStatus {
    /// Saved, and an independent replay reproduced the whole battle.
    Verified { file: String },
    /// Saved, but the replay differed.
    Diverged { file: String },
    NotSaved { message: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, derive(TS))]
pub struct ChoiceCommand {
    pub battle: String,
    pub request: u32,
    /// A Showdown choice without `/choose`, such as `move 1 +2, switch 4`.
    pub choice: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, derive(TS))]
pub struct NewBattleCommand {
    /// The battle being left. A repeated command is refused as stale.
    pub battle: String,
    /// A Showdown text export or packed team to play the next battle with.
    /// Absent: a fresh team.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub team: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(TS))]
pub struct CommandAccepted {
    pub battle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(TS))]
pub struct ApiError {
    pub code: ApiErrorCode,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(TS))]
pub enum ApiErrorCode {
    BadRequest,
    Forbidden,
    NotFound,
    StaleBattle,
    StaleRequest,
    AlreadyAnswered,
    IllegalChoice,
    BattleOver,
    Unavailable,
}

impl ApiError {
    pub fn new(code: ApiErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fmt::Debug;
    use std::fs;
    use std::path::Path;

    use serde::de::DeserializeOwned;
    use serde_json::Value;
    use serde_json::json;
    use ts_rs::Config;

    use super::*;

    const HEADER: &str = "// Generated from play/src/contract.rs. To update it, run `make play-bindings`.\n";

    fn bindings() -> String {
        let config = Config::new();
        let mut text = format!("{HEADER}\nexport const PROTOCOL_VERSION = {PROTOCOL_VERSION};\n");
        for declaration in [
            Envelope::decl(&config),
            ServerEvent::decl(&config),
            PlayerSlot::decl(&config),
            FormatInfo::decl(&config),
            OpponentInfo::decl(&config),
            BattleResult::decl(&config),
            RecordStatus::decl(&config),
            ChoiceCommand::decl(&config),
            NewBattleCommand::decl(&config),
            CommandAccepted::decl(&config),
            ApiError::decl(&config),
            ApiErrorCode::decl(&config),
        ] {
            text.push_str(&format!("\nexport {declaration}\n"));
        }
        text
    }

    #[test]
    fn typescript_bindings_match_these_types() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src/contract.ts");
        let expected = bindings();
        if env::var_os("UPDATE_BINDINGS").is_some() {
            fs::write(&path, &expected).expect("a writable web/src");
        }
        let committed = fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(committed, expected, "{} is out of date: run `make play-bindings`", path.display());
    }

    fn round_trips<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T, wire: &Value) {
        assert_eq!(&serde_json::to_value(value).expect("JSON"), wire);
        assert_eq!(&serde_json::from_value::<T>(wire.clone()).expect("a contract value"), value);
    }

    #[test]
    fn events_have_these_wire_shapes() {
        let opponent = OpponentInfo {
            id: "random".into(),
            name: "Porygon Random".into(),
            description: "Picks a random legal action.".into(),
            budget_ms: None,
        };
        round_trips(
            &Envelope {
                battle: "b".into(),
                sequence: 0,
                event: ServerEvent::BattleStarted {
                    protocol_version: 1,
                    format: FormatInfo { id: "gen9randomdoublesbattle".into(), active_per_side: 2 },
                    player: PlayerSlot::P1,
                    opponent: opponent.clone(),
                },
            },
            &json!({"battle": "b", "sequence": 0, "event": {
                "type": "battle_started",
                "protocol_version": 1,
                "format": {"id": "gen9randomdoublesbattle", "active_per_side": 2},
                "player": "p1",
                "opponent": {
                    "id": "random", "name": "Porygon Random", "description": "Picks a random legal action."
                },
            }}),
        );
        round_trips(
            &OpponentInfo { budget_ms: Some(500), ..opponent },
            &json!({
                "id": "random", "name": "Porygon Random", "description": "Picks a random legal action.",
                "budget_ms": 500,
            }),
        );
        round_trips(
            &ServerEvent::Update { lines: vec!["|move|p1a: Porygon2|Tri Attack|p2b: \"é\"".into()] },
            &json!({"type": "update", "lines": ["|move|p1a: Porygon2|Tri Attack|p2b: \"é\""]}),
        );
        round_trips(
            &ServerEvent::Request { request: u32::MAX, needs_choice: true, payload: "{}".into() },
            &json!({"type": "request", "request": 4_294_967_295_u32, "needs_choice": true, "payload": "{}"}),
        );
        round_trips(
            &ServerEvent::ChoiceAccepted { request: 1 },
            &json!({"type": "choice_accepted", "request": 1}),
        );
        round_trips(
            &ServerEvent::OpponentThinking { thinking: true },
            &json!({"type": "opponent_thinking", "thinking": true}),
        );
        round_trips(
            &ServerEvent::BattleEnded {
                result: BattleResult::Draw,
                seed: u64::MAX.to_string(),
                record: RecordStatus::NotSaved { message: "disk full".into() },
            },
            &json!({
                "type": "battle_ended", "result": "draw", "seed": "18446744073709551615",
                "record": {"status": "not_saved", "message": "disk full"},
            }),
        );
        round_trips(
            &ServerEvent::BattleFailed { message: "m".into() },
            &json!({"type": "battle_failed", "message": "m"}),
        );
        round_trips(
            &RecordStatus::Verified { file: "/f".into() },
            &json!({"status": "verified", "file": "/f"}),
        );
        round_trips(
            &ApiError::new(ApiErrorCode::AlreadyAnswered, "m"),
            &json!({"code": "already_answered", "message": "m"}),
        );
    }

    #[test]
    fn commands_reject_unknown_missing_and_mistyped_fields() {
        let choice = json!({"battle": "b", "request": 3, "choice": "default"});
        round_trips(&ChoiceCommand { battle: "b".into(), request: 3, choice: "default".into() }, &choice);
        for (field, value) in [
            ("side", json!("p2")),
            ("request", json!(-1)),
            ("request", json!(4_294_967_296_u64)),
            ("request", json!("3")),
            ("choice", Value::Null),
        ] {
            let mut wrong = choice.clone();
            wrong[field] = value;
            assert!(serde_json::from_value::<ChoiceCommand>(wrong.clone()).is_err(), "{wrong}");
        }
        assert!(serde_json::from_value::<NewBattleCommand>(json!({})).is_err());
        assert!(serde_json::from_value::<ServerEvent>(json!({"type": "from_the_future"})).is_err());
    }
}
