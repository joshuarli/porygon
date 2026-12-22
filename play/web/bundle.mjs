import {writeFile} from 'node:fs/promises';

import {bundle} from 'lightningcss';
import {build} from 'rolldown';

process.chdir(import.meta.dirname);
const [target, directory] = process.argv.slice(2);
const shared = {tsconfig: 'tsconfig.vendor.json', logLevel: 'warn'};

if (target === 'page') {
  await build({
    ...shared,
    input: 'src/main.ts',
    platform: 'browser',
    transform: {target: 'es2022'},
    output: {file: `${directory}/app.js`, format: 'esm', minify: true},
  });
  const {code, warnings} = bundle({filename: 'style/app.css', minify: true});
  if (warnings.length > 0) throw new Error(warnings.map(({message}) => message).join('\n'));
  await writeFile(`${directory}/app.css`, code);
} else if (target === 'conformance') {
  await build({
    ...shared,
    input: 'conformance/client.ts',
    platform: 'node',
    output: {file: `${directory}/client.mjs`, format: 'esm', sourcemap: true},
  });
} else {
  throw new Error('usage: node bundle.mjs page|conformance DIRECTORY');
}
