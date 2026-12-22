import type {Move, TypeName} from '@pkmn/data';
import type {Pokemon} from '@pkmn/client';

import {byId, element} from './dom';
import {boosts, effects, hpText, STATUS} from './labels';
import {TYPE_COLOURS} from './palette';

const TARGETS: Partial<Record<Move['target'], string>> = {
  adjacentAlly: 'Your partner',
  adjacentAllyOrSelf: 'Itself or your partner',
  adjacentFoe: 'One foe',
  all: 'The whole field',
  allAdjacent: 'Everyone else, partner included',
  allAdjacentFoes: 'Both foes',
  allies: 'Your side',
  allySide: 'Your side',
  allyTeam: 'Your team',
  any: 'Any one Pokémon',
  foeSide: "The foes' side",
  normal: 'Any one Pokémon',
  randomNormal: 'A random foe',
  scripted: 'Whoever hit it last',
  self: 'Itself',
};

/** Shows `build()` next to `node` while the pointer or the focus is on it. */
export function attachDetails(node: HTMLElement, build: () => Node[]): void {
  const show = () => {
    const panel = byId('details');
    panel.replaceChildren(...build());
    panel.hidden = false;
    const anchor = node.getBoundingClientRect();
    const size = panel.getBoundingClientRect();
    const left = Math.min(Math.max(8, anchor.left), window.innerWidth - size.width - 8);
    const above = anchor.top - size.height - 8;
    const top = above >= 8 ? above : Math.min(anchor.bottom + 8, window.innerHeight - size.height - 8);
    panel.style.setProperty('left', `${Math.max(8, left)}px`);
    panel.style.setProperty('top', `${Math.max(8, top)}px`);
  };
  node.addEventListener('pointerenter', show);
  node.addEventListener('focusin', show);
  node.addEventListener('pointerleave', hideDetails);
  node.addEventListener('focusout', hideDetails);
}

export function hideDetails(): void {
  byId('details').hidden = true;
}

export function typeBadge(type: TypeName, note?: string): HTMLElement {
  const badge = element('span', {class: 'type', text: note === undefined ? type : `${note} ${type}`});
  badge.style.setProperty('--type', TYPE_COLOURS[type]);
  return badge;
}

function row(term: string, value: string): Node[] {
  return [element('dt', {text: term}), element('dd', {text: value})];
}

export function moveDetails(move: Move, type: TypeName): Node[] {
  const accuracy = move.accuracy === true ? 'Never misses' : `${move.accuracy}%`;
  const power = move.category === 'Status' ? undefined : move.basePower > 0 ? String(move.basePower) : 'Varies';
  return [
    element('strong', {text: move.name}),
    element('p', {class: 'badges'}, [typeBadge(type), element('span', {text: move.category})]),
    element('dl', {}, [
      ...(power === undefined ? [] : row('Power', power)),
      ...row('Accuracy', accuracy),
      ...(move.priority ? row('Priority', move.priority > 0 ? `+${move.priority}` : String(move.priority)) : []),
      ...row('Hits', TARGETS[move.target] ?? move.target),
    ]),
    element('p', {text: move.shortDesc || move.desc}),
  ];
}

export function pokemonDetails(pokemon: Pokemon, own: boolean): Node[] {
  const {gen} = pokemon.side.battle;
  const species = pokemon.species;
  const ability = gen.abilities.get(pokemon.ability)?.name;
  const item = gen.items.get(pokemon.item)?.name;
  const teraType = gen.types.get(pokemon.canTerastallize ?? '')?.name;
  const lost = gen.items.get(pokemon.lastItem)?.name;
  const facts = [...row('HP', hpText(pokemon, own))];
  if (pokemon.status) facts.push(...row('Status', STATUS[pokemon.status].name));
  if (ability !== undefined) facts.push(...row('Ability', ability));
  else facts.push(...row('Ability', `One of ${Object.values(species.abilities).join(', ')}`));
  if (item !== undefined) facts.push(...row('Item', item));
  else if (lost !== undefined) facts.push(...row('Item', `None (${lost} ${pokemon.lastItemEffect || 'gone'})`));
  else facts.push(...row('Item', own ? 'None' : 'Not revealed'));
  const stats = own ? requestStats(pokemon) : undefined;
  if (stats !== undefined) facts.push(...row('Stats', stats));
  const changes = [...boosts(pokemon).map(boost => boost.text), ...effects(pokemon)];
  if (changes.length) facts.push(...row('Now', changes.join(', ')));
  const moves = pokemon.moves.map(id => gen.moves.get(id)?.name ?? id);
  facts.push(...row(own ? 'Moves' : 'Seen moves', moves.join(', ') || 'None yet'));
  return [
    element('strong', {text: `${pokemon.speciesForme}, level ${pokemon.level}`}),
    element('p', {class: 'badges'}, [
      ...pokemon.types.map(type => typeBadge(type)),
      ...(own && teraType ? [typeBadge(teraType, 'Tera')] : []),
    ]),
    element('dl', {}, facts),
  ];
}

function requestStats(pokemon: Pokemon): string | undefined {
  const listed = pokemon.side.battle.request?.side?.pokemon.find(({ident}) => ident === pokemon.originalIdent);
  if (!listed) return undefined;
  const {atk, def, spa, spd, spe} = listed.stats;
  return `Atk ${atk}, Def ${def}, SpA ${spa}, SpD ${spd}, Spe ${spe}`;
}
