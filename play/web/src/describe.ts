import type {Protocol} from '@pkmn/protocol';

import type {Observer} from './observer';
import {pokemonAt} from './options';

/** Names the move that is number `move` in the request for the Pokémon in `slot`. */
export function moveName(request: Protocol.Request, slot: number, move: number): string {
  const active = request.requestType === 'move' ? request.active[slot] : undefined;
  return active?.moves[move - 1]?.name ?? 'that move';
}

/** Says what one Pokémon's part of a Showdown choice does. */
export function describeChoice(observer: Observer, request: Protocol.Request, slot: number, choice: string): string {
  const [word, ...rest] = choice.split(' ');
  const number = Number(rest[0]);
  if (word === 'switch' || word === 'team') {
    const name = request.side?.pokemon[number - 1]?.name ?? '';
    if (word === 'team') return name;
    const reviving = request.requestType === 'switch' && request.side.pokemon[slot]?.reviving;
    return reviving ? `revive ${name}` : `switch to ${name}`;
  }
  if (word !== 'move') return 'no action';
  const location = rest.slice(1).find(part => /^[+-]?\d$/.test(part));
  const aim = location === undefined ? '' : ` at ${targetName(observer, Number(location))}`;
  const boost = rest.includes('terastallize') ? 'Terastallize, ' : rest.includes('mega') ? 'Mega Evolve, ' : '';
  return `${boost}${moveName(request, slot, number)}${aim}`;
}

function targetName(observer: Observer, location: number): string {
  const pokemon = pokemonAt(observer, location);
  if (!pokemon) return 'an empty place';
  return location > 0 ? `foe ${pokemon.name}` : pokemon.name;
}
