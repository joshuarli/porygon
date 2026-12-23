import type {Pokemon, Side} from '@pkmn/client';

import {pokemonDetails, termDetails, text, typeBadge, typeDetails} from './details';
import {byId, element} from './dom';
import {STATUS} from './glossary';
import {boosts, effects, fieldConditions, genderSign, hpText, percent, sideConditions, type Tag} from './labels';
import {defendingTypes} from './matchups';
import type {Observer} from './observer';
import {sprite} from './sprites';
import type {TargetSlot} from './targets';
import {explain, explainAlone, refreshTooltip} from './tooltip';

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
    explainAlone(this.node, () => this.describe());
    explain(this.level, () => text('Level', 'Random battles give strong species a lower level and weak ones a higher level.'));
    explain(this.status, () => {
      const status = this.pokemon?.status;
      return status ? termDetails(STATUS[status]) : this.describe();
    });
  }

  private describe(): Node[] {
    if (!this.pokemon) return text('Nobody is here');
    const details = pokemonDetails(this.pokemon, this.own);
    if (this.choose) details.push(element('p', {class: 'action', text: 'Click to aim the move here.'}));
    return details;
  }

  update(pokemon: Pokemon | undefined): void {
    const arrived = pokemon !== undefined && pokemon !== this.pokemon;
    this.pokemon = pokemon;
    this.node.dataset['state'] = pokemon === undefined ? 'empty' : pokemon.fainted ? 'fainted' : 'ready';
    if (!pokemon) return;
    const looks =
      `${pokemon.speciesForme} ${pokemon.types.join()} ${pokemon.isTerastallized} ${pokemon.shiny}`;
    if (arrived || looks !== this.looks) {
      const drawing = sprite(pokemon.species, pokemon.types, {back: this.own, shiny: pokemon.shiny});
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
    const types = defendingTypes(pokemon);
    this.tags.replaceChildren(
      ...types.map(type =>
        explain(typeBadge(type, pokemon.isTerastallized ? 'Tera' : undefined), () => typeDetails(pokemon.side.battle, types))),
      ...boosts(pokemon).map(boost =>
        explain(element('span', {class: 'boost', text: boost.text, data: {raised: String(boost.raised)}}), () => termDetails(boost))),
      ...effects(pokemon).map(effect =>
        explain(element('span', {class: 'effect', text: effect.name}), () => termDetails(effect))),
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
    showConditions(byId('field-conditions'), 'Affects both sides', fieldConditions(battle));
    showConditions(byId('own-conditions'), 'On your side', sideConditions(player));
    showConditions(byId('foe-conditions'), "On the foe's side", sideConditions(foe));
    const arena = byId('arena');
    arena.dataset['weather'] = battle.field.weather ?? 'none';
    arena.dataset['terrain'] = battle.field.terrain ?? 'none';
    this.updateFoeTeam(foe);
    refreshTooltip();
  }

  private updateFoeTeam(foe: Side): void {
    const seen = foe.team.map(pokemon => {
      const bar = element('div', {class: 'hp-fill'});
      fillBar(bar, pokemon);
      const token = element('div', {class: 'token', data: {fainted: String(pokemon.fainted)}}, [
        element('div', {class: 'token-figure'}, [sprite(pokemon.species, pokemon.types, {shiny: pokemon.shiny})]),
        element('div', {class: 'hp'}, [bar]),
      ]);
      return explainAlone(token, () => pokemonDetails(pokemon, false));
    });
    const hidden = Array.from({length: Math.max(0, foe.totalPokemon - seen.length)}, () =>
      explainAlone(element('div', {class: 'token', data: {unknown: 'true'}}, [
        element('div', {class: 'token-figure', text: '?'}),
      ]), () => text('Not seen yet', 'You learn who this is when it first comes into battle.')));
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

function showConditions(node: HTMLElement, where: string, conditions: readonly Tag[]): void {
  node.replaceChildren(...conditions.map(tag =>
    explainAlone(element('span', {class: 'condition', text: tag.text}), () => text(tag.name, tag.about, `${where}.`))));
}
