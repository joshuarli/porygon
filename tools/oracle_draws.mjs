import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {checkSwitches} from './oracle_switches.mjs';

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

BattleStream.prototype._writeLine = function(type, line) {
    if (type === 'p1' || type === 'p2') {
        ++choice;
        checkSwitches(Battle, this.battle, type, choice, switches);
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
