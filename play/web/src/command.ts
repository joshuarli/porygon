import type {Pokemon} from '@pkmn/client';
import type {Protocol} from '@pkmn/protocol';
import {ChoiceBuilder} from '@pkmn/view';

import {fillBar, setStatus, type Arena} from './arena';
import {attachDetails, hideDetails, moveDetails, pokemonDetails, typeBadge} from './details';
import {button, byId, element} from './dom';
import {figure} from './figure';
import {hpText} from './labels';
import type {Observer} from './observer';
import {TYPE_COLOURS} from './palette';
import {targetSlots, type TargetSlot} from './targets';

type ActivePokemon = Protocol.Request.ActivePokemon;
type ActiveMove = ActivePokemon['moves'][number];

/** A once-per-battle change the player can attach to a move, by the word Showdown uses for it. */
type Boost = 'terastallize' | 'mega';

const SIDES_OF_TWO = ['left', 'right'];

/** Builds one joint choice, one active Pokémon at a time. Nothing leaves the page before `submit`. */
export class CommandPanel {
  private builder: ChoiceBuilder;
  private boost: Boost | undefined;
  private notice: string | undefined;

  constructor(
    private readonly observer: Observer,
    private readonly arena: Arena,
    private readonly request: Protocol.Request,
    private readonly submit: (choice: string) => void,
    notice: string | undefined,
  ) {
    this.builder = new ChoiceBuilder(request);
    this.notice = notice;
    this.render();
  }

  private render(): void {
    hideDetails();
    const partial = this.builder.current.move > 0;
    const done = this.builder.isDone();
    byId('prompt').textContent = this.prompt();
    showNotice(this.notice);
    this.renderPlan(done);
    const targets = partial ? this.targets() : [];
    this.arena.offerTargets(targets, location => this.aim(location));
    const options = byId('options');
    options.dataset['kind'] = partial ? 'targets' : 'moves';
    options.replaceChildren(...(done ? [] : partial ? this.targetButtons(targets) : this.moveButtons()));
    renderTeam(this.observer, index => this.canSend(index) ? () => this.add(`${this.sendWord()} ${index + 1}`) : undefined);
    renderActions([
      button({class: 'secondary', disabled: this.builder.isEmpty()}, ['Back'], () => this.back()),
      button({class: 'primary', disabled: !done}, [this.request.requestType === 'move' ? 'Play turn' : 'Confirm'],
        () => this.submit(this.builder.toString())),
    ]);
  }

  private prompt(): string {
    const {builder, request} = this;
    if (builder.isDone()) return 'Ready when you are.';
    const slot = builder.index();
    const name = request.side?.pokemon[slot]?.name ?? 'your Pokémon';
    if (builder.current.move) return `Who should ${name} aim ${this.moveName(slot, builder.current.move)} at?`;
    switch (request.requestType) {
      case 'move':
        return `What should ${name} do?`;
      case 'switch': {
        if (builder.isReviving()) return 'Which fainted Pokémon should return?';
        const place = request.forceSwitch.length === 2 ? ` on the ${SIDES_OF_TWO[slot]}` : '';
        return `Who takes over from ${name}${place}?`;
      }
      case 'team':
        return builder.requestLength() === 1
          ? 'Who leads?'
          : `Choose Pokémon ${slot + 1} of ${builder.requestLength()}.`;
      case 'wait':
        return 'Waiting for the other side.';
    }
  }

  private renderPlan(done: boolean): void {
    const {builder} = this;
    const entries = builder.choices.map((choice, slot) => {
      const name = this.request.requestType === 'team' ? undefined : this.request.side?.pokemon[slot]?.name;
      return element('li', {data: {step: 'chosen'}}, [
        name === undefined ? undefined : element('span', {class: 'plan-name', text: name}),
        element('span', {text: this.describe(choice, slot)}),
      ]);
    });
    if (!done && this.request.requestType !== 'team') {
      for (let slot = builder.index(); slot < builder.requestLength(); slot++) {
        const name = this.request.side?.pokemon[slot]?.name;
        entries.push(element('li', {data: {step: slot === builder.index() ? 'current' : 'later'}}, [
          element('span', {class: 'plan-name', text: name ?? ''}),
          element('span', {text: slot === builder.index() ? 'choosing' : 'next'}),
        ]));
      }
    }
    byId('plan').replaceChildren(...entries);
  }

