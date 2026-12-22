import type {Specie, TypeName} from '@pkmn/data';

import {vector} from './dom';
import {shade, TYPE_COLOURS} from './palette';

type Point = readonly [number, number];
type Tone = 'main' | 'accent' | 'shadow' | 'pale';

interface Part {
  tone: Tone;
  points: readonly Point[];
}

/** A body on a 100 by 100 canvas, facing right with its feet near y = 94. */
interface Body {
  parts: Part[];
  eyes: readonly Point[];
  back: Point;
  crown: Point;
}

type Pick = (choices: number) => number;
type Plan = (pick: Pick) => Body;

function round(tone: Tone, x: number, y: number, rx: number, ry: number, corners = 7): Part {
  const points = Array.from({length: corners}, (_, corner): Point => {
    const angle = (corner / corners) * 2 * Math.PI - Math.PI / 2;
    return [x + rx * Math.cos(angle), y + ry * Math.sin(angle)];
  });
  return {tone, points};
}

function limb(tone: Tone, from: Point, to: Point, fromWidth: number, toWidth: number): Part {
  const [dx, dy] = [to[0] - from[0], to[1] - from[1]];
  const length = Math.hypot(dx, dy) || 1;
  const [nx, ny] = [-dy / length, dx / length];
  return {
    tone,
    points: [
      [from[0] + nx * fromWidth, from[1] + ny * fromWidth],
      [to[0] + nx * toWidth, to[1] + ny * toWidth],
      [to[0] - nx * toWidth, to[1] - ny * toWidth],
      [from[0] - nx * fromWidth, from[1] - ny * fromWidth],
    ],
  };
}

const shape = (tone: Tone, ...points: Point[]): Part => ({tone, points});

const quadruped: Plan = pick => {
  const bulk = 14 + pick(3) * 3;
  const ears = [
    [shape('accent', [70, 24], [68, 4], [79, 19]), shape('main', [80, 20], [86, 3], [89, 22])],
    [shape('accent', [68, 28], [56, 16], [74, 20]), shape('main', [84, 20], [92, 8], [92, 26])],
    [limb('pale', [72, 22], [58, 6], 4, 1), limb('pale', [82, 19], [82, 1], 4, 1)],
  ][pick(3)] ?? [];
  return {
    parts: [
      limb('accent', [27, 52], pick(2) ? [8, 30] : [6, 62], 5, pick(2) ? 1 : 7),
      limb('shadow', [40, 60], [42, 92], 6, 4),
      limb('shadow', [66, 60], [70, 92], 6, 4),
      round('main', 49, 56, 27, bulk, 9),
      limb('main', [33, 60], [30, 94], 7, 5),
      limb('main', [60, 60], [60, 94], 7, 5),
      limb('main', [64, 54], [77, 34], 10, 8),
      ...ears,
      round('main', 78, 30, 14, 12, 8),
      limb('pale', [84, 33], [97, 36], 7, 4),
    ],
    eyes: [[83, 27]],
    back: [44, 42],
    crown: [77, 17],
  };
};

const humanoid: Plan = pick => {
  const shoulder = 13 + pick(3) * 3;
  const crest = [
    [shape('accent', [40, 16], [50, -1], [64, 14])],
    [shape('accent', [41, 18], [30, 2], [50, 10]), shape('accent', [55, 10], [72, 1], [64, 18])],
    [limb('accent', [44, 14], [26, 40], 6, 2)],
  ][pick(3)] ?? [];
  return {
    parts: [
      limb('shadow', [50 - shoulder + 2, 42], [24, 64], 6, 4),
      limb('shadow', [45, 64], [38, 94], 8, 6),
      limb('main', [56, 64], [62, 94], 8, 6),
      shape('main', [50 - shoulder, 38], [50, 32], [50 + shoulder, 38], [60, 68], [40, 68]),
      shape('accent', [43, 44], [59, 44], [55, 64], [46, 64]),
      ...crest,
      round('main', 52, 22, 12, 13, 8),
      limb('main', [50 + shoulder - 2, 42], pick(2) ? [84, 40] : [79, 62], 6, 5),
    ],
    eyes: [[56, 21]],
    back: [36, 40],
    crown: [52, 9],
  };
};

