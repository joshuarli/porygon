import {Battle, type Pokemon, type Side} from '@pkmn/client';
import {Generations} from '@pkmn/data';
import {Dex} from '@pkmn/dex';
import {Protocol, type ArgType, type BattleArgsKWArgType} from '@pkmn/protocol';
import {LogFormatter} from '@pkmn/view';

import type {PlayerSlot} from './contract';

const generations = new Generations(Dex);

export interface LogLine {
  kind: 'turn' | 'major' | 'minor';
  text: string;
}

export interface ObservedLine {
  args: ArgType;
  kwArgs: BattleArgsKWArgType;
  log: LogLine[];
}

/** Everything the player may know, built only from the protocol the player's side receives. */
export class Observer {
  readonly battle = new Battle(generations);
  readonly player: Side;
  readonly foe: Side;
  private readonly formatter: LogFormatter;

  constructor(player: PlayerSlot) {
    this.player = this.battle[player];
    this.foe = this.battle[player === 'p1' ? 'p2' : 'p1'];
    this.formatter = new LogFormatter(player, this.battle);
  }

  observe(line: string): ObservedLine {
    const {args, kwArgs} = Protocol.parseBattleLine(line);
    const text = this.formatter.formatText(args, kwArgs, true);
    this.battle.add(args, kwArgs);
    return {args, kwArgs, log: logLines(text)};
  }

  request(payload: string): Protocol.Request {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- the parser brands its input and offers no constructor
    const request = Protocol.parseRequest(payload as Protocol.RequestJSON);
    // The first update only names Pokémon it has not met; the second fills in their HP, ability, item and moves.
    this.battle.update(request);
    this.battle.update(request);
    // The request marks the first Pokémon as active before any was sent out.
    if (request.requestType === 'team') this.player.active = this.player.active.map(() => null);
    return request;
  }

  pokemon(ident: string | undefined): Pokemon | undefined {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- the client brands its input and offers no constructor
    return this.battle.getPokemon(ident as Parameters<Battle['getPokemon']>[0]) ?? undefined;
  }
}

function logLines(text: string): LogLine[] {
  const lines: LogLine[] = [];
  for (const line of text.split('\n')) {
    const plain = line.replaceAll('**', '').replace(/\|\|[^|]*\|\|([^|]*)\|\|/g, '$1').trim();
    if (!plain) continue;
    const turn = /^==\s*(.*?)\s*==$/.exec(plain);
    if (turn?.[1] !== undefined) lines.push({kind: 'turn', text: turn[1]});
    else lines.push({kind: line.startsWith('  ') ? 'minor' : 'major', text: plain});
  }
  return lines;
}
