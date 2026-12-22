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
const {BattleStream} = createRequire(oracle)('pokemon-showdown');
const writeLine = BattleStream.prototype._writeLine;
let installed = false;
let consumed = 0;
BattleStream.prototype._writeLine = function(type, line) {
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
process.on('beforeExit', () => {
    if (!process.exitCode && (!installed || consumed !== draws.length)) {
        throw new Error(`Oracle consumed ${consumed} of ${draws.length} draws`);
    }
});
