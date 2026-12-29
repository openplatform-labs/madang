// The mock as an HTTP server: real assets, the headers and checks of the real server, and switches for failures.
import {createServer} from 'node:http';
import {readFile} from 'node:fs/promises';
import {createValidator} from '../../tools/validator.mjs';
import {MockApp} from './app.mjs';

const ASSETS = new URL('../../../assets/', import.meta.url);
const TYPES = {html: 'text/html', js: 'text/javascript', css: 'text/css', svg: 'image/svg+xml'};
export const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; font-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
const HEADERS = {'content-security-policy': CSP, 'x-content-type-options': 'nosniff', 'cache-control': 'no-store'};

const read = async request => {
  const parts = [];
  for await (const part of request) parts.push(part);
  return Buffer.concat(parts).toString('utf8');
};

export async function startMock(port = 0, {admin = false} = {}) {
  const validator = createValidator();
  const checked = new Map();
  const headers = admin ? {...HEADERS, 'content-security-policy': CSP.replace("connect-src 'self'", "connect-src 'self' https://raw.githubusercontent.com")} : HEADERS;
  const mock = {
    app: new MockApp(),
    /** Every accepted request body, and what was wrong with requests or answers. */
    requests: [], problems: [],
    /** Milliseconds before each answer, and what happens to the next answers: 'drop' (acted, answer lost) or a status code. */
    delay: 0, failures: [], pending: 0,
    actions: () => mock.requests.flatMap(r => r.messages).flatMap(m => (m.action ? [m.action] : [])),
    reset() {
      checked.clear();
      Object.assign(mock, {app: new MockApp(), requests: [], problems: [], delay: 0, failures: [], session: validator.session()});
    },
    session: validator.session(),
  };

  async function a2ui(request, response) {
    if (request.headers['x-madang'] !== '1' || request.headers['content-type'] !== 'application/json') return response.writeHead(403, headers).end();
    const body = JSON.parse(await read(request));
    mock.requests.push(body);
    mock.problems.push(...validator.checkRequest(body).map(p => `request: ${p}`));
    if (mock.delay) await new Promise(done => setTimeout(done, mock.delay));
    const failure = mock.failures.shift();
    if (typeof failure === 'number') return response.writeHead(failure, headers).end();
    const {rid} = body.metadata;
    if (!body.messages.length && !checked.has(rid)) {
      checked.clear();
      mock.session = validator.session();
    }
    const override = await mock.app.replyForTest?.(body.messages[0]?.action, body);
    if (typeof override === 'number') return response.writeHead(override, headers).end();
    const messages = override ?? mock.app.handle(body);
    const status = mock.app.expired ? 401 : 200;
    const reply = JSON.stringify({messages});
    // Replays must be byte-for-byte identical. They must not apply the same surface changes twice.
    const first = checked.get(rid);
    if (first === undefined) {
      mock.problems.push(...mock.session.check(messages).map(p => `answer: ${p}`));
      checked.set(rid,reply);
    } else if (first !== reply) {
      mock.problems.push('answer: a repeated request returned a different reply');
    }
    if (failure === 'drop') return request.socket.destroy();
    response.writeHead(status, {...headers, 'content-type': 'application/json'}).end(reply);
  }

  const server = createServer((request, response) => {
    const {pathname} = new URL(request.url, 'http://mock');
    if (request.method === 'POST' && pathname === '/a2ui') {
      mock.pending++;
      a2ui(request, response).catch(error => {
        mock.problems.push(`mock: ${error.stack}`);
        if (!response.headersSent) response.writeHead(500, headers);
        response.end();
      }).finally(() => mock.pending--);
      return;
    }
    const file = pathname === '/' ? (admin ? 'admin.html' : 'index.html') : pathname.slice(1);
    const type = /^[\w-]+\.\w+$/.test(file) && TYPES[file.split('.')[1]];
    if (!type) return void response.writeHead(404, headers).end();
    readFile(new URL(file, ASSETS)).then(data => response.writeHead(200, {...headers, 'content-type': `${type}; charset=utf-8`}).end(data), () => response.writeHead(404, headers).end());
  });
  await new Promise(done => server.listen(port, '127.0.0.1', done));
  mock.url = `http://127.0.0.1:${server.address().port}`;
  mock.close = () => {
    server.closeAllConnections();
    server.close();
  };
  return mock;
}
