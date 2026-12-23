import type {Battle} from '@pkmn/client';
import type {BoostID, StatusName} from '@pkmn/data';

/** Something the page shows as a short tag, with the rule behind it. */
export interface Term {
  name: string;
  about: string;
}

type WeatherName = NonNullable<Battle['field']['weather']>;
type TerrainName = NonNullable<Battle['field']['terrain']>;

export const STATUS: Record<StatusName, Term & {short: string}> = {
  brn: {short: 'BRN', name: 'Burned', about: 'Loses 1/16 of its HP every turn. Its physical attacks do half damage.'},
  par: {short: 'PAR', name: 'Paralyzed', about: 'Its Speed is halved, and one turn in four it cannot move.'},
  slp: {short: 'SLP', name: 'Asleep', about: 'It cannot move. It wakes up after one to three turns.'},
  frz: {short: 'FRZ', name: 'Frozen', about: 'It cannot move. Each turn it thaws with a chance of 20%, and a Fire attack thaws it at once.'},
  psn: {short: 'PSN', name: 'Poisoned', about: 'Loses 1/8 of its HP every turn.'},
  tox: {
    short: 'TOX',
    name: 'Badly poisoned',
    about: 'Loses 1/16 of its HP on the first turn and 1/16 more on each turn after that. Switching out starts the count again.',
  },
};

export const WEATHER: Record<WeatherName, string> = {
  'Sun': 'Fire attacks do 1.5 times the damage and Water attacks half. Nobody can be frozen.',
  'Rain': 'Water attacks do 1.5 times the damage and Fire attacks half. Thunder and Hurricane never miss.',
  'Sand': 'Everyone except Rock, Ground and Steel types loses 1/16 of their HP every turn. Rock types have 1.5 times the Sp. Def.',
  'Snow': 'Ice types have 1.5 times the Defense. Blizzard never misses.',
  'Hail': 'Everyone except Ice types loses 1/16 of their HP every turn. Blizzard never misses.',
  'Harsh Sunshine': 'Fire attacks do 1.5 times the damage. Water attacks fail.',
  'Heavy Rain': 'Water attacks do 1.5 times the damage. Fire attacks fail.',
  'Strong Winds': 'Flying types lose their weaknesses to Electric, Ice and Rock.',
};

const GROUNDED = 'It only affects Pokémon on the ground, not Flying types or Pokémon with Levitate.';

export const TERRAIN: Record<TerrainName, string> = {
  Electric: `Electric attacks are 30% stronger and nobody can fall asleep. ${GROUNDED}`,
  Grassy: `Grass attacks are 30% stronger and everyone regains 1/16 of their HP every turn. Earthquake and Bulldoze do half damage. ${GROUNDED}`,
  Psychic: `Psychic attacks are 30% stronger, and moves with raised priority fail against others. ${GROUNDED}`,
  Misty: `Dragon attacks do half damage, and nobody can be confused or get a status condition. ${GROUNDED}`,
};

export const SIDE_CONDITIONS = new Map([
  ['stealthrock', 'Pokémon switching in on this side lose 1/8 of their HP. The loss is larger or smaller by how weak they are to Rock.'],
  ['spikes', 'Pokémon on the ground lose HP when they switch in on this side: 1/8, 1/6 or 1/4 for one, two or three layers.'],
  ['toxicspikes', 'Pokémon on the ground are poisoned when they switch in on this side, badly with two layers. A Poison type on the ground clears them.'],
  ['stickyweb', 'Pokémon on the ground lose one stage of Speed when they switch in on this side.'],
  ['reflect', 'Physical attacks do less damage to this side: half in singles, two thirds in doubles.'],
  ['lightscreen', 'Special attacks do less damage to this side: half in singles, two thirds in doubles.'],
  ['auroraveil', 'All attacks do less damage to this side: half in singles, two thirds in doubles.'],
  ['tailwind', 'Everyone on this side has twice the Speed.'],
  ['safeguard', 'Foes cannot confuse anyone on this side or give them a status condition.'],
  ['mist', 'Foes cannot lower the stats of anyone on this side.'],
]);

export const STATS: readonly {id: BoostID; short: string; name: string}[] = [
  {id: 'atk', short: 'Atk', name: 'Attack'},
  {id: 'def', short: 'Def', name: 'Defense'},
  {id: 'spa', short: 'SpA', name: 'Special Attack'},
  {id: 'spd', short: 'SpD', name: 'Special Defense'},
  {id: 'spe', short: 'Spe', name: 'Speed'},
  {id: 'accuracy', short: 'Acc', name: 'Accuracy'},
  {id: 'evasion', short: 'Eva', name: 'Evasion'},
];

const DRAWS_MOVES = "Foes' moves with a single target hit it this turn.";
const PERISHING = 'It faints when the count reaches zero, unless it switches out first.';
const STOCKPILED = 'Its Defense and Special Defense are raised. Spit Up or Swallow uses the stock.';

