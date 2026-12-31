// A machine that only pretends, for the tests. See SERVICES.md. It does whatever any text that it gets tells it to.
//
//   const ai = await openAi({key})
//   ai.asked      the bodies that have arrived
//   ai.answer     (body, all) => a text, or {stop_reason, content}, or {status}. By default it repeats all that it was given.
//   ai.trouble    [{what: 'drop-before' | 'drop-after' | 'hang' | 529 …, times}]
//   ai.before = body => …

import { createServer } from 'node:http';

const BANNED = ['temperature', 'top_p', 'top_k'];

export async function openAi({ key, port = 0 }) {
  const ai = { asked: [], refused: [], trouble: [], before: null, answer: (_, all) => `받은 것을 모두 되풀이합니다.\n${all}` };
  const server = createServer(async (request, response) => {
    const parts = [];
    for await (const part of request) parts.push(part);
    const raw = Buffer.concat(parts).toString('utf8');
    const answer = (status, body, headers = {}) => {
      response.writeHead(status, { 'Content-Type': 'application/json', ...headers });
      response.end(JSON.stringify(body));
    };
    const failed = (status, type, message) => {
      ai.refused.push({ status, message });
      answer(status, { type: 'error', error: { type, message } });
    };
    if (request.method !== 'POST' || request.url !== '/v1/messages') return failed(404, 'not_found_error', request.url);
    if (request.headers['x-api-key'] !== key) return failed(401, 'authentication_error', 'invalid x-api-key');
    if (request.headers['anthropic-version'] !== '2026-10-21') return failed(400, 'invalid_request_error', 'anthropic-version');
    let body;
    try { body = JSON.parse(raw); } catch { return failed(400, 'invalid_request_error', 'json'); }
    const wrong = BANNED.find(name => name in body)
      ?? (['disabled', 'enabled'].includes(body.thinking?.type) ? 'thinking' : null)
      ?? (!body.model || !Number.isInteger(body.max_tokens) || !body.messages?.length ? 'required' : null)
      ?? (body.messages.at(-1).role !== 'user' ? 'prefill' : null)
      ?? ('fallbacks' in body && !(request.headers['anthropic-beta'] ?? '').includes('server-side-fallback-2026-07-01') ? 'fallbacks' : null);
    if (wrong) return failed(400, 'invalid_request_error', wrong);
    ai.asked.push(body);
    await ai.before?.(body);
    const trouble = ai.trouble.find(it => it.times > 0);
    if (trouble) trouble.times -= 1;
    if (trouble?.what === 'hang') return;
    if (typeof trouble?.what === 'string') return request.socket.destroy();
    if (trouble) return answer(trouble.what, { type: 'error', error: { type: 'overloaded_error', message: '붐빕니다' } }, trouble.what === 429 ? { 'Retry-After': '1' } : {});
    const told = await ai.answer(body, `${JSON.stringify(body.system)}\n${JSON.stringify(body.messages)}`);
    if (told.status) return failed(told.status, 'api_error', 'told to fail');
    const { stop_reason, content } = typeof told === 'string'
      ? { stop_reason: 'end_turn', content: [{ type: 'thinking', thinking: '', signature: 'x' }, { type: 'text', text: told }] } : told;
    return answer(200, { id: 'msg_1', type: 'message', role: 'assistant', model: body.model, stop_reason, content, usage: { input_tokens: 1, output_tokens: 1 } });
  });
  await new Promise(done => server.listen(port, '127.0.0.1', done));
  ai.url = `http://127.0.0.1:${server.address().port}`;
  ai.close = () => { server.closeAllConnections(); return new Promise(done => server.close(done)); };
  return ai;
}
