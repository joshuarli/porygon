import type {Battle, Pokemon} from '@pkmn/client';
import type {Move, TypeName} from '@pkmn/data';

export interface Matchup {
  factor: number;
  /** What decides it when the types do not. */
  because?: string;
}

const WEATHER_BALL: Partial<Record<NonNullable<Battle['field']['weather']>, TypeName>> = {
  'Sun': 'Fire',
  'Harsh Sunshine': 'Fire',
  'Rain': 'Water',
  'Heavy Rain': 'Water',
  'Sand': 'Rock',
  'Snow': 'Ice',
  'Hail': 'Ice',
};
const NORMAL_MOVES_BECOME = new Map<string, TypeName>([
  ['aerilate', 'Flying'], ['galvanize', 'Electric'], ['pixilate', 'Fairy'], ['refrigerate', 'Ice'],
]);
const FORME_MOVES = new Map<string, readonly [forme: string, type: TypeName][]>([
  ['ivycudgel', [['Wellspring', 'Water'], ['Hearthflame', 'Fire'], ['Cornerstone', 'Rock']]],
  ['ragingbull', [['Combat', 'Fighting'], ['Blaze', 'Fire'], ['Aqua', 'Water']]],
  ['aurawheel', [['Hangry', 'Dark']]],
  ['terastarstorm', [['Stellar', 'Stellar']]],
]);
const ABSORBED = new Map<string, TypeName>([
  ['dryskin', 'Water'], ['stormdrain', 'Water'], ['waterabsorb', 'Water'],
  ['lightningrod', 'Electric'], ['motordrive', 'Electric'], ['voltabsorb', 'Electric'],
  ['flashfire', 'Fire'], ['wellbakedbody', 'Fire'],
  ['eartheater', 'Ground'], ['sapsipper', 'Grass'],
]);
const PLATED = new Set<string>(['multitype', 'rkssystem']);
const IGNORES_ABILITIES = new Set<string>(['moldbreaker', 'teravolt', 'turboblaze']);
const SET_DAMAGE = new Set([
  'comeuppance', 'counter', 'endeavor', 'finalgambit', 'metalburst', 'mirrorcoat', 'naturesmadness', 'nightshade', 'ruination',
  'seismictoss', 'superfang',
]);

/** The types that decide how attacks fare against `pokemon`. */
export function defendingTypes({types, addedType, isTerastallized}: Pokemon): TypeName[] {
  return addedType && !isTerastallized ? [...types, addedType] : [...types];
}

/** The type `move` has now. `tera` is the type its user has, or is about to take, by Terastallizing. */
export function moveType(move: Move, user: Pokemon, tera: TypeName | undefined): TypeName {
  const {field} = user.side.battle;
  const id: string = move.id;
  switch (id) {
    case 'terablast':
      if (tera !== undefined) return tera;
      break;
    case 'weatherball':
      return (field.weather && WEATHER_BALL[field.weather]) ?? move.type;
    case 'terrainpulse':
      if (!field.terrain || !user.isGrounded()) return move.type;
      return field.terrain === 'Grassy' ? 'Grass' : field.terrain === 'Misty' ? 'Fairy' : field.terrain;
    case 'revelationdance':
      return user.types[0];
    case 'judgment': case 'multiattack':
      return PLATED.has(user.effectiveAbility()) ? user.species.types[0] : move.type;
  }
  const forme = FORME_MOVES.get(move.id)?.find(([name]) => user.speciesForme.includes(name));
  if (forme) return forme[1];
  const ability: string = user.effectiveAbility();
  if (ability === 'liquidvoice' && move.flags.sound) return 'Water';
  return (move.type === 'Normal' ? NORMAL_MOVES_BECOME.get(ability) : undefined) ?? move.type;
}

/** The ability of `target` that `user` has to deal with. A species with only one gives it away. */
function facedAbility(user: Pokemon, target: Pokemon): string {
  if (IGNORES_ABILITIES.has(user.effectiveAbility())) return '';
  const {gen} = target.side.battle;
  const possible = Object.values(target.species.abilities);
  if (target.ability || possible.length !== 1) return target.effectiveAbility();
  return gen.abilities.get(possible[0] ?? '')?.id ?? '';
}

function floats(ability: string, target: Pokemon): boolean {
  if (target.effectiveAbility() === 'levitate') return ability === 'levitate' && !target.isGrounded();
  const held = 'gravity' in target.side.battle.field.pseudoWeather || target.volatiles['smackdown'] || target.volatiles['ingrain'];
  return !target.isGrounded() || ability === 'levitate' && !held;
}

/** How a damaging move of type `type` fares against `target`, from what the player knows. */
export function matchup(move: Move, type: TypeName, user: Pokemon, target: Pokemon): Matchup {
  const {gen} = target.side.battle;
  const ability = facedAbility(user, target);
  const blocked = ABSORBED.get(ability) === type
    || (ability === 'soundproof' && move.flags.sound) || (ability === 'bulletproof' && move.flags.bullet);
  if (blocked) return {factor: 0, because: gen.abilities.get(ability)?.name ?? ability};
  if (type === 'Stellar') return {factor: target.isTerastallized ? 2 : 1};
  let types = defendingTypes(target);
  if (type === 'Ground') {
    if (floats(ability, target) && move.id !== 'thousandarrows') return {factor: 0, because: 'it is off the ground'};
    types = types.filter(name => name !== 'Flying');
  }
  const seesGhosts = ['scrappy', 'mindseye'].includes(user.effectiveAbility());
  if (seesGhosts && (type === 'Normal' || type === 'Fighting')) types = types.filter(name => name !== 'Ghost');
  let factor = gen.types.totalEffectiveness(type, types);
  if (factor === 0) return {factor};
  if (SET_DAMAGE.has(move.id)) return {factor: 1, because: 'its damage does not depend on types'};
  if (move.id === 'freezedry' && types.includes('Water')) factor *= 4;
  if (move.id === 'flyingpress') factor *= gen.types.totalEffectiveness('Flying', types);
  if (ability === 'terashell' && target.hp === target.maxhp) return {factor: 0.5, because: 'Tera Shell at full health'};
  return {factor};
}

/** Attacking types by how much damage they do to a Pokémon of `types`, strongest first. Ordinary ones are left out. */
export function defences(battle: Battle, types: readonly TypeName[]): {factor: number; types: TypeName[]}[] {
  const groups = new Map<number, TypeName[]>();
  for (const {name} of battle.gen.types) {
    if (name === 'Stellar' || name === '???') continue;
    const factor = battle.gen.types.totalEffectiveness(name, [...types]);
    if (factor !== 1) groups.set(factor, [...(groups.get(factor) ?? []), name]);
  }
  return [...groups].map(([factor, names]) => ({factor, types: names})).toSorted((a, b) => b.factor - a.factor);
}

export function timesText(factor: number): string {
  return `×${factor === 0.5 ? '½' : factor === 0.25 ? '¼' : factor === 0.125 ? '⅛' : factor}`;
}
