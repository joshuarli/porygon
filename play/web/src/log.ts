import {byId, element} from './dom';
import type {LogLine} from './observer';

const NEAR_END = 40;

export function clearLog(): void {
  byId('log').replaceChildren();
}

/** Scrolls to where the turn begins. */
export function showTurn(turn: number): void {
  const log = byId('log');
  const heading = [...log.querySelectorAll('h2')].find(({textContent}) => textContent === `Turn ${turn}`);
  if (heading) log.scrollTop = heading.offsetTop - log.offsetTop;
}

/** Adds lines, following the end of the log unless the player has scrolled back. */
export function appendLog(lines: readonly LogLine[]): void {
  const log = byId('log');
  const following = log.scrollHeight - log.scrollTop - log.clientHeight < NEAR_END;
  log.append(...lines.map(({kind, text}) =>
    kind === 'turn' ? element('h2', {text}) : element('p', {text, data: {kind}})));
  if (following) log.scrollTop = log.scrollHeight;
}
