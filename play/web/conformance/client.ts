import {readSync, writeSync} from 'node:fs';

import type {Pokemon, Side} from '@pkmn/client';
import type {BoostID, Move, TypeName} from '@pkmn/data';
import {Protocol} from '@pkmn/protocol';
import {ChoiceBuilder} from '@pkmn/view';

import type {PlayerSlot} from '../src/contract';
import {defendingTypes, matchup, moveType} from '../src/matchups';
import {Observer} from '../src/observer';
import {
  aimedChoice, canLeaveEmpty, leaveEmpty, moveChoice, offeredBoosts, openTargets, refusalToSend, sendChoice, usableMoves,
} from '../src/options';

interface Exchange {
  battle: number;
  side: PlayerSlot;
  lines: string[];
}

interface Attack {
  move: Move;
  type: TypeName;
  user: Pokemon;
}

const BOOSTS: BoostID[] = ['atk', 'def', 'spa', 'spd', 'spe', 'accuracy', 'evasion'];

let playing = -1;
let observers: Record<PlayerSlot, Observer>;
let attack: Attack | undefined;

function answer({battle, side, lines}: Exchange): unknown {
  if (battle !== playing) {
    playing = battle;
    observers = {p1: new Observer('p1'), p2: new Observer('p2')};
  }
  const observer = observers[side];
  const unknown: string[] = [];
  const events: string[] = [];
  const matchups: string[] = [];
  attack = undefined;
  let choices: string[] = [];
  for (const line of lines) {
    const payload = /^\|request\|(.*)$/.exec(line)?.[1];
    if (payload !== undefined) {
      const request = observer.request(payload);
      choices = request.requestType === 'wait' ? [] : reachable(request, observer, []);
      continue;
    }
    const wrong = misjudged(line, observer);
    if (wrong !== undefined) matchups.push(wrong);
    const {args} = observer.observe(line);
    const key = Protocol.key(args);
    if (key === undefined) unknown.push(line);
    else events.push(args[0]);
  }
  return {view: view(observer), choices, events, unknown, matchups};
}

/** What the page expected of the player's own hit, when the battle calls it stronger or weaker. */
function misjudged(line: string, observer: Observer): string | undefined {
  const {args} = Protocol.parseBattleLine(line);
  if (args[0] === 'move') {
    const user = observer.pokemon(args[1]);
    const move = observer.battle.gen.moves.get(args[2]);
    attack = user && user.side === observer.player && move && move.category !== 'Status'
      ? {move, type: moveType(move, user, user.isTerastallized ? user.types[0] : undefined), user}
      : undefined;
    return undefined;
  }
  if (!attack || (args[0] !== '-supereffective' && args[0] !== '-resisted')) return undefined;
  const target = observer.pokemon(args[1]);
  if (!target) return undefined;
  const {move, type, user} = attack;
  if (move.multihit) attack = undefined;
  const {factor} = matchup(move, type, user, target);
  if (args[0] === '-supereffective' ? factor > 1 : factor > 0 && factor < 1) return undefined;
  return `${args[0]}: ${move.name} of ${type} from ${user.name} on ${target.name} (${defendingTypes(target).join('/')}, ${target.ability}): ×${factor}`;
}

function exchange(line: string): Exchange {
  return JSON.parse(line);
}

/** Every joint choice a player can confirm by clicking, in no particular order. */
function reachable(request: Protocol.Request, observer: Observer, steps: readonly string[]): string[] {
  const builder = new ChoiceBuilder(request);
  for (const step of steps) {
    if (step === 'pass') {
      leaveEmpty(builder);
      continue;
    }
    const refused = builder.addChoice(step);
    if (refused !== undefined) throw new Error(`the builder refused ${step}: ${refused}`);
  }
  if (builder.isDone()) return [builder.toString()];
  const next = builder.current.move
    ? openTargets(builder, observer).map(({location}) => aimedChoice(builder, location))
    : [
      ...usableMoves(builder).flatMap(move => [undefined, ...offeredBoosts(builder)].map(boost => moveChoice(move, boost))),
      ...(request.side?.pokemon ?? []).flatMap((_, index) => refusalToSend(builder, index) === undefined ? [sendChoice(builder, index)] : []),
      ...(canLeaveEmpty(builder) ? ['pass'] : []),
    ];
  return next.flatMap(step => reachable(request, observer, [...steps, step]));
}

function view({battle, player, foe}: Observer): unknown {
  const {field} = battle;
  return {
    turn: battle.turn,
    weather: field.weather ?? null,
    terrain: field.terrain ?? null,
    rooms: Object.keys(field.pseudoWeather).toSorted(),
    sides: [player, foe].map(sideView),
  };
}

function sideView(side: Side): unknown {
  return {
    conditions: Object.fromEntries(Object.entries(side.sideConditions).map(([id, {level}]) => [id, level])),
    active: side.active.map(pokemon => pokemon && activeView(pokemon)),
    benched: side.team.filter(pokemon => !side.active.includes(pokemon)).map(bodyView),
  };
}

function bodyView(pokemon: Pokemon): Record<string, unknown> {
  const species = pokemon.volatiles['transform'] ? pokemon.baseSpecies : pokemon.species;
  return {
    species: species?.name ?? pokemon.speciesForme,
    level: pokemon.level,
    hp: [pokemon.hp, pokemon.maxhp],
    status: pokemon.status ?? null,
    fainted: pokemon.fainted,
    tera: pokemon.terastallized ?? null,
  };
}

function activeView(pokemon: Pokemon): unknown {
  return {
    ...bodyView(pokemon),
    boosts: BOOSTS.map(stat => pokemon.boosts[stat] ?? 0),
    types: [...pokemon.types, ...(pokemon.addedType && !pokemon.terastallized ? [pokemon.addedType] : [])],
  };
}

const chunk = new Uint8Array(1 << 16);
const decoder = new TextDecoder();
let pending = '';
for (;;) {
  const length = readSync(0, chunk);
  if (length === 0) break;
  pending += decoder.decode(chunk.subarray(0, length), {stream: true});
  for (let end = pending.indexOf('\n'); end >= 0; end = pending.indexOf('\n')) {
    const reply = JSON.stringify(answer(exchange(pending.slice(0, end))));
    pending = pending.slice(end + 1);
    const bytes = new TextEncoder().encode(`${reply}\n`);
    for (let sent = 0; sent < bytes.length;) sent += writeSync(1, bytes, sent);
  }
}
