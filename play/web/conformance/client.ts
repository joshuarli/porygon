import {readSync, writeSync} from 'node:fs';

import type {Pokemon, Side} from '@pkmn/client';
import type {BoostID} from '@pkmn/data';
import {Protocol} from '@pkmn/protocol';
import {ChoiceBuilder} from '@pkmn/view';

import type {PlayerSlot} from '../src/contract';
import {Observer} from '../src/observer';
import {
  aimedChoice, canLeaveEmpty, leaveEmpty, moveChoice, offeredBoosts, openTargets, refusalToSend, sendChoice, usableMoves,
} from '../src/options';

interface Exchange {
  battle: number;
  side: PlayerSlot;
  lines: string[];
}

const BOOSTS: BoostID[] = ['atk', 'def', 'spa', 'spd', 'spe', 'accuracy', 'evasion'];

let playing = -1;
let observers: Record<PlayerSlot, Observer>;

function answer({battle, side, lines}: Exchange): unknown {
  if (battle !== playing) {
    playing = battle;
    observers = {p1: new Observer('p1'), p2: new Observer('p2')};
  }
  const observer = observers[side];
  const unknown: string[] = [];
  const events: string[] = [];
  let choices: string[] = [];
  for (const line of lines) {
    const payload = /^\|request\|(.*)$/.exec(line)?.[1];
    if (payload !== undefined) {
      const request = observer.request(payload);
      choices = request.requestType === 'wait' ? [] : reachable(request, observer, []);
      continue;
    }
    const {args} = observer.observe(line);
    const key = Protocol.key(args);
    if (key === undefined) unknown.push(line);
    else events.push(args[0]);
  }
  return {view: view(observer), choices, events, unknown};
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
  return {
    species: (pokemon.volatiles['transform'] ? pokemon.baseSpecies : pokemon.species).name,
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