const monster: Plan = pick => {
  const girth = 20 + pick(3) * 3;
  const horns = [
    [limb('pale', [58, 16], [46, 2], 4, 1)],
    [limb('pale', [70, 14], [78, -1], 4, 1), limb('pale', [58, 15], [54, 0], 4, 1)],
    [shape('accent', [50, 22], [40, 8], [60, 12]), shape('accent', [44, 34], [30, 24], [48, 24])],
  ][pick(3)] ?? [];
  return {
    parts: [
      limb('main', [38, 72], [6, pick(2) ? 91 : 70], 12, 2),
      limb('shadow', [60, 74], [65, 94], 10, 8),
      round('main', 48, 57, girth, 27, 9),
      round('pale', 55, 62, 12, 19, 7),
      limb('main', [40, 76], [38, 94], 11, 9),
      ...horns,
      limb('main', [54, 38], [62, 24], 12, 10),
      round('main', 63, 23, 15, 12, 8),
      limb('accent', [70, 26], [89, 29], 8, 5),
      limb('main', [60, 48], [79, 56], 5, 3),
    ],
    eyes: [[68, 19]],
    back: [34, 44],
    crown: [62, 11],
  };
};

const bird: Plan = pick => {
  const raised = pick(2) === 1;
  return {
    parts: [
      limb('accent', [32, 62], [5, pick(2) ? 78 : 66], 9, 4),
      limb('shadow', [48, 68], [46, 94], 3, 2),
      limb('shadow', [56, 68], [58, 94], 3, 2),
      shape('shadow', [50, 46], raised ? [58, 4] : [80, 14], [66, 50]),
      round('main', 48, 55, 23, 17, 9),
      round('pale', 58, 60, 11, 11, 7),
      shape('accent', [36, 54], raised ? [18, 6] : [2, 28], raised ? [40, 16] : [22, 20], [62, 48]),
      ...(pick(2) ? [shape('accent', [62, 28], [50, 12], [72, 24])] : []),
      round('main', 69, 36, 11, 11, 8),
      shape('pale', [77, 32], [95, 39], [76, 43]),
    ],
    eyes: [[72, 34]],
    back: [40, 46],
    crown: [67, 25],
  };
};

const bug: Plan = pick => {
  const wide = 18 + pick(3) * 3;
  const legs = [28, 44, 58].flatMap(x => [
    limb('shadow', [x, 64], [x - 8, 80], 3, 2),
    limb('shadow', [x - 8, 80], [x - 5, 94], 2, 1),
  ]);
  return {
    parts: [
      ...legs,
      round('main', 33, 56, wide, 17, 9),
      shape('accent', [22, 42], [44, 42], [40, 54], [26, 54]),
      round('main', 56, 56, 15, 14, 8),
      limb('accent', [72, 42], pick(2) ? [88, 18] : [66, 16], 2, 1),
      limb('accent', [78, 44], [95, 26], 2, 1),
      round('main', 75, 52, 12, 11, 7),
      ...(pick(2) ? [limb('pale', [82, 58], [96, 62], 4, 1)] : []),
    ],
    eyes: [[79, 49]],
    back: [44, 44],
    crown: [74, 42],
  };
};

const swimmer: Plan = pick => {
  const depth = 15 + pick(3) * 4;
  return {
    parts: [
      shape('accent', [30, 54], [4, 34], [12, 55], [4, 76]),
      shape('accent', [38, 44], [46, 44 - depth], [64, 42]),
      round('main', 54, 55, 31, depth, 10),
      round('pale', 60, 62, 20, depth / 2, 7),
      limb('accent', [52, 62], [36, 80], 6, 2),
    ],
    eyes: [[74, 51]],
    back: [48, 42],
    crown: [68, 43],
  };
};