  private describe(choice: string, slot: number): string {
    const [word, ...rest] = choice.split(' ');
    const number = Number(rest[0]);
    if (word === 'switch' || word === 'team') {
      const name = this.request.side?.pokemon[number - 1]?.name ?? '';
      return word === 'team' ? name : this.builder.isReviving(slot) ? `revive ${name}` : `switch to ${name}`;
    }
    if (word !== 'move') return 'no action';
    const location = rest.find(part => /^[+-]\d$/.test(part));
    const aim = location === undefined ? '' : ` at ${this.targetName(Number(location))}`;
    const boost = rest.includes('terastallize') ? 'Terastallize, ' : rest.includes('mega') ? 'Mega Evolve, ' : '';
    return `${boost}${this.moveName(slot, number)}${aim}`;
  }

  private activeRequest(slot: number): ActivePokemon | undefined {
    return this.request.requestType === 'move' ? this.request.active[slot] ?? undefined : undefined;
  }

  private moveName(slot: number, move: number): string {
    return this.activeRequest(slot)?.moves[move - 1]?.name ?? 'that move';
  }

  private targets(): TargetSlot[] {
    const slot = this.builder.index();
    const move = this.activeRequest(slot)?.moves[this.builder.current.move - 1];
    const target = move && 'target' in move ? move.target : 'normal';
    return targetSlots(target, slot, this.builder.requestLength())
      .filter(({location}) => this.pokemonAt(location));
  }

  private pokemonAt(location: number): Pokemon | undefined {
    const side = location > 0 ? this.observer.foe : this.observer.player;
    const pokemon = side.active[Math.abs(location) - 1];
    return pokemon && !pokemon.fainted ? pokemon : undefined;
  }

  private targetName(location: number): string {
    const pokemon = this.pokemonAt(location);
    if (!pokemon) return 'an empty place';
    return location > 0 ? `foe ${pokemon.name}` : pokemon.name;
  }

  private targetButtons(targets: readonly TargetSlot[]): Node[] {
    return targets.map(({location, side, slot}) => {
      const relation = side === 'foe' ? 'Foe' : slot === this.builder.index() ? 'Itself' : 'Partner';
      const pokemon = this.pokemonAt(location);
      const node = button({class: 'target', data: {side}}, [
        element('span', {class: 'target-name', text: pokemon?.name ?? ''}),
        element('span', {class: 'target-side', text: relation}),
      ], () => this.aim(location));
      if (pokemon) attachDetails(node, () => pokemonDetails(pokemon, side === 'own'));
      return node;
    });
  }

  private moveButtons(): Node[] {
    const active = this.builder.currentMoveRequest();
    if (!active) return [];
    const nodes: Node[] = active.moves.map((move, index) => this.moveButton(move, index + 1));
    const boosts = [
      ...(active.canTerastallize && !this.builder.alreadyTera ? [{word: 'terastallize' as const, name: `Terastallize to ${active.canTerastallize}`}] : []),
      ...(active.canMegaEvo && !this.builder.alreadyMega ? [{word: 'mega' as const, name: 'Mega Evolve'}] : []),
    ];
    for (const {word, name} of boosts) {
      const chosen = this.boost === word;
      nodes.push(button({class: 'boost-toggle', data: {chosen: String(chosen), boost: word}},
        [chosen ? `${name}: on` : `${name}: off`],
        () => {
          this.boost = chosen ? undefined : word;
          this.render();
        }));
    }
    if (active.trapped) nodes.push(element('p', {class: 'hint', text: 'It is trapped and cannot switch out.'}));
    else if (active.maybeTrapped) nodes.push(element('p', {class: 'hint', text: 'It may be trapped.'}));
    return nodes;
  }

