// Adapted from pikapro tools/showdown-oracle/oracle.mjs at bd86e07, MIT, see LICENSE.pikapro.
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {dirname, join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {checkSwitches} from './oracle_switches.mjs';

const path = process.argv[2];
if (!path || path === '--help' || path === '-h' || process.argv.length !== 3) {
    console.error('Usage: node tools/oracle_batch.mjs PATH/TO/oracle.mjs\n' +
        'Read one Gen 9 OU or Random Battle scenario per line and emit length-prefixed Showdown traces.\n' +
        'Use through the Rust oracle batch command in docs/qualification.md.');
    process.exit(path === '--help' || path === '-h' ? 0 : 2);
}
const oracle = resolve(path);
const root = dirname(oracle);
const digest = file => createHash('sha256').update(readFileSync(file)).digest('hex');
if (digest(oracle) !== '42a23dba9eaf884d37f31d93cb695faf80eef67563803c302faf27e6b93b714d' ||
    digest(join(root,'package-lock.json')) !== 'f42c1e412c5077d45457a6dfeeb8fc9d42c07d3eef59efeb79fc38ec3542fea6') {
    throw new Error('Expected the pinned pikapro oracle and lockfile');
}
const require = createRequire(oracle);
if (require.resolve('pokemon-showdown') !== join(root,'node_modules/pokemon-showdown/dist/sim/index.js')) {
    throw new Error('Expected the local Showdown installation');
}
const {Battle, BattleStream, Teams, TeamValidator} = require('pokemon-showdown');

async function replay({formatid, seed, teams, teamSeeds, choices, validate, draws}) {
    const registered = formatid === 'gen9ou' && validate === formatid && teamSeeds === undefined &&
        Array.isArray(teams) && teams.length === 2 && teams.every(t => typeof t === 'string');
    const generated = formatid === 'gen9randombattle' && teams === undefined && validate === undefined &&
        Array.isArray(teamSeeds) && teamSeeds.length === 2 &&
        teamSeeds.every(t => typeof t === 'string' && /^gen5,[0-9a-f]{16}$/.test(t));
    if ((!registered && !generated) || seed !== 'gen5,0000000000000000' ||
        !Array.isArray(choices) || !choices.length ||
        !Array.isArray(draws) || !draws.length || !draws.every(n => Number.isInteger(n) && n >= 0 && n <= 0xffffffff)) {
        throw new Error('Expected validated OU teams or two Random Battle seeds, choices and raw 32-bit draws');
    }
    const players = generated ? teamSeeds.map(seed => ({seed})) : teams.map(text => {
        const sets = Teams.import(text);
        if (!sets || sets.length !== 6) throw new Error('Expected six team members');
        const problems = new TeamValidator(validate).validateTeam(sets);
        if (problems) throw new Error(problems.join('\n'));
        return {team: Teams.pack(sets)};
    });
    const stream = new BattleStream({debug: false, noCatch: true});
    const log = [];
    const switches = [];
    stream.write('>start ' + JSON.stringify({formatid, seed}));
    const battle = stream.battle;
    let consumed = 0;
    battle.prng.rng.next = () => {
        if (consumed >= draws.length) throw new Error('Oracle requested an extra draw');
        return draws[consumed++];
    };
    const random = battle.prng.random.bind(battle.prng);
    battle.prng.random = (...args) => {
        const result = random(...args);
        const site = new Error().stack.split('\n').slice(2, 6)
            .map(l => l.trim().replace(/^at /, '').replace(/\(.*\/dist\//, '(').replace(/:\d+\)$/, ')'))
            .join(' < ');
        battle.add('rng', 'random', args.join(','), String(result), site);
        return result;
    };
    for (const [i,player] of players.entries()) {
        const name = 'p' + (i+1);
        stream.write('>player ' + name + ' ' + JSON.stringify({name,...player}));
    }
    for (const [index,choice] of choices.entries()) {
        if (!/^p[12] [^\r\n]+$/.test(choice)) throw new Error('Malformed choice');
        checkSwitches(Battle, battle, choice.slice(0,2), index+1, switches);
        stream.write('>' + choice);
    }
    if (!battle.ended || consumed !== draws.length) {
        throw new Error('Nonterminal battle or unused random draws');
    }
    stream.writeEnd();
    for await (const chunk of stream) {
        const [kind, ...lines] = chunk.split('\n');
        if (kind === 'update') log.push(...lines);
        if (kind !== 'sideupdate') continue;
        const [side,...messages] = lines;
        for (const line of messages) {
            if (line.startsWith('|error|')) throw new Error(side+' '+line);
            if (line.startsWith('|request|')) log.push('|request|'+side+'|'+line.slice(9));
        }
    }
    return log.concat(switches).join('\n') + '\n';
}

for await (const line of createInterface({input: process.stdin, crlfDelay: Infinity})) {
    let trace;
    let status = 0;
    try {
        trace = await replay(JSON.parse(line));
    } catch (error) {
        status = 1;
        trace = String(error.stack ?? error);
    }
    const header = Buffer.alloc(5);
    header[0] = status;
    header.writeUInt32BE(Buffer.byteLength(trace),1);
    process.stdout.write(header);
    if (!process.stdout.write(trace)) await once(process.stdout,'drain');
}