const crystal: Plan = pick => {
  const tilt = pick(3) * 4 - 4;
  return {
    parts: [
      shape('accent', [34, 88], [8, 60], [20, 44], [40, 66]),
      shape('accent', [66, 88], [94, 56], [80, 38], [60, 64]),
      shape('shadow', [42, 92], [26, 30], [38, 14 + tilt], [54, 60]),
      shape('main', [30, 92], [34, 40], [50 + tilt, 8], [68, 36], [70, 92]),
      round('pale', 52, 54, 12, 12, pick(2) ? 6 : 4),
    ],
    eyes: [[48, 52], [57, 52]],
    back: [36, 40],
    crown: [51, 16],
  };
};

const spirit: Plan = pick => {
  const lean = pick(2) ? 6 : -6;
  return {
    parts: [
      limb('accent', [28, 52], [8, 44 + lean], 7, 3),
      limb('accent', [72, 52], [92, 44 - lean], 7, 3),
      shape('main', [18, 88], [24, 42], [50 + lean, 14], [76, 42], [82, 88], [66, 78], [50, 92], [34, 78]),
      shape('pale', [44, 58], [62, 58], [53, 68]),
    ],
    eyes: [[46, 46], [60, 46]],
    back: [32, 42],
    crown: [50 + lean, 18],
  };
};

const plant: Plan = pick => {
  const petals = 5 + pick(3);
  return {
    parts: [
      limb('shadow', [42, 80], [36, 94], 6, 5),
      limb('shadow', [58, 80], [64, 94], 6, 5),
      shape('accent', [38, 66], [8, 52], [16, 74]),
      shape('accent', [62, 66], [92, 52], [84, 74]),
      round('main', 50, 68, 20, 19, 8),
      ...Array.from({length: petals}, (_, petal) => {
        const angle = (petal / petals) * 2 * Math.PI - Math.PI / 2;
        return limb('accent', [51, 34], [51 + 25 * Math.cos(angle), 34 + 25 * Math.sin(angle)], 8, 5);
      }),
      round('main', 51, 34, 15, 14, 8),
    ],
    eyes: [[50, 32], [59, 32]],
    back: [36, 58],
    crown: [51, 14],
  };
};

const sprite: Plan = pick => {
  const reach = 6 + pick(3) * 5;
  return {
    parts: [
      limb('accent', [38, 36], [30, reach], 7, 3),
      limb('accent', [60, 36], [70, reach], 7, 3),
      limb('shadow', [40, 82], [36, 94], 7, 6),
      limb('main', [60, 82], [64, 94], 7, 6),
      round('main', 50, 58, 27, 28, 10),
      round('pale', 54, 70, 15, 13, 7),
      ...(pick(2) ? [limb('accent', [26, 62], [8, 52], 5, 6)] : []),
    ],
    eyes: [[50, 48], [65, 48]],
    back: [32, 48],
    crown: [51, 32],
  };
};

const PLANS_BY_EGG_GROUP: Record<string, Plan> = {
  'Monster': monster,
  'Dragon': monster,
  'Flying': bird,
  'Bug': bug,
  'Water 1': sprite,
  'Water 2': swimmer,
  'Water 3': bug,
  'Field': quadruped,
  'Fairy': sprite,
  'Grass': plant,
  'Human-Like': humanoid,
  'Mineral': crystal,
  'Amorphous': spirit,
  'Ditto': spirit,
};
const UNBRED_PLANS: readonly Plan[] = [quadruped, humanoid, monster];

function planOf(species: Specie, pick: Pick): Plan {
  if (species.types.includes('Flying') && species.eggGroups.includes('Undiscovered')) return bird;
  for (const group of species.eggGroups) {
    const plan = PLANS_BY_EGG_GROUP[group];
    if (plan) return plan;
  }
  return UNBRED_PLANS[pick(UNBRED_PLANS.length)] ?? quadruped;
}

