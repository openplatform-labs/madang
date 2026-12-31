// A chat service that only pretends, for the tests. See SERVICES.md.
//
//   const chat = await openChat({token, rooms: {C1: ['U1']}, pageSize: 2})
//   chat.said              what has arrived, as {to, text, body}
//   chat.trouble           [{on: 'chat.postMessage', what: 'drop-after' | 'drop-before' | 503 | 429 | 'invalid_auth' …, times}]
//   chat.before = (method, body) => …   runs before the answer, so that somebody can leave the room at the worst moment

import { createServer } from 'node:http';

const bodyOf = async request => {
  const parts = [];
  for await (const part of request) parts.push(part);
  return Buffer.concat(parts).toString('utf8');
};

export async function openChat({ token, rooms, people = null, pageSize = 100, port = 0 }) {
  const chat = { said: [], calls: [], rooms, trouble: [], before: null };
  const server = createServer(async (request, response) => {
    const url = new URL(request.url, 'http://chat.invalid');
    const method = url.pathname.replace(/^\/api\//, '');
    const raw = await bodyOf(request);
    const answer = (status, body, headers = {}) => {
      response.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', ...headers });
      response.end(JSON.stringify(body));
    };
    const failed = error => answer(200, { ok: false, error });
    chat.calls.push({ method, query: url.search, raw });
    if (request.headers.authorization !== `Bearer ${token}`) return failed('invalid_auth');
    let body = {};
    if (request.method === 'POST') {
      if (!/^application\/json/.test(request.headers['content-type'] ?? '')) return failed('invalid_form_data');
      try { body = JSON.parse(raw); } catch { return failed('invalid_json'); }
    }
    await chat.before?.(method, body);
    const trouble = chat.trouble.find(it => it.on === method && it.times > 0);
    if (trouble) trouble.times -= 1;
    if (trouble?.what === 'drop-before') return request.socket.destroy();
    if (trouble?.what === 429) return answer(429, { ok: false, error: 'ratelimited' }, { 'Retry-After': '1' });
    if (typeof trouble?.what === 'number') return answer(trouble.what, {});
    if (trouble && trouble.what !== 'drop-after') return failed(trouble.what);
    if (method === 'conversations.members') {
      const members = chat.rooms[url.searchParams.get('channel')];
      if (!members) return failed('channel_not_found');
      const from = Number(url.searchParams.get('cursor') || 0);
      const size = Math.min(pageSize, Number(url.searchParams.get('limit') || 100));
      const next = from + size < members.length ? String(from + size) : '';
      return answer(200, { ok: true, members: members.slice(from, from + size), response_metadata: { next_cursor: next } });
    }
    if (method === 'chat.postMessage') {
      if (typeof body.text !== 'string' || !body.text) return failed('no_text');
      if (people && !people.includes(body.channel)) return failed('channel_not_found');
      chat.said.push({ to: body.channel, text: body.text, body });
      if (trouble) return request.socket.destroy();
      return answer(200, { ok: true, channel: `D-${body.channel}`, ts: `${Date.now() / 1000}` });
    }
    return failed('unknown_method');
  });
  await new Promise(done => server.listen(port, '127.0.0.1', done));
  chat.url = `http://127.0.0.1:${server.address().port}/api/`;
  chat.close = () => { server.closeAllConnections(); return new Promise(done => server.close(done)); };
  return chat;
}
