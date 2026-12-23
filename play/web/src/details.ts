import type {Battle, Pokemon} from '@pkmn/client';
import type {Ability, Item, Move, TypeName} from '@pkmn/data';

import {element} from './dom';
import {STATS, STATUS, type Term} from './glossary';
import {boosts, effects, hpText} from './labels';
import {defences, defendingTypes, matchup, timesText} from './matchups';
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
const TARGETS_IN_SINGLES: Partial<Record<Move['target'], string>> = {
  adjacentFoe: 'The foe',
  allAdjacent: 'The foe',
  allAdjacentFoes: 'The foe',
  any: 'The foe',
  foeSide: "The foe's side",
  normal: 'The foe',
  randomNormal: 'The foe',
};
const CATEGORIES: Record<Move['category'], string> = {
  Physical: 'Physical: uses Attack against Defense',
  Special: 'Special: uses Special Attack against Special Defense',
  Status: 'Status: does no direct damage',
};
const BASE_STATS = ['hp', 'atk', 'def', 'spa', 'spd', 'spe'] as const;

export function text(title: string, ...paragraphs: readonly string[]): Node[] {
  return [element('strong', {text: title}), ...paragraphs.map(paragraph => element('p', {text: paragraph}))];
}

export function termDetails({name, about}: Term): Node[] {
  return text(name, about);
}

export function typeBadge(type: TypeName, note?: string): HTMLElement {
  const badge = element('span', {class: 'type', text: note === undefined ? type : `${note} ${type}`});
  badge.style.setProperty('--type', TYPE_COLOURS[type]);
  return badge;
}

function row(term: string, ...value: readonly (Node | string)[]): Node[] {
  return [element('dt', {text: term}), element('dd', {}, value)];
}

function defenceRows(battle: Battle, types: readonly TypeName[]): Node[] {
  return defences(battle, types).flatMap(({factor, types: names}) =>
    row(factor === 0 ? 'Immune to' : `Takes ${timesText(factor)}`, element('span', {class: 'badges'}, names.map(name => typeBadge(name)))));
}

export function typeDetails(battle: Battle, types: readonly TypeName[]): Node[] {
  return [
    element('strong', {text: `${types.join(' and ')} type`}),
    element('dl', {}, defenceRows(battle, types)),
    element('p', {text: 'Attacks of the types listed do that many times the damage. All others do normal damage.'}),
  ];
}

export function matchupText(move: Move, type: TypeName, user: Pokemon, target: Pokemon): string {
  const {factor, because} = matchup(move, type, user, target);
  const verdict = factor === 0 ? 'no effect'
    : factor > 1 ? `${timesText(factor)}, super effective`
    : factor < 1 ? `${timesText(factor)}, not very effective`
    : 'normal damage';
  return because === undefined ? verdict : `${verdict} (${because})`;
}

/** What a move does. With `use`, also how it fares for that Pokémon against the foes in battle. */
export function moveDetails(
  move: Move,
  type: TypeName,
  battle: Battle,
  use?: {user: Pokemon; foes: readonly Pokemon[]; tera: TypeName | undefined},
): Node[] {
  const single = battle.gameType === 'singles';
  const damaging = move.category !== 'Status';
  const spread = !single && damaging && (move.target === 'allAdjacent' || move.target === 'allAdjacentFoes');
  const hits = (single ? TARGETS_IN_SINGLES[move.target] : undefined) ?? TARGETS[move.target] ?? move.target;
  const facts = [
    ...(damaging ? row('Power', move.basePower > 0 ? String(move.basePower) : 'Varies') : []),
    ...row('Accuracy', move.accuracy === true ? 'Never misses' : `${move.accuracy}%`),
    ...(move.priority ? row('Priority', move.priority > 0
      ? `+${move.priority}, goes before ordinary moves`
      : `−${-move.priority}, goes after ordinary moves`) : []),
    ...row('Hits', spread ? `${hits}, for ¾ damage each while there are several` : hits),
    ...(move.flags.contact ? row('Contact', 'Yes, so it can set off abilities and items that punish touching') : []),
  ];
  if (use && damaging) {
    if (use.user.types.includes(type) || use.tera === type) facts.push(...row('Own type', 'At least 1.5 times the damage, because its user has this type'));
    for (const foe of use.foes) facts.push(...row(`On ${foe.name}`, matchupText(move, type, use.user, foe)));
  }
  return [
    element('strong', {text: move.name}),
    element('p', {class: 'badges'}, [typeBadge(type), element('span', {text: CATEGORIES[move.category]})]),
    element('p', {text: move.shortDesc || move.desc}),
    element('dl', {}, facts),
  ];
}

