import type {Protocol} from '@pkmn/protocol';

import {Arena, type Motion} from './arena';
import {CommandPanel, idlePanel, showNotice} from './command';
import {PROTOCOL_VERSION, type Envelope, type RecordStatus, type ServerEvent} from './contract';
import {button, byId} from './dom';
import {appendLog, clearLog} from './log';
import {Observer, type ObservedLine} from './observer';
import {ReviewPanel, type Telling} from './review';
import {follow, sendChoice, startNewBattle, startReview} from './service';

type Started = Extract<ServerEvent, {type: 'battle_started'}>;
type Ended = Extract<ServerEvent, {type: 'battle_ended'}>;

type Phase =
  | {kind: 'waiting'}
  | {kind: 'choosing'; number: number; request: Protocol.Request}
  | {kind: 'submitting'; number: number; request: Protocol.Request}
  | {kind: 'ended'; ended: Ended}
  | {kind: 'reviewing'; panel: ReviewPanel}
  | {kind: 'failed'; message: string};

interface Game {
  id: string;
  opponent: string;
  observer: Observer;
  arena: Arena;
  telling: Telling & {events: ServerEvent[]};
  phase: Phase;
  /** Events received but not shown yet. */
  queue: ServerEvent[];
  playing: boolean;
  hurrying: boolean;
  refusal: string | undefined;
}

const PAUSES: Partial<Record<string, number>> = {
  'move': 620,
  'switch': 560,
  'drag': 560,
  'faint': 700,
  'cant': 560,
  '-damage': 420,
  '-heal': 420,
  '-terastallize': 760,
  '-mega': 760,
  'turn': 120,
};
const TEXT_PAUSE = 380;
const RESULTS = {victory: 'You won!', defeat: 'You lost.', draw: 'It is a draw.'} as const;

let game: Game | undefined;
let live = false;

function begin(id: string, started: Started): void {
  if (started.protocol_version !== PROTOCOL_VERSION) {
    halt('This page is from another version of Porygon Play. Reload it.');
    return;
  }
  const observer = new Observer(started.player);
  if (game) game.queue = [];
  game = {
    id,
    opponent: started.opponent.name,
    observer,
    arena: new Arena(observer, started.format.active_per_side),
    telling: {player: started.player, activePerSide: started.format.active_per_side, events: []},
    phase: {kind: 'waiting'},
    queue: [],
    playing: false,
    hurrying: false,
    refusal: undefined,
  };
  clearLog();
  byId('caption').textContent = '';
  byId('turn').textContent = '';
  byId('chart').replaceChildren();
  document.body.dataset['result'] = 'none';
  byId('opponent-name').textContent = started.opponent.name;
  const budget = started.opponent.budget_ms;
  byId('opponent-about').textContent =
    started.opponent.description + (budget === undefined ? '' : ` It thinks for up to ${budget / 1000} s.`);
  setThinking(false);
  showPhase(game);
}

function receive({battle, event}: Envelope): void {
  if (event.type === 'battle_started') {
    begin(battle, event);
    return;
  }
  if (game?.id !== battle) return;
  if (event.type === 'opponent_thinking') {
    setThinking(event.thinking);
    return;
  }
  if (event.type === 'update' || event.type === 'request') game.telling.events.push(event);
  game.queue.push(event);
  if (!game.playing) void play(game);
}

async function play(current: Game): Promise<void> {
  current.playing = true;
  try {
    for (let event = current.queue.shift(); event; event = current.queue.shift()) {
      if (event.type === 'update') await showUpdate(current, event.lines);
      else apply(current, event);
      if (game !== current) return;
    }
  } finally {
    current.playing = false;
    current.hurrying = false;
  }
  showPhase(current);
}

function apply(current: Game, event: ServerEvent): void {
  switch (event.type) {
    case 'request': {
      const request = current.observer.request(event.payload);
      current.phase = event.needs_choice ? {kind: 'choosing', number: event.request, request} : {kind: 'waiting'};
      current.arena.update();
      break;
    }
    case 'choice_accepted':
      current.phase = {kind: 'waiting'};
      current.refusal = undefined;
      break;
    case 'battle_ended':
      current.phase = {kind: 'ended', ended: event};
      break;
    case 'battle_failed':
      current.phase = {kind: 'failed', message: event.message};
      break;
    case 'review_started': {
      const panel = new ReviewPanel(current.telling, event.decisions, () => leave(current));
      current.phase = {kind: 'reviewing', panel};
      break;
    }
    case 'decision_reviewed':
      if (current.phase.kind === 'reviewing') current.phase.panel.add(event);
      break;
    case 'review_failed':
      if (current.phase.kind === 'reviewing') current.phase.panel.fail(event.message);
      else current.refusal = event.message;
      break;
    case 'battle_started': case 'update': case 'opponent_thinking':
      break;
  }
}

