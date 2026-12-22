import type {MoveTarget} from '@pkmn/data';

export interface TargetSlot {
  /** Showdown's target location: positive for foes, negative for your own side. */
  location: number;
  side: 'foe' | 'own';
  slot: number;
}

function near(slot: number, from: number): boolean {
  return Math.abs(slot - from) <= 1;
}

/** Every slot the user in slot `user` may aim a move at, left to right as the arena shows them. */
export function targetSlots(target: MoveTarget, user: number, activePerSide: number): TargetSlot[] {
  const slots = Array.from({length: activePerSide}, (_, slot) => slot);
  const mirrored = activePerSide - 1 - user;
  const foes = slots
    .filter(slot => target === 'any' || near(slot, mirrored) || activePerSide === 2)
    .map((slot): TargetSlot => ({location: slot + 1, side: 'foe', slot}))
    .toReversed();
  const partners = slots
    .filter(slot => slot !== user && (target === 'any' || near(slot, user)))
    .map((slot): TargetSlot => ({location: -(slot + 1), side: 'own', slot}));
  switch (target) {
    case 'normal': case 'any':
      return [...foes, ...partners];
    case 'adjacentFoe':
      return foes;
    case 'adjacentAlly':
      return partners;
    case 'adjacentAllyOrSelf':
      return [...partners, {location: -(user + 1), side: 'own' as const, slot: user}].toSorted((a, b) => a.slot - b.slot);
    default:
      return [];
  }
}
