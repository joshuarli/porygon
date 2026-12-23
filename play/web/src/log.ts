import type {Battle} from '@pkmn/client';

import {moveDetails, text} from './details';
import {byId, element} from './dom';
import type {LogLine, Subject} from './observer';
import {explain} from './tooltip';

const NEAR_END = 40;

let following = true;

export function clearLog(): void {
  byId('log').replaceChildren();
  following = true;
}

/** Keeps the end of the log in view, also when its size changes, unless the player has scrolled back. */
export function followLog(): void {
  const log = byId('log');
  log.addEventListener('scroll', () => {
    following = log.scrollHeight - log.scrollTop - log.clientHeight < NEAR_END;
  });
  new ResizeObserver(() => showEnd(log)).observe(log);
}

function showEnd(log: HTMLElement): void {
  if (following) log.scrollTop = log.scrollHeight;
}

export function appendLog(battle: Battle, lines: readonly LogLine[]): void {
  const log = byId('log');
  log.append(...lines.map(({kind, text: line, subject}) => {
    if (kind === 'turn') return element('h2', {text: line});
    const node = element('p', {text: line, data: {kind, explained: String(subject !== undefined)}});
    return subject ? explain(node, () => subjectDetails(battle, subject)) : node;
  }));
  showEnd(log);
}

function subjectDetails(battle: Battle, subject: Subject): Node[] {
  switch (subject.effectType) {
    case 'Move':
      return moveDetails(subject, subject.type, battle);
    case 'Ability': case 'Item':
      return text(subject.name, `${subject.effectType}. ${subject.shortDesc || subject.desc}`);
  }
}