export function teraDetails(battle: Battle, name: string, type: TypeName): Node[] {
  const title = `Terastallize to ${type}`;
  const once = 'One Pokémon on each team can do this, once per battle, along with a move. It lasts until that Pokémon faints.';
  if (type === 'Stellar') {
    return text(title, `${name} keeps its own types when it is hit. Its first attack of each type is stronger.`, once);
  }
  return [
    ...text(title, `${name} becomes a pure ${type} type. Its ${type} attacks get stronger, and attacks of its old types keep their bonus.`, once),
    element('dl', {}, defenceRows(battle, [type])),
  ];
}

function named(entry: Ability | Item): (Node | string)[] {
  return [element('b', {text: entry.name}), ` ${entry.shortDesc || entry.desc}`];
}

export function pokemonDetails(pokemon: Pokemon, own: boolean): Node[] {
  const {battle} = pokemon.side;
  const {gen} = battle;
  const {species} = pokemon;
  const ability = gen.abilities.get(pokemon.ability);
  const item = gen.items.get(pokemon.item);
  const lost = gen.items.get(pokemon.lastItem)?.name;
  const teraType = gen.types.get(pokemon.canTerastallize ?? '')?.name;
  const facts = [...row('HP', hpText(pokemon, own))];
  if (pokemon.status) facts.push(...row('Status', element('b', {text: STATUS[pokemon.status].name}), ` ${STATUS[pokemon.status].about}`));
  facts.push(...row('Ability', ...(ability ? named(ability) : [`Not revealed. One of ${Object.values(species.abilities).join(', ')}`])));
  if (item) facts.push(...row('Item', ...named(item)));
  else if (lost !== undefined) facts.push(...row('Item', `None (${lost} ${pokemon.lastItemEffect || 'gone'})`));
  else facts.push(...row('Item', own ? 'None' : 'Not revealed'));
  const stats = own ? requestStats(pokemon) : undefined;
  if (stats !== undefined) facts.push(...row('Stats', stats));
  else facts.push(...row('Base stats', BASE_STATS.map(id => `${id === 'hp' ? 'HP' : statName(id)} ${species.baseStats[id]}`).join(', ')));
  const changes = [...boosts(pokemon).map(boost => boost.text), ...effects(pokemon).map(effect => effect.name)];
  if (changes.length) facts.push(...row('Now', changes.join(', ')));
  const types = defendingTypes(pokemon);
  facts.push(...defenceRows(battle, types));
  const moves = pokemon.moves.map(id => gen.moves.get(id)?.name ?? id);
  facts.push(...row(own ? 'Moves' : 'Seen moves', moves.join(', ') || 'None yet'));
  return [
    element('strong', {text: `${pokemon.speciesForme}, level ${pokemon.level}`}),
    element('p', {class: 'badges'}, [
      ...types.map(type => typeBadge(type)),
      ...(own && teraType ? [typeBadge(teraType, 'Tera')] : []),
    ]),
    element('dl', {}, facts),
  ];
}

function statName(id: Exclude<(typeof BASE_STATS)[number], 'hp'>): string {
  return STATS.find(stat => stat.id === id)?.short ?? id;
}

function requestStats(pokemon: Pokemon): string | undefined {
  const listed = pokemon.side.battle.request?.side?.pokemon.find(({ident}) => ident === pokemon.originalIdent);
  if (!listed) return undefined;
  const {atk, def, spa, spd, spe} = listed.stats;
  return `Atk ${atk}, Def ${def}, SpA ${spa}, SpD ${spd}, Spe ${spe}`;
}
