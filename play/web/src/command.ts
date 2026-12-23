import type {Pokemon} from '@pkmn/client';
import type {Move, TypeName} from '@pkmn/data';
import type {Protocol} from '@pkmn/protocol';
import {ChoiceBuilder} from '@pkmn/view';

import {fillBar, setStatus, type Arena} from './arena';
import {matchupText, moveDetails, pokemonDetails, teraDetails, text} from './details';
import {button, byId, element} from './dom';
import {hpText} from './labels';
import {matchup, moveType, timesText} from './matchups';
import type {Observer} from './observer';
import {TYPE_COLOURS} from './palette';
import {
  aimedChoice, canLeaveEmpty, leaveEmpty, moveChoice, offeredBoosts, openTargets, pokemonAt, refusalToSend, sendChoice, usableMoves, type Boost,
} from './options';
import {sprite, typeIcon} from './sprites';
import type {TargetSlot} from './targets';
import {explain, refreshTooltip, type Explanation} from './tooltip';

type ActivePokemon = Protocol.Request.ActivePokemon;
type ActiveMove = ActivePokemon['moves'][number];

const SIDES_OF_TWO = ['left', 'right'];

/** What a click on a team member does, or why it does nothing. */
type Sending = {kind: 'offered'; send: () => void} | {kind: 'refused'; reason: string} | {kind: 'idle'};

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
  }

  render(): void {
    const partial = this.builder.current.move > 0;
    const done = this.builder.isDone();
    byId('prompt').textContent = this.prompt();
    showNotice(this.notice ?? this.trapped());
    this.renderPlan(done);
    const targets = partial ? openTargets(this.builder, this.observer) : [];
    this.arena.offerTargets(targets, location => this.aim(location));
    const options = byId('options');
    options.dataset['kind'] = partial ? 'targets' : 'moves';
    options.replaceChildren(...(done ? [] : partial ? this.targetButtons(targets) : this.moveButtons()));
    renderTeam(this.observer, index => this.sending(index));
    const confirm = this.request.requestType === 'move' ? 'Play turn' : 'Confirm';
    renderActions([
      explained(button({class: 'secondary', disabled: this.builder.isEmpty()}, ['Back'], () => this.back()),
        () => text('Back', this.builder.isEmpty() ? 'There is no choice to undo yet.' : 'Undoes your last choice.')),
      explained(button({class: 'primary', disabled: !done}, [confirm], () => this.submit(this.builder.toString())),
        () => text(confirm, done
          ? 'Sends your choices. You cannot change them afterwards.'
          : 'Finish choosing first. Nothing is sent before you press this.')),
    ]);
    refreshTooltip();
  }

  private sending(index: number): Sending {
    const reason = refusalToSend(this.builder, index);
    if (reason !== undefined) return {kind: 'refused', reason};
    return {kind: 'offered', send: () => this.add(sendChoice(this.builder, index))};
  }

  private trapped(): string | undefined {
    if (this.builder.isDone()) return undefined;
    const active = this.builder.currentMoveRequest();
    if (active?.trapped) return 'It is trapped and cannot switch out.';
    return active?.maybeTrapped ? 'It may be trapped. You find out if you try to switch.' : undefined;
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
      return explain(element('li', {data: {step: 'chosen'}}, [
        name === undefined ? undefined : element('span', {class: 'plan-name', text: `${name} `}),
        element('span', {text: this.describe(choice, slot)}),
      ]), () => text('Chosen', `${name === undefined ? '' : `${name}: `}${this.describe(choice, slot)}.`, 'Press Back to change it.'));
    });
    if (!done && this.request.requestType !== 'team') {
      for (let slot = builder.index(); slot < builder.requestLength(); slot++) {
        const name = this.request.side?.pokemon[slot]?.name;
        const current = slot === builder.index();
        entries.push(explain(element('li', {data: {step: current ? 'current' : 'later'}}, [
          element('span', {class: 'plan-name', text: `${name ?? ''} `}),
          element('span', {text: current ? 'choosing' : 'next'}),
        ]), () => text(current ? 'Choosing now' : 'Chooses next', 'You choose for each of your Pokémon in battle, then send all choices together.')));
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

  private targetName(location: number): string {
    const pokemon = pokemonAt(this.observer, location);
    if (!pokemon) return 'an empty place';
    return location > 0 ? `foe ${pokemon.name}` : pokemon.name;
  }

  private targetButtons(targets: readonly TargetSlot[]): Node[] {
    return targets.map(({location, side, slot}) => {
      const relation = side === 'foe' ? 'Foe' : slot === this.builder.index() ? 'Itself' : 'Partner';
      const pokemon = pokemonAt(this.observer, location);
      const aimed = pokemon && this.aimedMove();
      const factor = aimed && matchup(aimed.move, aimed.type, aimed.user, pokemon).factor;
      return explain(button({class: 'target', data: {side}}, [
        element('span', {class: 'target-name', text: pokemon?.name ?? 'Empty place'}),
        element('span', {class: 'target-side', text: factor === undefined ? relation : `${relation}, ${timesText(factor)}`}),
      ], () => this.aim(location)), () => pokemon
        ? [
          ...(aimed ? text(`${aimed.move.name}: ${matchupText(aimed.move, aimed.type, aimed.user, pokemon)}`) : []),
          ...pokemonDetails(pokemon, side === 'own'),
        ]
        : text('Empty place', 'Nobody stands here now. The move fails unless somebody arrives first.'));
    });
  }

  /** The damaging move that is being aimed. */
  private aimedMove(): {move: Move; type: TypeName; user: Pokemon} | undefined {
    const {builder} = this;
    const user = this.observer.player.active[builder.index()];
    const id = builder.currentMoveRequest()?.moves[builder.current.move - 1]?.id;
    const move = id && this.observer.battle.gen.moves.get(id);
    if (!user || !move || move.category === 'Status') return undefined;
    return {move, type: moveType(move, user, this.teraType(user, builder.current.tera)), user};
  }

  /** The type `user` has by Terastallizing, now or with this move. */
  private teraType(user: Pokemon, chosen: boolean): TypeName | undefined {
    if (!chosen && !user.isTerastallized) return undefined;
    const name = this.builder.currentMoveRequest()?.canTerastallize ?? user.teraType;
    return this.observer.battle.gen.types.get(name ?? '')?.name;
  }

  private moveButtons(): Node[] {
    if (canLeaveEmpty(this.builder)) {
      return [explain(button({class: 'secondary'}, ['Leave empty'], () => {
        leaveEmpty(this.builder);
        this.render();
      }), () => text('Leave empty', 'You have fewer Pokémon left than places to fill, so one place stays empty.'))];
    }
    const active = this.builder.currentMoveRequest();
    if (!active) return [];
    const usable = usableMoves(this.builder);
    const nodes: Node[] = active.moves.map((move, index) => this.moveButton(move, index + 1, usable.includes(index + 1)));
    for (const word of offeredBoosts(this.builder)) {
      const chosen = this.boost === word;
      const {battle, player} = this.observer;
      const type = word === 'mega' ? undefined : battle.gen.types.get(active.canTerastallize ?? '')?.name;
      const name = player.active[this.builder.index()]?.name ?? 'It';
      const node = button({class: 'boost-toggle', data: {chosen: String(chosen), boost: word}}, [
        element('span', {text: word === 'mega' ? 'Mega Evolve' : 'Terastallize'}),
        type && typeIcon(type),
        element('span', {class: 'boost-state', text: chosen ? 'on' : 'off'}),
      ], () => {
        this.boost = chosen ? undefined : word;
        this.render();
      });
      node.setAttribute('aria-pressed', String(chosen));
      nodes.push(explain(node, () => type
        ? teraDetails(battle, name, type)
        : text('Mega Evolve', `${name} changes form along with its move. One Pokémon on your team can do this, once per battle.`)));
    }
    return nodes;
  }

  private moveButton(move: ActiveMove, number: number, usable: boolean): HTMLElement {
    const {battle, foe, player} = this.observer;
    const known = battle.gen.moves.get(move.id);
    const user = player.active[this.builder.index()] ?? undefined;
    const tera = user && this.teraType(user, this.boost === 'terastallize');
    const type = known && user ? moveType(known, user, tera) : known?.type ?? '???';
    const limited = 'pp' in move ? move : undefined;
    const node = button({class: 'move', disabled: !usable, data: {move: String(number)}}, [
      element('span', {class: 'move-name', text: move.name}),
      typeIcon(type),
      element('span', {class: 'pp', text: limited ? `${limited.pp}/${limited.maxpp} PP` : ''}),
    ], () => this.add(moveChoice(number, this.boost)));
    node.style.setProperty('--type', TYPE_COLOURS[type]);
    return explained(node, () => {
      const foes = foe.active.flatMap(pokemon => pokemon && !pokemon.fainted ? [pokemon] : []);
      const details = known
        ? moveDetails(known, type, battle, user && {user, foes, tera})
        : text(move.name);
      if (!usable) {
        const reason = limited?.pp === 0 ? 'It has no PP left.' : 'It cannot be used this turn.';
        details.push(element('p', {class: 'refusal', text: reason}));
      }
      if (limited) details.push(element('p', {class: 'fine', text: `PP is how often it can still be used: ${limited.pp} of ${limited.maxpp}.`}));
      return details;
    });
  }

  private aim(location: number): void {
    this.add(aimedChoice(this.builder, location));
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
  if (observer) renderTeam(observer, () => ({kind: 'idle'}));
  renderActions(actions);
  refreshTooltip();
}

export function showNotice(notice: string | undefined): void {
  byId('notice').textContent = notice ?? '';
}

/** Explains a button from outside it, because a disabled one gets no pointer events. */
export function explained(node: HTMLButtonElement, build: Explanation): HTMLElement {
  return explain(element('div', {class: 'option'}, [node]), build);
}

function renderActions(actions: readonly HTMLElement[]): void {
  byId('actions').replaceChildren(...actions);
}

function renderTeam(observer: Observer, sendingOf: (index: number) => Sending): void {
  const {player} = observer;
  byId('own-team').replaceChildren(...player.team.map((pokemon, index) => {
    const sending = sendingOf(index);
    const bar = element('div', {class: 'hp-fill'});
    fillBar(bar, pokemon);
    const status = element('span', {class: 'status'});
    setStatus(status, pokemon);
    const active = player.active.includes(pokemon);
    const node = button({
      class: 'member',
      disabled: sending.kind !== 'offered',
      data: {fainted: String(pokemon.fainted), active: String(active), member: String(index + 1)},
    }, [
      element('span', {class: 'member-figure'}, [sprite(pokemon.species, pokemon.types, {shiny: pokemon.shiny})]),
      element('span', {class: 'member-name', text: pokemon.name}),
      element('span', {class: 'member-hp'}, [
        element('span', {text: hpText(pokemon, true)}),
        status,
      ]),
      element('span', {class: 'hp'}, [bar]),
    ], () => {
      if (sending.kind === 'offered') sending.send();
    });
    return explained(node, () => {
      const details = pokemonDetails(pokemon, true);
      if (sending.kind === 'offered') details.push(element('p', {class: 'action', text: 'Click to send it in.'}));
      if (sending.kind === 'refused') details.push(element('p', {class: 'refusal', text: sending.reason}));
      return details;
    });
  }));
}
