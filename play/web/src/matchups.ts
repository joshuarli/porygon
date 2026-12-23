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
const SET_DAMAGE = new Set([
  'comeuppance', 'counter', 'endeavor', 'finalgambit', 'metalburst', 'mirrorcoat', 'naturesmadness', 'nightshade', 'ruination',
  'seismictoss', 'superfang',
]);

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
    case 'revelationdance': case 'judgment': case 'multiattack':
      return user.types[0];
  }
  const forme = FORME_MOVES.get(move.id)?.find(([name]) => user.speciesForme.includes(name));
  if (forme) return forme[1];
  const ability: string = user.effectiveAbility();
  if (ability === 'liquidvoice' && move.flags.sound) return 'Water';
  return (move.type === 'Normal' ? NORMAL_MOVES_BECOME.get(ability) : undefined) ?? move.type;
}

/** How a damaging move of type `type` fares against `target`, from what the player knows. */
export function matchup(move: Move, type: TypeName, user: Pokemon, target: Pokemon): Matchup {
  const {gen} = target.side.battle;
  const ability: string = target.effectiveAbility();
  if (ABSORBED.get(ability) === type) return {factor: 0, because: gen.abilities.get(ability)?.name ?? ability};
  if (type === 'Stellar') return {factor: target.isTerastallized ? 2 : 1};
  let types: TypeName[] = target.addedType ? [...target.types, target.addedType] : [...target.types];
  if (type === 'Ground') {
    if (!target.isGrounded() && move.id !== 'thousandarrows') return {factor: 0, because: 'it is off the ground'};
    types = types.filter(name => name !== 'Flying');
  }
  const seesGhosts = ['scrappy', 'mindseye'].includes(user.effectiveAbility());
  if (seesGhosts && (type === 'Normal' || type === 'Fighting')) types = types.filter(name => name !== 'Ghost');
  let factor = gen.types.totalEffectiveness(type, types);
  if (factor === 0) return {factor};
  if (SET_DAMAGE.has(move.id)) return {factor: 1, because: 'its damage does not depend on types'};
  if (move.id === 'freezedry' && types.includes('Water')) factor *= 4;
  if (move.id === 'flyingpress') factor *= gen.types.totalEffectiveness('Flying', types);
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
