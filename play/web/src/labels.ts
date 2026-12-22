import type {Pokemon, Side} from '@pkmn/client';
import type {BoostID, StatusName} from '@pkmn/data';

export const STATUS: Record<StatusName, {short: string; name: string}> = {
  brn: {short: 'BRN', name: 'Burned'},
  par: {short: 'PAR', name: 'Paralyzed'},
  slp: {short: 'SLP', name: 'Asleep'},
  frz: {short: 'FRZ', name: 'Frozen'},
  psn: {short: 'PSN', name: 'Poisoned'},
  tox: {short: 'TOX', name: 'Badly poisoned'},
};

const BOOSTS: readonly [BoostID, string][] = [
  ['atk', 'Atk'], ['def', 'Def'], ['spa', 'SpA'], ['spd', 'SpD'], ['spe', 'Spe'], ['accuracy', 'Acc'], ['evasion', 'Eva'],
];

const EFFECTS = new Map([
  ['airballoon', 'Balloon'],
  ['aquaring', 'Aqua Ring'],
  ['attract', 'Infatuated'],
  ['charge', 'Charged'],
  ['commanded', 'Commanded'],
  ['commanding', 'Commanding'],
  ['confusion', 'Confused'],
  ['curse', 'Cursed'],
  ['destinybond', 'Destiny Bond'],
  ['disable', 'Disabled move'],
  ['dragoncheer', 'Dragon Cheer'],
  ['encore', 'Encore'],
  ['endure', 'Endure'],
  ['flashfire', 'Flash Fire'],
  ['focusenergy', 'Focus Energy'],
  ['followme', 'Follow Me'],
  ['gastroacid', 'No ability'],
  ['glaiverush', 'Glaive Rush'],
  ['healblock', 'Heal Block'],
  ['helpinghand', 'Helping Hand'],
  ['imprison', 'Imprison'],
  ['ingrain', 'Ingrain'],
  ['leechseed', 'Leech Seed'],
  ['magnetrise', 'Magnet Rise'],
  ['mustrecharge', 'Recharging'],
  ['noretreat', 'No Retreat'],
  ['octolock', 'Octolock'],
  ['partiallytrapped', 'Trapped'],
  ['perish0', 'Perish 0'],
  ['perish1', 'Perish 1'],
  ['perish2', 'Perish 2'],
  ['perish3', 'Perish 3'],
  ['protect', 'Protected'],
  ['protosynthesis', 'Protosynthesis'],
  ['quarkdrive', 'Quark Drive'],
  ['ragepowder', 'Rage Powder'],
  ['saltcure', 'Salt Cure'],
  ['slowstart', 'Slow Start'],
  ['smackdown', 'Grounded'],
  ['spotlight', 'Spotlight'],
  ['stockpile1', 'Stockpile 1'],
  ['stockpile2', 'Stockpile 2'],
  ['stockpile3', 'Stockpile 3'],
  ['substitute', 'Substitute'],
  ['supremeoverlord', 'Supreme Overlord'],
  ['syrupbomb', 'Syrup Bomb'],
  ['tarshot', 'Tar Shot'],
  ['taunt', 'Taunted'],
  ['throatchop', 'Throat Chop'],
  ['torment', 'Tormented'],
  ['transform', 'Transformed'],
  ['typechange', 'Type changed'],
  ['yawn', 'Drowsy'],
  ['zenmode', 'Zen Mode'],
]);

export interface Condition {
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

export function boosts(pokemon: Pokemon): {text: string; raised: boolean}[] {
  const changed = [];
  for (const [stat, label] of BOOSTS) {
    const stage = pokemon.boosts[stat] ?? 0;
    if (stage) changed.push({text: `${label} ${stage > 0 ? '+' : '−'}${Math.abs(stage)}`, raised: stage > 0});
  }
  return changed;
}

export function effects(pokemon: Pokemon): string[] {
  return Object.keys(pokemon.volatiles).flatMap(id => EFFECTS.get(id) ?? []);
}

export function condition(name: string, {minDuration, maxDuration, level = 1}: Condition): string {
  const layers = level > 1 ? ` ×${level}` : '';
  if (minDuration <= 0) return `${name}${layers}`;
  const turns = maxDuration > minDuration ? `${minDuration} to ${maxDuration} turns` : minDuration === 1 ? '1 turn' : `${minDuration} turns`;
  return `${name}${layers}, ${turns}`;
}

export function sideConditions(side: Side): string[] {
  return Object.values(side.sideConditions).map(state => condition(state.name, state));
}