function ornament(type: TypeName | undefined, {back, crown}: Body): Part[] {
  const [x, y] = back;
  const [top, brow] = crown;
  switch (type) {
    case 'Fire':
      return [
        shape('accent', [x - 9, y + 6], [x - 14, y - 16], [x - 2, y - 7], [x + 2, y - 26], [x + 11, y + 4]),
        shape('pale', [x - 3, y + 5], [x + 1, y - 11], [x + 6, y + 4]),
      ];
    case 'Electric':
      return [shape('accent', [x - 4, y + 4], [x - 22, y - 8], [x - 11, y - 10], [x - 25, y - 27], [x + 3, y - 7])];
    case 'Flying': case 'Dragon':
      return [shape('accent', [x - 4, y + 5], [x - 32, y - 24], [x - 12, y - 20], [x - 6, y - 30], [x + 10, y])];
    case 'Ice': case 'Rock': case 'Ground':
      return [
        shape('pale', [x - 14, y + 5], [x - 13, y - 12], [x - 4, y + 2]),
        shape('pale', [x - 5, y + 3], [x + 2, y - 18], [x + 9, y + 3]),
      ];
    case 'Grass': case 'Bug':
      return [
        shape('accent', [top, brow + 5], [top - 17, brow - 5], [top - 5, brow - 10]),
        shape('accent', [top, brow + 5], [top + 5, brow - 13], [top + 15, brow - 4]),
      ];
    case 'Steel': case 'Fighting':
      return [shape('pale', [top - 11, brow + 5], [top - 7, brow - 3], [top + 9, brow - 3], [top + 12, brow + 5])];
    case 'Dark': case 'Poison':
      return [
        shape('shadow', [x - 11, y + 3], [x - 19, y - 14], [x - 1, y - 2]),
        shape('shadow', [x - 1, y + 1], [x + 1, y - 18], [x + 11, y]),
      ];
    default:
      return [];
  }
}

function picker(seed: string): Pick {
  let state = 2166136261;
  for (const character of seed) state = Math.imul(state ^ character.charCodeAt(0), 16777619);
  return choices => {
    state = Math.imul(state ^ (state >>> 15), 2246822519) + 1;
    return ((state ^ (state >>> 13)) >>> 0) % choices;
  };
}

function facets(part: Part, colour: string): SVGElement[] {
  const total = part.points.length;
  const x = part.points.reduce((sum, point) => sum + point[0], 0) / total;
  const y = part.points.reduce((sum, point) => sum + point[1], 0) / total;
  return part.points.map((point, index) => {
    const next = part.points[(index + 1) % total] ?? point;
    const [dx, dy] = [(point[0] + next[0]) / 2 - x, (point[1] + next[1]) / 2 - y];
    const light = (-0.35 * dx - 0.94 * dy) / (Math.hypot(dx, dy) || 1);
    const fill = shade(colour, light * 0.3);
    return vector('polygon', {
      points: `${x},${y} ${point.join()} ${next.join()}`,
      fill,
      stroke: fill,
      'stroke-width': '0.4',
      'stroke-linejoin': 'round',
    });
  });
}

/** An original low-polygon figure: its build follows the species' egg group, its colours its types. */
export function figure(species: Specie, types: readonly TypeName[]): SVGSVGElement {
  const pick = picker(species.id);
  const body = planOf(species, pick)(pick);
  const main = TYPE_COLOURS[types[0] ?? '???'];
  const tones: Record<Tone, string> = {
    main,
    accent: types[1] === undefined ? shade(main, 0.35) : TYPE_COLOURS[types[1]],
    shadow: shade(main, -0.35),
    pale: shade(main, 0.62),
  };
  const svg = vector('svg', {viewBox: '-4 -12 108 110'});
  const parts = [...ornament(types[1] ?? types[0], body), ...body.parts];
  for (const part of parts) svg.append(...facets(part, tones[part.tone]));
  for (const [x, y] of body.eyes) {
    svg.append(
      vector('polygon', {points: `${x - 3},${y - 3} ${x + 3},${y - 2} ${x + 2},${y + 4} ${x - 2},${y + 3}`, fill: '#161e42'}),
      vector('polygon', {points: `${x},${y - 2} ${x + 2},${y - 1} ${x + 1},${y + 1}`, fill: '#ffffff'}),
    );
  }
  return svg;
}
