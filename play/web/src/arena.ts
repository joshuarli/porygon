import type {Pokemon, Side} from '@pkmn/client';

import {attachDetails, pokemonDetails, typeBadge} from './details';
import {byId, element, vector} from './dom';
import {figure} from './figure';
import {boosts, condition, effects, genderSign, hpText, percent, sideConditions, STATUS} from './labels';
import type {Observer} from './observer';
import type {TargetSlot} from './targets';

const FACET = 90;
const BACKDROP = {width: 1080, height: 540};

export type Motion = 'attack' | 'hit' | 'heal' | 'transform';

const MOTIONS: Record<Motion, {frames: (towards: number) => Keyframe[]; duration: number}> = {
  attack: {
    frames: towards => [
      {transform: 'none'},
      {transform: `translate(${towards * 28}px, ${towards * -14}px)`, offset: 0.4},
      {transform: 'none'},
    ],
    duration: 360,
  },
  hit: {
    frames: () => [
      {transform: 'none', opacity: 1},
      {transform: 'translateX(-7px)', opacity: 0.35, offset: 0.25},
      {transform: 'translateX(6px)', opacity: 1, offset: 0.5},
      {transform: 'translateX(-3px)', opacity: 0.6, offset: 0.75},
      {transform: 'none', opacity: 1},
    ],
    duration: 380,
  },
  heal: {
    frames: () => [{filter: 'none'}, {filter: 'brightness(1.5)', offset: 0.5}, {filter: 'none'}],
    duration: 420,
  },
  transform: {
    frames: () => [
      {transform: 'none', filter: 'none'},
      {transform: 'scale(1.18)', filter: 'brightness(2.4)', offset: 0.5},
      {transform: 'none', filter: 'none'},
    ],
    duration: 620,
  },
};

/** One active position. Its nodes outlive the Pokémon in it, so its HP bar can move. */
class SlotView {
  readonly node = element('div', {class: 'slot'});
  private readonly figure = element('div', {class: 'figure'});
  private readonly name = element('span', {class: 'name'});
  private readonly level = element('span', {class: 'level'});
  private readonly status = element('span', {class: 'status'});
  private readonly hp = element('span', {class: 'hp-text'});
  private readonly bar = element('div', {class: 'hp-fill'});
  private readonly tags = element('div', {class: 'tags'});
  private pokemon: Pokemon | undefined;
  private looks = '';
  private choose: (() => void) | undefined;

  constructor(private readonly own: boolean) {
    this.node.append(
      element('div', {class: 'plate'}, [
        element('div', {class: 'plate-line'}, [this.name, this.level, this.status, this.hp]),
        element('div', {class: 'hp'}, [this.bar]),
        this.tags,
      ]),
      this.figure,
    );
    this.figure.addEventListener('click', () => this.choose?.());
    attachDetails(this.figure, () =>
      this.pokemon ? pokemonDetails(this.pokemon, this.own) : [element('p', {text: 'Nobody is here.'})]);
  }

  update(pokemon: Pokemon | undefined): void {
    const arrived = pokemon !== undefined && pokemon !== this.pokemon;
    this.pokemon = pokemon;
    this.node.dataset['state'] = pokemon === undefined ? 'empty' : pokemon.fainted ? 'fainted' : 'ready';
    if (!pokemon) return;
    const looks = `${pokemon.speciesForme} ${pokemon.types.join()} ${pokemon.isTerastallized}`;
    if (arrived || looks !== this.looks) {
      const drawing = figure(pokemon.species, pokemon.types);
      drawing.style.setProperty('scale', String(sizeOf(pokemon)));
      this.figure.replaceChildren(drawing);
      this.figure.dataset['tera'] = String(pokemon.isTerastallized);
      this.looks = looks;
    }
    if (arrived) {
      this.figure.animate(
        [{transform: 'translateY(24px) scale(0.6)', opacity: 0}, {transform: 'none', opacity: 1}],
        {duration: 320, easing: 'ease-out'},
      );
    }
    this.name.textContent = pokemon.name;
    this.level.textContent = `Lv${pokemon.level}${genderSign(pokemon)}`;
    this.hp.textContent = hpText(pokemon, this.own);
    fillBar(this.bar, pokemon);
    setStatus(this.status, pokemon);
    this.tags.replaceChildren(
      ...pokemon.types.map(type => typeBadge(type, pokemon.isTerastallized ? 'Tera' : undefined)),
      ...boosts(pokemon).map(({text, raised}) =>
        element('span', {class: 'boost', text, data: {raised: String(raised)}})),
      ...effects(pokemon).map(text => element('span', {class: 'effect', text})),
    );
  }

  offer(choose: (() => void) | undefined): void {
    this.node.dataset['target'] = String(choose !== undefined);
    this.choose = choose;
  }

  play(motion: Motion): void {
    const {frames, duration} = MOTIONS[motion];
    this.figure.animate(frames(this.own ? 1 : -1), {duration, easing: 'ease-in-out'});
  }
}

export function fillBar(bar: HTMLElement, pokemon: Pokemon): void {
  const share = pokemon.fainted ? 0 : percent(pokemon);
  bar.style.setProperty('width', `${share}%`);
  bar.dataset['level'] = share > 50 ? 'high' : share > 20 ? 'middle' : 'low';
}

