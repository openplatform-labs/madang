// The mock as an HTTP server: real assets, the headers and checks of the real server, and switches for failures.
import {createServer} from 'node:http';
import {readFile} from 'node:fs/promises';
import {createValidator} from '../../tools/validator.mjs';
import {MockApp} from './app.mjs';

const ASSETS = new URL('../../../assets/', import.meta.url);
const TYPES = {'/': ['index.html', 'text/html; charset=utf-8'], '/app.js': ['app.js', 'text/javascript; charset=utf-8'], '/app.css': ['app.css', 'text/css; charset=utf-8']};
export const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; font-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
const HEADERS = {'content-security-policy': CSP, 'x-content-type-options': 'nosniff', 'cache-control': 'no-store'};

const read = async request => {
  const parts = [];
  for await (const part of request) parts.push(part);
  return Buffer.concat(parts).toString('utf8');
};

export async function startMock(port = 0) {
  const validator = createValidator();
  const mock = {
    app: new MockApp(),
    /** Every accepted request body, and what was wrong with requests or answers. */
    requests: [], problems: [],
    /** Milliseconds before each answer, and what happens to the next answers: 'drop' (acted, answer lost) or a status code. */
    delay: 0, failures: [],
    actions: () => mock.requests.flatMap(r => r.messages).flatMap(m => (m.action ? [m.action] : [])),
    reset() {
      Object.assign(mock, {app: new MockApp(), requests: [], delay: 0, failures: [], session: validator.session()});
    },
    session: validator.session(),
  };

  async function a2ui(request, response) {
    if (request.headers['x-madang'] !== '1' || request.headers['content-type'] !== 'application/json') return response.writeHead(403, HEADERS).end();
    const body = JSON.parse(await read(request));
    mock.requests.push(body);
    mock.problems.push(...validator.checkRequest(body).map(p => `request: ${p}`));
    if (mock.delay) await new Promise(done => setTimeout(done, mock.delay));
    const failure = mock.failures.shift();
    if (typeof failure === 'number') return response.writeHead(failure, HEADERS).end();
    if (!body.messages.length) mock.session = validator.session();
    const repeated = mock.app.answers.has(body.metadata.rid);
    const messages = mock.app.handle(body);
    const status = mock.app.expired ? 401 : 200;
    if (!repeated) mock.problems.push(...mock.session.check(messages).map(p => `answer: ${p}`));
    if (failure === 'drop') return request.socket.destroy();
    response.writeHead(status, {...HEADERS, 'content-type': 'application/json'}).end(JSON.stringify({messages}));
  }

  const server = createServer((request, response) => {
    const {pathname} = new URL(request.url, 'http://mock');
    if (request.method === 'POST' && pathname === '/a2ui') {
      a2ui(request, response).catch(error => {
        mock.problems.push(`mock: ${error.stack}`);
        response.writeHead(500, HEADERS).end();
      });
      return;
    }
    const [file, type] = TYPES[pathname] ?? [];
    if (!file) return void response.writeHead(404, HEADERS).end();
    readFile(new URL(file, ASSETS)).then(data => response.writeHead(200, {...HEADERS, 'content-type': type}).end(data), () => response.writeHead(500).end());
  });
  await new Promise(done => server.listen(port, '127.0.0.1', done));
  mock.url = `http://127.0.0.1:${server.address().port}`;
  mock.close = () => {
    server.closeAllConnections();
    server.close();
  };
  return mock;
}
