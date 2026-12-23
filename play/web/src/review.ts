import type {Protocol} from '@pkmn/protocol';

import {Arena} from './arena';
import {idlePanel, renderTeam, showNotice} from './command';
import type {Opinion, PlayerSlot, RatedOption, ServerEvent} from './contract';
import {describeChoice} from './describe';
import {button, byId, element} from './dom';
import {showTurn} from './log';
import {Observer} from './observer';

type Reviewed = Extract<ServerEvent, {type: 'decision_reviewed'}>;

interface Decision {
  request: number;
  turn: number;
  opinion: Opinion;
  bar: HTMLButtonElement;
}

/** What the player saw, in order. */
export interface Telling {
  player: PlayerSlot;
  activePerSide: number;
  events: readonly ServerEvent[];
}

/** Below this, a difference in how often a Pokémon faints is not worth a sentence. */
const TELLING_DIFFERENCE = 0.15;
const REASONS = 2;
/** Below this, a lead is shown as none: the imagined battles are not that exact. */
const NEARLY_EVEN = 0.02;

/** Porygon's opinions on a finished battle, one decision at a time. */
export class ReviewPanel {
  private readonly decisions: Decision[] = [];
  private received = 0;
  private selected: Decision | undefined;
  private failure: string | undefined;
  private readonly chart = element('div', {class: 'chart'});
  private readonly previous = button({class: 'secondary'}, ['Previous'], () => this.step(-1));
  private readonly next = button({class: 'secondary'}, ['Next'], () => this.step(1));

  constructor(
    private readonly telling: Telling,
    private readonly expected: number,
    leave: () => void,
  ) {
    idlePanel(undefined, 'Porygon is looking back at the battle.', [
      this.previous, this.next, button({class: 'primary'}, ['New battle'], leave),
    ]);
    byId('caption').textContent = '';
    byId('chart').replaceChildren(this.chart);
    this.showProgress();
  }

  add({request, turn, opinion}: Reviewed): void {
    this.received += 1;
    const played = opinion?.options[0];
    if (opinion && played) {
      const chance = percent(played.chance);
      const bar = button(
        {class: 'decision', title: `Turn ${turn}: ${chance}`, data: {disagrees: String(opinion.disagrees), current: 'false'}},
        [],
        () => this.select(decision),
      );
      bar.style.setProperty('--chance', `max(${chance}, 3px)`);
      const decision = {request, turn, opinion, bar};
      this.decisions.push(decision);
      this.chart.append(bar);
      if (!this.selected) this.select(decision);
    }
    this.showProgress();
  }

  fail(message: string): void {
    this.failure = message;
    this.showProgress();
  }

  private step(by: number): void {
    const decision = this.selected && this.decisions[this.decisions.indexOf(this.selected) + by];
    if (decision) this.select(decision);
  }

  private select(decision: Decision): void {
    if (this.selected) this.selected.bar.dataset['current'] = 'false';
    this.selected = decision;
    decision.bar.dataset['current'] = 'true';
    decision.bar.scrollIntoView({block: 'nearest', inline: 'nearest'});
    const {request, turn, opinion} = decision;
    const position = positionAt(this.telling, request);
    new Arena(position.observer, this.telling.activePerSide).update();
    renderTeam(position.observer, () => undefined);
    showTurn(turn);
    byId('turn').textContent = `Turn ${turn}`;
    const verdict = opinion.disagrees ? 'Porygon would have chosen differently.' : 'Porygon saw nothing clearly better.';
    byId('prompt').textContent = `Turn ${turn}: ${verdict}`;
    const options = byId('options');
    options.dataset['kind'] = 'review';
    options.replaceChildren(...opinion.options.map((option, index) => rated(position, opinion, option, index === 0)));
    this.showProgress();
  }

  private showProgress(): void {
    const at = this.selected ? this.decisions.indexOf(this.selected) : -1;
    this.previous.disabled = at <= 0;
    this.next.disabled = at + 1 >= this.decisions.length;
    showNotice(this.progress());
  }

  private progress(): string {
    if (this.failure !== undefined) return this.failure;
    const working = this.received < this.expected ? `Reviewed ${this.received} of ${this.expected} decisions. ` : '';
    if (!this.selected) return working || 'There was nothing to compare in this battle.';
    return `${working}These are estimates from ${this.selected.opinion.battles} imagined battles, `
      + 'in which both sides play on as Porygon would. They rate the position, not how often you would win from it, and they can be wrong.';
  }
}

interface Position {
  observer: Observer;
  request: Protocol.Request;
}

/** The battle as the player knew it when `request` was open. */
function positionAt({player, events}: Telling, request: number): Position {
  const observer = new Observer(player);
  for (const event of events) {
    if (event.type === 'update') {
      for (const line of event.lines) observer.observe(line);
    } else if (event.type === 'request') {
      const open = observer.request(event.payload);
      if (event.request === request) return {observer, request: open};
    }
  }
  throw new Error(`the battle has no request ${request}`);
}

function rated({observer, request}: Position, opinion: Opinion, option: RatedOption, played: boolean): HTMLElement {
  const [baseline] = opinion.options;
  const parts = option.choice.split(', ').flatMap((choice, slot) => {
    if (choice === 'pass') return [];
    const name = request.requestType === 'team' ? undefined : request.side?.pokemon[slot]?.name;
    return [element('p', {}, [
      name === undefined ? undefined : element('span', {class: 'plan-name', text: `${name}: `}),
      describeChoice(observer, request, slot, choice),
    ])];
  });
  const compared = played || !baseline ? 'What you did' : lead(baseline, option);
  const reasons = played || !baseline ? [] : differences(baseline, option);
  return element('article', {class: 'rated', data: {played: String(played)}}, [
    element('div', {class: 'rated-choice'}, parts),
    element('p', {class: 'rated-chance'}, [
      element('strong', {text: percent(option.chance)}),
      ' to win',
    ]),
    element('p', {class: 'rated-lead', text: compared}),
    ...reasons.map(text => element('p', {class: 'rated-reason', text})),
  ]);
}

function lead(played: RatedOption, option: RatedOption): string {
  const points = (option.chance - played.chance) * 100;
  if (Math.abs(option.chance - played.chance) <= Math.max(option.margin, NEARLY_EVEN)) return 'About the same as what you did';
  return `About ${Math.round(Math.abs(points))} points ${points > 0 ? 'better' : 'worse'} than what you did`;
}

/** Whose fainting during the turn sets `option` apart from what was played. */
function differences(played: RatedOption, option: RatedOption): string[] {
  const before = new Map(played.faints.map(faint => [key(faint), faint]));
  const after = new Map(option.faints.map(faint => [key(faint), faint]));
  return [...new Map([...before, ...after])]
    .map(([id, {own, pokemon}]) => ({own, pokemon, usual: before.get(id)?.chance ?? 0, now: after.get(id)?.chance ?? 0}))
    .filter(({usual, now}) => Math.abs(now - usual) >= TELLING_DIFFERENCE)
    .toSorted((a, b) => Math.abs(b.now - b.usual) - Math.abs(a.now - a.usual))
    .slice(0, REASONS)
    .map(({own, pokemon, usual, now}) =>
      `${own ? 'Your' : 'The foe’s'} ${pokemon} faints this turn in ${percent(now)} of them, not ${percent(usual)}.`);
}

function key({own, pokemon}: {own: boolean; pokemon: string}): string {
  return `${own ? 'own' : 'foe'} ${pokemon}`;
}

function percent(share: number): string {
  return `${Math.round(share * 100)}%`;
}
