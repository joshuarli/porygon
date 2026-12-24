// Generated from play/src/contract.rs. To update it, run `make play-bindings`.

export const PROTOCOL_VERSION = 1;

export type Envelope = { battle: string, sequence: number, event: ServerEvent, };

export type ServerEvent = { "type": "battle_started", protocol_version: number, format: FormatInfo, player: PlayerSlot, opponent: OpponentInfo, } | { "type": "update", lines: Array<string>, } | { "type": "request", request: number, needs_choice: boolean, payload: string, } | { "type": "choice_accepted", request: number, } | { "type": "opponent_thinking", thinking: boolean, } | { "type": "battle_ended", result: BattleResult, 
/**
 * The match seed in decimal. It is a string because it does not fit a JavaScript number.
 */
seed: string, record: RecordStatus, } | { "type": "battle_failed", message: string, };

export type PlayerSlot = "p1" | "p2";

export type FormatInfo = { id: string, active_per_side: number, };

export type OpponentInfo = { id: string, name: string, description: string, 
/**
 * Absent for agents that do not search.
 */
budget_ms?: number, };

export type BattleResult = "victory" | "defeat" | "draw";

export type RecordStatus = { "status": "verified", file: string, } | { "status": "diverged", file: string, } | { "status": "not_saved", message: string, };

export type ChoiceCommand = { battle: string, request: number, 
/**
 * A Showdown choice without `/choose`, such as `move 1 +2, switch 4`.
 */
choice: string, };

export type NewBattleCommand = { 
/**
 * The battle being left. A repeated command is refused as stale.
 */
battle: string, 
/**
 * A Showdown text export or packed team to play the next battle with.
 * Absent: a fresh team.
 */
team?: string, };

export type CommandAccepted = { battle: string, };

export type ApiError = { code: ApiErrorCode, message: string, };

export type ApiErrorCode = "bad_request" | "forbidden" | "not_found" | "stale_battle" | "stale_request" | "already_answered" | "illegal_choice" | "battle_over" | "unavailable";
