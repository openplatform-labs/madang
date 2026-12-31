// Pretends to be the customers' desk of PORTAL.md. It keeps everything in memory and says its port on the first line.
//   node service/portal.mjs KEY_FILE [PORT]
// A test imports `openPortal` instead, reaches into `tickets` and `replies`, and sets `trouble`.
import {readFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {pathToFileURL} from 'node:url';

const refused = (status, code, more = {}) => ({status, body: {error: {code, message: `refused: ${code}`}}, ...more});
const now = () => new Date().toISOString();

export async function openPortal(key, port = 0) {
  const tickets = new Map();
  const replies = new Map();
  /** Who has an account, by address. */
  const customers = new Set();
  const portal = {
    tickets, replies, customers,
    /** Called with `{method, path, body}` before a request (`when` is 'before') and after it was done ('after'). It may give
     *  'cut' to end the connection without an answer, or an answer like `{status: 503}`. */
    trouble: () => undefined,
    calls: [],
    add(ticket) {
      const whole = {kind: 'repair', created_at: now(), ...ticket};
      tickets.set(whole.id, {ticket: whole, state: 'new', reference: null});
      if (whole.customer?.email) customers.add(whole.customer.email);
    },
  };

  const answer = ({method, path, query, body}) => {
    const [, version, what, id, part, ...rest] = path.split('/').map(decodeURIComponent);
    if (version !== 'v1' || rest.length) return refused(404, 'no_such_path');
    if (method === 'GET' && what === 'tickets' && id === undefined) {
      const limit = Number(query.get('limit') ?? 50);
      const state = query.get('state') ?? 'new';
      if (!Number.isInteger(limit) || limit < 1 || limit > 50 || !['new', 'all'].includes(state)) return refused(422, 'bad_query');
      // The cursor is a place in the order of arrival, so marking tickets on the way moves nothing.
      const after = Number(query.get('after') ?? 0);
      if (!Number.isInteger(after)) return refused(422, 'bad_cursor');
      const all = [...tickets.values()].map((it, at) => ({...it, at: at + 1}));
      const open = all.filter(it => it.at > after && (state === 'all' || it.state === 'new'));
      const page = open.slice(0, limit);
      return {status: 200, body: {tickets: page.map(it => it.ticket), next: open.length > limit ? String(page.at(-1).at) : null}};
    }
    if (method === 'POST' && what === 'tickets' && part === 'state') {
      const found = tickets.get(id);
      if (!found) return refused(404, 'no_such_ticket');
      const {state, reference = null} = body ?? {};
      if (!['taken', 'aside'].includes(state) || (reference !== null && (typeof reference !== 'string' || [...reference].length > 100))) return refused(422, 'bad_state');
      Object.assign(found, {state, reference});
      return {status: 204};
    }
    if (what === 'replies' && id !== undefined && part === undefined) {
      if (!/^[A-Za-z0-9_-]{1,100}$/.test(id)) return refused(422, 'bad_key');
      const known = replies.get(id);
      if (method === 'GET') return known ? {status: 200, body: {key: id, created_at: known.created_at}} : refused(404, 'no_such_reply');
      if (method !== 'PUT') return refused(405, 'bad_method');
      const {email, title, message, thread = null} = body ?? {};
      const fits = (text, most) => typeof text === 'string' && text.length > 0 && [...text].length <= most;
      if (!fits(email, 320) || !fits(title, 200) || !fits(message, 8000) || (thread !== null && !fits(thread, 100))) return refused(422, 'bad_reply');
      if (known) return [known.email, known.title, known.message].join('\0') === [email, title, message].join('\0') ? {status: 200, body: {key: id}} : refused(409, 'other_reply');
      if (!customers.has(email)) return refused(404, 'no_such_customer');
      replies.set(id, {email, title, message, thread, created_at: now()});
      return {status: 201, body: {key: id}};
    }
    return refused(404, 'no_such_path');
  };

  const server = createServer(async (request, response) => {
    const chunks = [];
    try {
      for await (const chunk of request) chunks.push(chunk);
    } catch {
      return;
    }
    const url = new URL(request.url, 'http://portal');
    const asked = {method: request.method, path: url.pathname, query: url.searchParams};
    let result;
    try {
      asked.body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString('utf8')) : undefined;
    } catch {
      result = refused(422, 'bad_json');
    }
    portal.calls.push(asked);
    if (request.headers.authorization !== `Bearer ${key}`) result = refused(401, 'bad_key');
    result ??= await portal.trouble('before', asked);
    if (result === undefined) {
      result = answer(asked);
      result = await portal.trouble('after', asked, result) ?? result;
    }
    if (result === 'cut') return void request.socket.destroy();
    const text = result.body === undefined ? '' : JSON.stringify(result.body);
    response.writeHead(result.status, {'Content-Type': 'application/json; charset=utf-8', ...result.headers});
    response.end(text);
  });
  await new Promise(done => server.listen(port, '127.0.0.1', done));
  portal.url = `http://127.0.0.1:${server.address().port}`;
  portal.close = () => {
    server.closeAllConnections();
    server.close();
  };
  return portal;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const portal = await openPortal(readFileSync(process.argv[2], 'utf8').trim(), Number(process.argv[3] ?? 0));
  portal.add({id: 'T-1001', customer: {name: '한바다', email: 'han@bluesail.example', email_confirmed: true},
    product: {code: 'FIL-RB', serial: 'SN-7781'}, title: '고리가 닫히지 않습니다', message: '어제부터 닫히지 않습니다.\r\n사진을 붙입니다.',
    preferred_date: '2027-01-05', urgent: false, photos: [{name: 'ring.jpg', bytes: 182044}]});
  console.log(portal.url);
}