  private moveButton(move: ActiveMove, number: number): HTMLElement {
    const {gen} = this.observer.battle;
    const known = gen.moves.get(move.id);
    const user = this.observer.player.active[this.builder.index()];
    const tera = this.boost === 'terastallize' || user?.isTerastallized;
    const teraType = this.builder.currentMoveRequest()?.canTerastallize ?? user?.teraType;
    const type = (tera && move.id === 'terablast' && gen.types.get(teraType ?? '')?.name) || (known?.type ?? '???');
    const limited = 'pp' in move ? move : undefined;
    const node = button({class: 'move', disabled: limited?.disabled ?? false, data: {move: String(number)}}, [
      element('span', {class: 'move-name', text: move.name}),
      typeBadge(type),
      element('span', {class: 'pp', text: limited ? `${limited.pp}/${limited.maxpp} PP` : ''}),
    ], () => this.add(`move ${number}${this.boost ? ` ${this.boost}` : ''}`));
    node.style.setProperty('--type', TYPE_COLOURS[type]);
    const holder = element('div', {class: 'option'}, [node]);
    if (known) attachDetails(holder, () => moveDetails(known, type));
    return holder;
  }

  private sendWord(): 'switch' | 'team' {
    return this.request.requestType === 'team' ? 'team' : 'switch';
  }

  private canSend(index: number): boolean {
    const {builder, request} = this;
    const pokemon = request.side?.pokemon[index];
    if (!pokemon || builder.isDone() || builder.current.move) return false;
    if (request.requestType === 'team') return !builder.alreadySwitchingIn.includes(index + 1);
    if (request.requestType === 'move' && builder.currentMoveRequest()?.trapped) return false;
    if (builder.alreadySwitchingIn.includes(index + 1)) return false;
    if (builder.isReviving()) return !!pokemon.fainted;
    return !pokemon.fainted && index >= builder.requestLength();
  }

  private aim(location: number): void {
    const partial = this.builder.toString().split(', ').at(-1) ?? '';
    this.add(`${partial} ${location > 0 ? '+' : ''}${location}`);
  }

  private add(choice: string): void {
    this.notice = this.builder.addChoice(choice);
    this.boost = undefined;
    this.render();
  }

  private back(): void {
    this.builder = this.builder.previous();
    this.boost = undefined;
    this.notice = undefined;
    this.render();
  }
}

/** What the panel shows while there is nothing to choose. */
export function idlePanel(observer: Observer | undefined, prompt: string, actions: readonly HTMLElement[]): void {
  byId('prompt').textContent = prompt;
  showNotice(undefined);
  byId('plan').replaceChildren();
  byId('options').replaceChildren();
  if (observer) renderTeam(observer, () => undefined);
  renderActions(actions);
}

export function showNotice(notice: string | undefined): void {
  byId('notice').textContent = notice ?? '';
}

function renderActions(actions: readonly HTMLElement[]): void {
  byId('actions').replaceChildren(...actions);
}

function renderTeam(observer: Observer, send: (index: number) => (() => void) | undefined): void {
  const {player} = observer;
  byId('own-team').replaceChildren(...player.team.map((pokemon, index) => {
    const choose = send(index);
    const bar = element('div', {class: 'hp-fill'});
    fillBar(bar, pokemon);
    const status = element('span', {class: 'status'});
    setStatus(status, pokemon);
    const active = player.active.includes(pokemon);
    const node = button({
      class: 'member',
      disabled: choose === undefined,
      data: {fainted: String(pokemon.fainted), active: String(active), member: String(index + 1)},
    }, [
      element('span', {class: 'member-figure'}, [figure(pokemon.species, pokemon.types)]),
      element('span', {class: 'member-name', text: pokemon.name}),
      element('span', {class: 'member-hp'}, [
        element('span', {text: active && !pokemon.fainted ? `In battle, ${hpText(pokemon, true)}` : hpText(pokemon, true)}),
        status,
      ]),
      element('span', {class: 'hp'}, [bar]),
    ], choose ?? (() => undefined));
    const holder = element('div', {class: 'option'}, [node]);
    attachDetails(holder, () => pokemonDetails(pokemon, true));
    return holder;
  }));
}
