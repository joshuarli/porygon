// Generated from play/src/contract.rs. To update it, run `make play-bindings`.

export const PROTOCOL_VERSION = 2;

export type Envelope = { battle: string, sequence: number, event: ServerEvent, };

export type ServerEvent = { "type": "battle_started", protocol_version: number, format: FormatInfo, player: PlayerSlot, opponent: OpponentInfo, } | { "type": "update", lines: Array<string>, } | { "type": "request", request: number, needs_choice: boolean, payload: string, } | { "type": "choice_accepted", request: number, } | { "type": "opponent_thinking", thinking: boolean, } | { "type": "battle_ended", result: BattleResult, 
/**
 * The match seed in decimal. It is a string because it does not fit a JavaScript number.
 */
seed: string, record: RecordStatus, } | { "type": "battle_failed", message: string, } | { "type": "review_started", decisions: number, } | { "type": "decision_reviewed", 
/**
 * The request the player answered.
 */
request: number, turn: number, 
/**
 * Absent when there was nothing to compare, as at team preview.
 */
opinion?: Opinion, } | { "type": "review_failed", message: string, };

export type Opinion = { 
/**
 * What the player did, then the most promising other choices.
 */
options: Array<RatedOption>, 
/**
 * In how many imagined battles each option was tried.
 */
battles: number, 
/**
 * Porygon would have done something else, by more than chance explains.
 */
disagrees: boolean, };

export type RatedOption = { 
/**
 * A Showdown choice without `/choose`.
 */
choice: string, 
/**
 * The estimated chance to win, from 0 to 1.
 */
chance: number, 
/**
 * Half the width of the 95% interval of this option's lead over what the player did. It covers
 * the luck of the imagined battles, not mistakes in how they are imagined or rated.
 */
margin: number, 
/**
 * Pokémon that fainted during the turn in some of the imagined battles.
 */
faints: Array<Faint>, };

export type Faint = { 
/**
 * Whether it is the player's own.
 */
own: boolean, 
/**
 * The name of its species.
 */
pokemon: string, 
/**
 * The share of the imagined battles in which it fainted.
 */
chance: number, };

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
battle: string, };

export type ReviewCommand = { 
/**
 * The finished battle to look back at. Repeating the command changes nothing.
 */
battle: string, };

export type CommandAccepted = { battle: string, };

export type ApiError = { code: ApiErrorCode, message: string, };

export type ApiErrorCode = "bad_request" | "forbidden" | "not_found" | "stale_battle" | "stale_request" | "already_answered" | "illegal_choice" | "battle_over" | "unavailable";