async function showUpdate(current: Game, lines: readonly string[]): Promise<void> {
  const animated = live;
  if (animated) {
    idlePanel(current.observer, 'The turn is playing out.', [
      button({class: 'secondary'}, ['Skip ahead'], () => {
        current.hurrying = true;
      }),
    ]);
    current.arena.offerTargets([], () => undefined);
  }
  for (const line of lines) {
    const observed = current.observer.observe(line);
    if (observed.args[0] === 'turn') byId('turn').textContent = `Turn ${observed.args[1]}`;
    appendLog(observed.log);
    const caption = observed.log.filter(({kind}) => kind !== 'turn').map(({text}) => text).join(' ');
    if (caption) byId('caption').textContent = caption;
    if (!animated || current.hurrying) continue;
    current.arena.update();
    const motion = motionOf(observed);
    if (motion) current.arena.play(motion.ident, motion.motion);
    await pause(PAUSES[observed.args[0]] ?? (caption ? TEXT_PAUSE : 0));
    if (game !== current) return;
  }
  current.arena.update();
}

function motionOf({args}: ObservedLine): {ident: string; motion: Motion} | undefined {
  switch (args[0]) {
    case 'move':
      return {ident: args[1], motion: 'attack'};
    case '-damage':
      return {ident: args[1], motion: 'hit'};
    case '-heal':
      return {ident: args[1], motion: 'heal'};
    case '-terastallize': case '-mega': case '-formechange': case 'detailschange':
      return {ident: args[1], motion: 'transform'};
    default:
      return undefined;
  }
}

function pause(duration: number): Promise<void> {
  return duration ? new Promise(resolve => setTimeout(resolve, duration)) : Promise.resolve();
}

function showPhase(current: Game): void {
  const {phase, observer, arena} = current;
  document.body.dataset['phase'] = phase.kind;
  if (phase.kind !== 'choosing' && phase.kind !== 'reviewing') arena.offerTargets([], () => undefined);
  switch (phase.kind) {
    case 'choosing': {
      const {number, request} = phase;
      const choose = (choice: string) => submit(current, number, request, choice);
      new CommandPanel(observer, arena, request, choose, current.refusal).render();
      break;
    }
    case 'submitting': case 'waiting':
      idlePanel(observer, `Waiting for ${current.opponent}.`, []);
      break;
    case 'ended':
      byId('caption').textContent = RESULTS[phase.ended.result];
      document.body.dataset['result'] = phase.ended.result;
      idlePanel(observer, `${RESULTS[phase.ended.result]} ${recordText(phase.ended.record)}`, [
        button({class: 'secondary'}, ['Review battle'], () => review(current)),
        button({class: 'primary'}, ['New battle'], () => leave(current)),
      ]);
      showNotice(current.refusal ?? `Seed ${phase.ended.seed}`);
      break;
    case 'reviewing':
      document.body.dataset['result'] = 'none';
      break;
    case 'failed':
      idlePanel(observer, `This battle had to stop: ${phase.message}.`, [
        button({class: 'primary'}, ['New battle'], () => leave(current)),
      ]);
      break;
  }
}

function recordText(record: RecordStatus): string {
  switch (record.status) {
    case 'verified':
      return 'The replay was saved and verified.';
    case 'diverged':
      return 'The battle was saved, but its replay does not match.';
    case 'not_saved':
      return `The battle was not saved: ${record.message}.`;
  }
}

function submit(current: Game, number: number, request: Protocol.Request, choice: string): void {
  current.phase = {kind: 'submitting', number, request};
  current.refusal = undefined;
  showPhase(current);
  void sendChoice({battle: current.id, request: number, choice}).then(refused => {
    if (!refused || game !== current) return;
    current.refusal = refused.message;
    if (current.phase.kind === 'submitting' && current.phase.number === number) {
      current.phase = {kind: 'choosing', number, request};
    }
    if (!current.playing) showPhase(current);
  });
}

function review(current: Game): void {
  void startReview({battle: current.id}).then(refused => {
    if (refused && game === current) showNotice(refused.message);
  });
}

function leave(current: Game): void {
  byDialog().close();
  void startNewBattle({battle: current.id}).then(refused => {
    if (refused && game === current) showNotice(refused.message);
  });
}

function byDialog(): HTMLDialogElement {
  const dialog = byId('leave');
  if (!(dialog instanceof HTMLDialogElement)) throw new Error('#leave is not a dialog');
  return dialog;
}

function setThinking(thinking: boolean): void {
  byId('thinking').dataset['on'] = String(thinking);
}

function halt(reason: string): void {
  byId('trouble').textContent = reason;
}

byId('new-battle').addEventListener('click', () => {
  if (!game) return;
  if (['ended', 'reviewing', 'failed'].includes(game.phase.kind)) leave(game);
  else byDialog().showModal();
});
byId('leave-confirm').addEventListener('click', () => {
  if (game) leave(game);
});
byId('leave-cancel').addEventListener('click', () => byDialog().close());

window.addEventListener('error', ({message}) => halt(`The page could not show the battle: ${message}`));
window.addEventListener('unhandledrejection', ({reason}) => halt(`The page could not show the battle: ${String(reason)}`));

follow({
  onEnvelope: receive,
  onLive: () => {
    live = true;
  },
  onConnection: connected => {
    if (!connected) live = false;
    halt(connected ? '' : 'The battle service is not answering. Is `make play` still running?');
  },
  onUnreadable: reason => halt(`This page does not match the running service. Reload it. (${reason})`),
});