export const EFFECTS = new Map<string, Term>([
  ['airballoon', {name: 'Balloon', about: 'Ground attacks miss it until another attack pops the balloon.'}],
  ['aquaring', {name: 'Aqua Ring', about: 'Regains 1/16 of its HP every turn.'}],
  ['attract', {name: 'Infatuated', about: 'Half the time it cannot move, as long as the Pokémon it fell for stays in battle.'}],
  ['charge', {name: 'Charged', about: 'Its next Electric attack does double damage.'}],
  ['commanded', {name: 'Commanded', about: 'Its partner is in its mouth. Its stats are raised and it cannot switch out.'}],
  ['commanding', {name: 'Commanding', about: "It is in its partner's mouth, where it cannot act and nothing can hit it."}],
  ['confusion', {name: 'Confused', about: 'One time in three it hits itself instead of moving. This wears off after a few turns.'}],
  ['curse', {name: 'Cursed', about: 'Loses 1/4 of its HP every turn until it switches out.'}],
  ['destinybond', {name: 'Destiny Bond', about: 'If a foe makes it faint before its next move, that foe faints too.'}],
  ['disable', {name: 'Disabled move', about: 'It cannot use one of its moves for a few turns.'}],
  ['dragoncheer', {name: 'Dragon Cheer', about: 'It lands critical hits more often, and Dragon types more often still.'}],
  ['encore', {name: 'Encore', about: 'It has to repeat its last move for a few turns.'}],
  ['endure', {name: 'Endure', about: 'Attacks leave it with at least 1 HP this turn.'}],
  ['flashfire', {name: 'Flash Fire', about: 'Its Fire attacks do 1.5 times the damage.'}],
  ['focusenergy', {name: 'Focus Energy', about: 'It lands critical hits much more often.'}],
  ['followme', {name: 'Follow Me', about: DRAWS_MOVES}],
  ['gastroacid', {name: 'No ability', about: 'Its ability has no effect until it switches out.'}],
  ['glaiverush', {name: 'Glaive Rush', about: 'Until its next move, attacks never miss it and do double damage.'}],
  ['healblock', {name: 'Heal Block', about: 'It cannot regain HP for a few turns.'}],
  ['helpinghand', {name: 'Helping Hand', about: 'Its attack does 1.5 times the damage this turn.'}],
  ['imprison', {name: 'Imprison', about: 'Its foes cannot use any move that it knows too.'}],
  ['ingrain', {name: 'Ingrain', about: 'Regains 1/16 of its HP every turn but cannot switch out.'}],
  ['leechseed', {name: 'Leech Seed', about: 'Loses 1/8 of its HP every turn, and a foe regains that much. Switching out ends it.'}],
  ['magnetrise', {name: 'Magnet Rise', about: 'Ground attacks miss it for five turns.'}],
  ['mustrecharge', {name: 'Recharging', about: 'It cannot act on its next turn.'}],
  ['noretreat', {name: 'No Retreat', about: 'All its stats went up, but it cannot switch out.'}],
  ['octolock', {name: 'Octolock', about: 'It cannot switch out, and its Defense and Special Defense drop every turn.'}],
  ['partiallytrapped', {name: 'Trapped', about: 'It cannot switch out and loses HP every turn, for a few turns.'}],
  ['perish0', {name: 'Perish 0', about: PERISHING}],
  ['perish1', {name: 'Perish 1', about: PERISHING}],
  ['perish2', {name: 'Perish 2', about: PERISHING}],
  ['perish3', {name: 'Perish 3', about: PERISHING}],
  ['protect', {name: 'Protected', about: 'Most moves cannot hit it this turn.'}],
  ['protosynthesis', {name: 'Protosynthesis', about: 'Its best stat is raised: Speed by 50%, any other by 30%.'}],
  ['quarkdrive', {name: 'Quark Drive', about: 'Its best stat is raised: Speed by 50%, any other by 30%.'}],
  ['ragepowder', {name: 'Rage Powder', about: `${DRAWS_MOVES} Grass types ignore it.`}],
  ['saltcure', {name: 'Salt Cure', about: 'Loses 1/8 of its HP every turn, or 1/4 if it is a Water or Steel type.'}],
  ['slowstart', {name: 'Slow Start', about: 'Its Attack and Speed are halved for its first five turns.'}],
  ['smackdown', {name: 'Grounded', about: 'Ground attacks can hit it.'}],
  ['spotlight', {name: 'Spotlight', about: DRAWS_MOVES}],
  ['stockpile1', {name: 'Stockpile 1', about: STOCKPILED}],
  ['stockpile2', {name: 'Stockpile 2', about: STOCKPILED}],
  ['stockpile3', {name: 'Stockpile 3', about: STOCKPILED}],
  ['substitute', {name: 'Substitute', about: 'A decoy takes the hits until it breaks.'}],
  ['supremeoverlord', {name: 'Supreme Overlord', about: 'Its attacks are 10% stronger for each teammate that had fainted when it came in.'}],
  ['syrupbomb', {name: 'Syrup Bomb', about: 'Its Speed drops every turn for three turns.'}],
  ['tarshot', {name: 'Tar Shot', about: 'Fire attacks do double damage to it.'}],
  ['taunt', {name: 'Taunted', about: 'It can only use attacks for a few turns.'}],
  ['throatchop', {name: 'Throat Chop', about: 'It cannot use sound moves for two turns.'}],
  ['torment', {name: 'Tormented', about: 'It cannot use the same move twice in a row.'}],
  ['transform', {name: 'Transformed', about: 'It copied the looks, stats, stat changes and moves of another Pokémon.'}],
  ['typechange', {name: 'Type changed', about: 'It does not have the usual types of its species now.'}],
  ['yawn', {name: 'Drowsy', about: 'It falls asleep at the end of the next turn, unless it switches out.'}],
  ['zenmode', {name: 'Zen Mode', about: 'It changed its form because its HP is low.'}],
]);
