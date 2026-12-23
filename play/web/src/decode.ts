import type {
  ApiError, ApiErrorCode, BattleResult, Envelope, Faint, FormatInfo, Opinion, OpponentInfo, RatedOption, RecordStatus, ServerEvent,
} from './contract';

type Fields = Record<string, unknown>;

const API_ERROR_CODES: Record<ApiErrorCode, true> = {
  bad_request: true,
  forbidden: true,
  not_found: true,
  stale_battle: true,
  stale_request: true,
  already_answered: true,
  illegal_choice: true,
  battle_over: true,
  unavailable: true,
};

/** The service sent something this page does not understand. */
export class ContractError extends Error {}

function isFields(value: unknown): value is Fields {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function fields(value: unknown, what: string): Fields {
  if (!isFields(value)) throw new ContractError(`${what} is not an object`);
  return value;
}

function isApiErrorCode(code: string): code is ApiErrorCode {
  return Object.hasOwn(API_ERROR_CODES, code);
}

function text(from: Fields, name: string): string {
  const value = from[name];
  if (typeof value !== 'string') throw new ContractError(`${name} is not text`);
  return value;
}

function count(from: Fields, name: string): number {
  const value = from[name];
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < 0) {
    throw new ContractError(`${name} is not a count`);
  }
  return value;
}

function share(from: Fields, name: string): number {
  const value = from[name];
  if (typeof value !== 'number' || !(value >= 0 && value <= 1)) throw new ContractError(`${name} is not a share`);
  return value;
}

function flag(from: Fields, name: string): boolean {
  const value = from[name];
  if (typeof value !== 'boolean') throw new ContractError(`${name} is not true or false`);
  return value;
}

function texts(from: Fields, name: string): string[] {
  const value = from[name];
  if (!Array.isArray(value) || !value.every(item => typeof item === 'string')) {
    throw new ContractError(`${name} is not a list of text`);
  }
  return value;
}

function list<Item>(from: Fields, name: string, item: (value: unknown) => Item): Item[] {
  const value = from[name];
  if (!Array.isArray(value)) throw new ContractError(`${name} is not a list`);
  return value.map(item);
}

function format(value: unknown): FormatInfo {
  const from = fields(value, 'format');
  return {id: text(from, 'id'), active_per_side: count(from, 'active_per_side')};
}

function opponent(value: unknown): OpponentInfo {
  const from = fields(value, 'opponent');
  const info: OpponentInfo = {
    id: text(from, 'id'),
    name: text(from, 'name'),
    description: text(from, 'description'),
  };
  return from['budget_ms'] === undefined ? info : {...info, budget_ms: count(from, 'budget_ms')};
}

function result(value: string): BattleResult {
  if (value === 'victory' || value === 'defeat' || value === 'draw') return value;
  throw new ContractError(`unknown result ${value}`);
}

function record(value: unknown): RecordStatus {
  const from = fields(value, 'record');
  const status = text(from, 'status');
  switch (status) {
    case 'verified': case 'diverged':
      return {status, file: text(from, 'file')};
    case 'not_saved':
      return {status, message: text(from, 'message')};
    default:
      throw new ContractError(`unknown record status ${status}`);
  }
}

function faint(value: unknown): Faint {
  const from = fields(value, 'faint');
  return {own: flag(from, 'own'), pokemon: text(from, 'pokemon'), chance: share(from, 'chance')};
}

function ratedOption(value: unknown): RatedOption {
  const from = fields(value, 'option');
  return {
    choice: text(from, 'choice'),
    chance: share(from, 'chance'),
    margin: share(from, 'margin'),
    faints: list(from, 'faints', faint),
  };
}

function opinion(value: unknown): Opinion {
  const from = fields(value, 'opinion');
  return {
    options: list(from, 'options', ratedOption),
    battles: count(from, 'battles'),
    disagrees: flag(from, 'disagrees'),
  };
}

function serverEvent(value: unknown): ServerEvent {
  const from = fields(value, 'event');
  const type = text(from, 'type');
  switch (type) {
    case 'battle_started': {
      const player = text(from, 'player');
      if (player !== 'p1' && player !== 'p2') throw new ContractError(`unknown player ${player}`);
      return {
        type,
        protocol_version: count(from, 'protocol_version'),
        format: format(from['format']),
        player,
        opponent: opponent(from['opponent']),
      };
    }
    case 'update':
      return {type, lines: texts(from, 'lines')};
    case 'request':
      return {
        type,
        request: count(from, 'request'),
        needs_choice: flag(from, 'needs_choice'),
        payload: text(from, 'payload'),
      };
    case 'choice_accepted':
      return {type, request: count(from, 'request')};
    case 'opponent_thinking':
      return {type, thinking: flag(from, 'thinking')};
    case 'battle_ended':
      return {
        type,
        result: result(text(from, 'result')),
        seed: text(from, 'seed'),
        record: record(from['record']),
      };
    case 'battle_failed':
      return {type, message: text(from, 'message')};
    case 'review_started':
      return {type, decisions: count(from, 'decisions')};
    case 'decision_reviewed': {
      const reviewed = {type, request: count(from, 'request'), turn: count(from, 'turn')} as const;
      return from['opinion'] === undefined ? reviewed : {...reviewed, opinion: opinion(from['opinion'])};
    }
    case 'review_failed':
      return {type, message: text(from, 'message')};
    default:
      throw new ContractError(`unknown event ${type}`);
  }
}

export function decodeEnvelope(json: string): Envelope {
  const from = fields(JSON.parse(json), 'envelope');
  return {
    battle: text(from, 'battle'),
    sequence: count(from, 'sequence'),
    event: serverEvent(from['event']),
  };
}

export function decodeApiError(value: unknown): ApiError {
  const from = fields(value, 'error');
  const code = text(from, 'code');
  if (!isApiErrorCode(code)) throw new ContractError(`unknown error ${code}`);
  return {code, message: text(from, 'message')};
}
