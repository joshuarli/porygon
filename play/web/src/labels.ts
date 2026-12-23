import type {Battle, Pokemon, Side} from '@pkmn/client';

import {EFFECTS, SIDE_CONDITIONS, STATS, TERRAIN, WEATHER, type Term} from './glossary';

/** A term with the words the page has room for, which can hold more than its name. */
export interface Tag extends Term {
  text: string;
}

interface Duration {
  minDuration: number;
  maxDuration: number;
  level?: number;
}

export function percent(pokemon: Pokemon): number {
  if (pokemon.maxhp <= 0) return 0;
  return Math.min(100, Math.max(pokemon.hp > 0 ? 1 : 0, Math.floor((pokemon.hp / pokemon.maxhp) * 100)));
}

export function hpText(pokemon: Pokemon, exact: boolean): string {
  if (pokemon.fainted) return 'Fainted';
  return exact ? `${pokemon.hp}/${pokemon.maxhp}` : `${percent(pokemon)}%`;
}

export function genderSign(pokemon: Pokemon): string {
  return pokemon.gender === 'M' ? '♂' : pokemon.gender === 'F' ? '♀' : '';
}

export function boosts(pokemon: Pokemon): (Tag & {raised: boolean})[] {
  return STATS.flatMap(({id, short, name}) => {
    const stage = pokemon.boosts[id] ?? 0;
    if (!stage) return [];
    const steps = id === 'accuracy' || id === 'evasion' ? 3 : 2;
    const share = stage > 0 ? (steps + stage) / steps : steps / (steps - stage);
    const signed = `${stage > 0 ? '+' : '−'}${Math.abs(stage)}`;
    return [{
      text: `${short} ${signed}`,
      name: `${name} ${signed}`,
      about: `Its ${name} counts ${Number(share.toFixed(2))} times. Stages go from −6 to +6 and are lost when it switches out.`,
      raised: stage > 0,
    }];
  });
}

export function effects(pokemon: Pokemon): Term[] {
  return Object.keys(pokemon.volatiles).flatMap(id => EFFECTS.get(id) ?? []);
}

function condition(name: string, about: string, {minDuration, maxDuration, level = 1}: Duration): Tag {
  const layers = level > 1 ? ` ×${level}` : '';
  if (minDuration <= 0) return {text: `${name}${layers}`, name, about};
  const open = maxDuration > minDuration;
  const turns = open ? `${minDuration} to ${maxDuration} turns` : minDuration === 1 ? '1 turn' : `${minDuration} turns`;
  const lasts = open ? `Lasts ${turns} more, depending on an item you may not have seen.` : `Lasts ${turns} more.`;
  return {text: `${name}${layers}, ${turns}`, name, about: `${about} ${lasts}`};
}

export function sideConditions(side: Side): Tag[] {
  return Object.entries(side.sideConditions).map(([id, state]) =>
    condition(state.name, SIDE_CONDITIONS.get(id) ?? aboutMove(side.battle, id), state));
}

export function fieldConditions(battle: Battle): Tag[] {
  const {weather, weatherState, terrain, terrainState, pseudoWeather} = battle.field;
  return [
    ...(terrain ? [condition(`${terrain} Terrain`, TERRAIN[terrain], terrainState)] : []),
    ...(weather ? [condition(weather, WEATHER[weather], weatherState)] : []),
    ...Object.values(pseudoWeather).map(state =>
      condition(battle.get('moves', state.id).name, aboutMove(battle, state.id), state)),
  ];
}

function aboutMove(battle: Battle, id: string): string {
  return battle.gen.moves.get(id)?.shortDesc ?? '';
}
