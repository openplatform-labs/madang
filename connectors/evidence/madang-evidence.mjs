// node connectors/evidence/madang-evidence.mjs --config FILE [init|run|accept|new-key|heads]
import { readFileSync } from 'node:fs';
import http from 'node:http';
import { dirname, resolve } from 'node:path';
import { keeper } from './keeper.mjs';
import { Failure, init, open, token } from './store.mjs';

const COMMANDS = ['init', 'run', 'accept', 'new-key', 'heads'];
const MOST = 8 * 1024 * 1024;

function configuration(args) {
  const [flag, file, command = 'run', ...extra] = args;
  if (flag !== '--config' || !file || extra.length || !COMMANDS.includes(command)) {
    throw new Failure(`usage: node connectors/evidence/madang-evidence.mjs --config FILE [${COMMANDS.join('|')}]`);
  }
  const path = resolve(file);
  let config;
  let url;
  try {
    config = JSON.parse(readFileSync(path, 'utf8'));
    url = new URL(config.madangUrl);
  } catch {
    throw new Failure('bad_config');
  }
  if (['madangTokenFile', 'stateDir'].some(name => typeof config[name] !== 'string' || !config[name])) {
    throw new Failure('bad_config');
  }
  // The token goes along, and nothing here is encrypted.
  if (url.protocol !== 'http:' || url.hostname !== '127.0.0.1' || url.pathname !== '/') {
    throw new Failure('bad_madang_endpoint');
  }
  const near = name => resolve(dirname(path), config[name]);
  return { command, url, tokenFile: near('madangTokenFile'), dir: near('stateDir') };
}

function client(url, bearer) {
  return (what, value) => new Promise((done, fail) => {
    const body = Buffer.from(JSON.stringify(value));
    const request = http.request(url, {
      path: `/api/ask/evidence/${what}`, method: 'POST', agent: false, signal: AbortSignal.timeout(60000),
      headers: {
        Authorization: `Bearer ${bearer}`, 'Content-Type': 'application/json', 'Content-Length': body.length,
        'X-Madang': '1',
      },
    });
    request.on('error', () => fail(new Failure('madang_connection_failed')));
    request.on('response', response => {
      const chunks = [];
      let length = 0;
      response.on('error', () => fail(new Failure('madang_connection_failed')));
      response.on('data', chunk => {
        length += chunk.length;
        if (length > MOST) request.destroy();
        else chunks.push(chunk);
      });
      response.on('end', () => {
        if (response.statusCode !== 200) return fail(new Failure(`madang_http_${response.statusCode}`));
        try {
          done(JSON.parse(Buffer.concat(chunks).toString('utf8')));
        } catch {
          fail(new Failure('bad_madang_response'));
        }
      });
    });
    request.end(body);
  });
}

async function main(args) {
  const { command, url, tokenFile, dir } = configuration(args);
  if (command === 'init') {
    init(dir);
    console.log('initialized');
    return;
  }
  const store = open(dir);
  try {
    const ask = client(url, token(tokenFile));
    const own = keeper({ ask, store, report: text => console.log(text) });
    if (command === 'heads') {
      const { seller } = await ask('who', {});
      console.log(JSON.stringify(own.heads(seller)));
    } else {
      await own[command === 'new-key' ? 'newKey' : command]();
    }
  } finally {
    store.close();
  }
}

try {
  await main(process.argv.slice(2));
} catch (error) {
  const codes = { ENOENT: 'required_file_missing', EEXIST: 'state_directory_exists', EACCES: 'file_access_denied' };
  console.error(error instanceof Failure ? error.message : codes[error.code] ?? 'connector_error');
  process.exitCode = 1;
}