export function setStatus(node: HTMLElement, pokemon: Pokemon): void {
  const status = pokemon.fainted ? undefined : pokemon.status;
  node.textContent = status ? STATUS[status].short : '';
  node.dataset['status'] = status ?? 'none';
}

function sizeOf(pokemon: Pokemon): number {
  const weight = Math.log10(Math.max(1, pokemon.species.weightkg));
  return 0.78 + Math.min(0.32, weight * 0.12);
}

export class Arena {
  private readonly own: SlotView[];
  private readonly foes: SlotView[];

  constructor(private readonly observer: Observer, activePerSide: number) {
    const slots = Array.from({length: activePerSide});
    this.own = slots.map(() => new SlotView(true));
    this.foes = slots.map(() => new SlotView(false));
    byId('own-active').replaceChildren(...this.own.map(slot => slot.node));
    byId('foe-active').replaceChildren(...this.foes.map(slot => slot.node).toReversed());
    this.update();
  }

  update(): void {
    const {battle, player, foe} = this.observer;
    this.own.forEach((slot, index) => slot.update(player.active[index] ?? undefined));
    this.foes.forEach((slot, index) => slot.update(foe.active[index] ?? undefined));
    const {weather, weatherState, terrain, terrainState, pseudoWeather} = battle.field;
    const field = byId('field-conditions');
    const conditions = Object.values(pseudoWeather).map(state =>
      condition(battle.get('moves', state.id).name, state));
    if (weather) conditions.unshift(condition(weather, weatherState));
    if (terrain) conditions.unshift(condition(`${terrain} Terrain`, terrainState));
    showConditions(field, conditions);
    showConditions(byId('own-conditions'), sideConditions(player));
    showConditions(byId('foe-conditions'), sideConditions(foe));
    const arena = byId('arena');
    arena.dataset['weather'] = weather ?? 'none';
    arena.dataset['terrain'] = terrain ?? 'none';
    this.updateFoeTeam(foe);
  }

  private updateFoeTeam(foe: Side): void {
    const seen = foe.team.map(pokemon => {
      const bar = element('div', {class: 'hp-fill'});
      fillBar(bar, pokemon);
      const token = element('div', {class: 'token', data: {fainted: String(pokemon.fainted)}}, [
        element('div', {class: 'token-figure'}, [figure(pokemon.species, pokemon.types)]),
        element('div', {class: 'hp'}, [bar]),
      ]);
      attachDetails(token, () => pokemonDetails(pokemon, false));
      return token;
    });
    const hidden = Array.from({length: Math.max(0, foe.totalPokemon - seen.length)}, () =>
      element('div', {class: 'token', title: 'Not seen yet', data: {unknown: 'true'}}, [
        element('div', {class: 'token-figure', text: '?'}),
      ]));
    byId('foe-team').replaceChildren(...seen, ...hidden);
  }

  offerTargets(targets: readonly TargetSlot[], choose: (location: number) => void): void {
    const offer = (views: SlotView[], side: TargetSlot['side']) => {
      views.forEach((view, slot) => {
        const target = targets.find(candidate => candidate.side === side && candidate.slot === slot);
        view.offer(target && (() => choose(target.location)));
      });
    };
    offer(this.own, 'own');
    offer(this.foes, 'foe');
  }

  play(ident: string | undefined, motion: Motion): void {
    const pokemon = this.observer.pokemon(ident);
    if (!pokemon) return;
    const views = pokemon.side === this.observer.player ? this.own : this.foes;
    if (pokemon.side.active[pokemon.slot] === pokemon) views[pokemon.slot]?.play(motion);
  }
}

function showConditions(node: HTMLElement, conditions: readonly string[]): void {
  node.replaceChildren(...conditions.map(text => element('span', {class: 'condition', text})));
}

/** The faceted ground. Weather and terrain only recolour it, through the stylesheet. */
export function drawBackdrop(): void {
  const {width, height} = BACKDROP;
  const svg = vector('svg', {viewBox: `0 0 ${width} ${height}`, preserveAspectRatio: 'xMidYMid slice'});
  const columns = width / FACET;
  const rows = height / FACET;
  const corner = (column: number, row: number): [number, number] => {
    const inside = column > 0 && column < columns && row > 0 && row < rows;
    const wobble = (salt: number) =>
      inside ? (((column * 73 + row * 151 + salt * 37) * 2654435761 % 1000) / 1000 - 0.5) * FACET * 0.6 : 0;
    return [column * FACET + wobble(1), row * FACET + wobble(2)];
  };
  for (let row = 0; row < rows; row++) {
    for (let column = 0; column < columns; column++) {
      const [a, b] = [corner(column, row), corner(column + 1, row)];
      const [c, d] = [corner(column, row + 1), corner(column + 1, row + 1)];
      const halves = (row + column) % 2 ? [[a, b, c], [b, d, c]] : [[a, b, d], [a, d, c]];
      halves.forEach((points, half) => {
        const tone = (column * 5 + row * 3 + half * 2) % 7;
        svg.append(vector('polygon', {points: points.join(' '), class: 'facet', opacity: String(tone / 40)}));
      });
    }
  }
  byId('backdrop').replaceChildren(svg);
}
