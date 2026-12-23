import type {Pokemon} from '@pkmn/client';
import type {ChoiceBuilder} from '@pkmn/view';

import type {Observer} from './observer';
import {targetSlots, type TargetSlot} from './targets';

/** A once-per-battle change the player can attach to a move, by the word Showdown uses for it. */
export type Boost = 'terastallize' | 'mega';

/** The moves the next Pokémon can use, by their number in the request. */
export function usableMoves(builder: ChoiceBuilder): number[] {
  const moves = builder.currentMoveRequest()?.moves ?? [];
  return moves.flatMap((move, index) => 'disabled' in move && move.disabled ? [] : [index + 1]);
}

export function offeredBoosts(builder: ChoiceBuilder): Boost[] {
  const active = builder.currentMoveRequest();
  return [
    ...(active?.canTerastallize && !builder.alreadyTera ? ['terastallize' as const] : []),
    ...(active?.canMegaEvo && !builder.alreadyMega ? ['mega' as const] : []),
  ];
}

/** Why the next choice cannot name the team member at `index`, if it cannot. */
export function refusalToSend(builder: ChoiceBuilder, index: number): string | undefined {
  const {request} = builder;
  const pokemon = request.side?.pokemon[index];
  if (!pokemon || builder.isDone()) return 'Every choice is made. Go back to change one.';
  if (builder.current.move) return 'Choose a target for the move first, or go back.';
  if (builder.alreadySwitchingIn.includes(index + 1)) return 'You have already chosen it.';
  if (request.requestType === 'team') return undefined;
  if (builder.isReviving()) return pokemon.fainted ? undefined : 'Only a fainted Pokémon can be revived.';
  if (pokemon.fainted) return 'It has fainted and cannot come back.';
  if (index < builder.requestLength()) return 'It is already in battle.';
  if (request.requestType === 'move' && builder.currentMoveRequest()?.trapped) {
    return 'The Pokémon choosing now is trapped, so nobody can take its place.';
  }
  return undefined;
}

/** Whether more places must be filled than there are Pokémon left, so that this one can stay empty. */
export function canLeaveEmpty({request, alreadySwitchingIn, choices}: ChoiceBuilder): boolean {
  if (request.requestType !== 'switch') return false;
  const places = request.forceSwitch.slice(choices.length).filter(Boolean).length;
  const ready = request.side.pokemon.filter(({fainted}, index) =>
    !fainted && index >= request.forceSwitch.length && !alreadySwitchingIn.includes(index + 1));
  return places > ready.length;
}

/** Where the move chosen last can be aimed. Showdown wants a place named even when nobody is left to hit. */
export function openTargets(builder: ChoiceBuilder, observer: Observer): TargetSlot[] {
  const user = builder.index();
  const move = builder.currentMoveRequest()?.moves[builder.current.move - 1];
  const target = move && 'target' in move ? move.target : 'normal';
  const slots = targetSlots(target, user, builder.requestLength());
  const filled = slots.filter(({location}) => pokemonAt(observer, location));
  return filled.length ? filled : slots;
}

export function pokemonAt(observer: Observer, location: number): Pokemon | undefined {
  const side = location > 0 ? observer.foe : observer.player;
  const pokemon = side.active[Math.abs(location) - 1];
  return pokemon && !pokemon.fainted ? pokemon : undefined;
}

/** Records that the next place stays empty. The builder only passes by itself after a choice it made. */
export function leaveEmpty(builder: ChoiceBuilder): void {
  const {request, choices} = builder;
  if (request.requestType !== 'switch') return;
  do choices.push('pass');
  while (!builder.isDone() && (!request.forceSwitch[choices.length] || builder.noMoreSwitchChoices()));
}

export function moveChoice(move: number, boost: Boost | undefined): string {
  return `move ${move}${boost ? ` ${boost}` : ''}`;
}

export function sendChoice(builder: ChoiceBuilder, index: number): string {
  return `${builder.request.requestType === 'team' ? 'team' : 'switch'} ${index + 1}`;
}

/** The move chosen last, aimed at `location`. */
export function aimedChoice(builder: ChoiceBuilder, location: number): string {
  const partial = builder.toString().split(', ').at(-1) ?? '';
  return `${partial} ${location > 0 ? '+' : ''}${location}`;
}
