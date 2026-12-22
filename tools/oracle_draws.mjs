import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const [, oracle, file] = process.argv;
const {draws} = JSON.parse(readFileSync(file, 'utf8'));
if (!Array.isArray(draws) || !draws.length || !draws.every(n => Number.isInteger(n) && n >= 0 && n <= 0xffffffff)) {
    throw new Error('Expected the archived raw 32-bit draws');
}
if (!process.env.PIKAPRO_ORACLE_TRACE || !process.env.PIKAPRO_ORACLE_REQUESTS) {
    throw new Error('The oracle must emit both requests and draw sites');
}
const {Battle, BattleStream} = createRequire(oracle)('pokemon-showdown');
const writeLine = BattleStream.prototype._writeLine;
let installed = false;
let consumed = 0;
let choice = 0;
const switches = [];

function checkSwitches(battle, id) {
    const request = battle.getSide(id).activeRequest;
    if (!request?.active?.[0]?.maybeTrapped) return;
    for (const [slot, mon] of request.side.pokemon.entries()) {
        if (mon.active || mon.condition === '0 fnt') continue;
        const copy = Battle.fromJSON(battle.toJSON());
        const side = copy.getSide(id);
        const updates = [];
        copy.send = (kind, text) => updates.push([kind, text]);
        const accepted = side.choose(`switch ${slot + 1}`);
        if (accepted) {
            if (updates.length || !side.choice.cantUndo || side.choice.actions[0].target.position !== slot) {
                throw new Error(`Unexpected switch at choice ${choice}`);
            }
        } else {
            const active = side.activeRequest.active[0];
            if (!active.trapped || active.maybeTrapped || !side.activeRequest.update ||
                updates.length !== 2 || updates.some(([kind]) => kind !== 'sideupdate') ||
                !updates[0][1].startsWith(`${id}\n|error|[Unavailable choice] Can't switch: The active Pokémon is trapped`) ||
                !updates[1][1].startsWith(`${id}\n|request|`)) {
                throw new Error(`Unexpected refusal at choice ${choice}`);
            }
        }
        switches.push(`|switchcheck|${choice}|${id}|${slot + 1}|${accepted ? 'accepted' : 'trapped'}`);
    }
}

BattleStream.prototype._writeLine = function(type, line) {
    if (type === 'p1' || type === 'p2') {
        ++choice;
        checkSwitches(this.battle, type);
    }
    const result = writeLine.call(this, type, line);
    if (type === 'start') {
        if (installed) throw new Error('Expected only one battle');
        installed = true;
        this.battle.prng.rng.next = () => {
            if (consumed >= draws.length) throw new Error('Oracle requested an extra draw');
            return draws[consumed++];
        };
    }
    return result;
};
process.once('beforeExit', () => {
    if (!process.exitCode && (!installed || consumed !== draws.length)) {
        throw new Error(`Oracle consumed ${consumed} of ${draws.length} draws`);
    }
    if (!process.exitCode && switches.length) process.stdout.write(switches.join('\n') + '\n');
});
