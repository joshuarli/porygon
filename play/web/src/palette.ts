import type {TypeName} from '@pkmn/data';

export const TYPE_COLOURS: Record<TypeName, string> = {
  Normal: '#8b8f86',
  Fire: '#dd5a2b',
  Water: '#2f78d0',
  Electric: '#d9a50b',
  Grass: '#3f9446',
  Ice: '#4aa9bd',
  Fighting: '#b8393f',
  Poison: '#8f4bb0',
  Ground: '#a9753a',
  Flying: '#6d8bd6',
  Psychic: '#d8487f',
  Bug: '#7d9422',
  Rock: '#97834b',
  Ghost: '#625092',
  Dragon: '#4a55c8',
  Dark: '#4d4650',
  Steel: '#5f8496',
  Fairy: '#c866b4',
  Stellar: '#3b8f93',
  '???': '#6f7a80',
};

type Channels = [number, number, number];

function channels(hex: string): Channels {
  const value = Number.parseInt(hex.slice(1), 16);
  return [value >> 16, (value >> 8) & 255, value & 255];
}

/** Moves a colour towards white for a positive amount and towards navy for a negative one. */
export function shade(hex: string, amount: number): string {
  const target: Channels = amount > 0 ? [255, 255, 255] : [22, 30, 66];
  const share = Math.min(1, Math.abs(amount));
  const mixed = channels(hex).map((channel, index) =>
    Math.round(channel + ((target[index] ?? 0) - channel) * share));
  return `#${mixed.map(channel => channel.toString(16).padStart(2, '0')).join('')}`;
}
