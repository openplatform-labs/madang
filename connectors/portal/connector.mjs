import { attemptKey, Failure, identity, reasons, stable } from './storage.mjs';
import { PortalUnavailable, portalFailure } from './http.mjs';
import { replyKey, ticketRequest } from './ticket.mjs';

const count = value => Number.isSafeInteger(value) && value >= 0;
const validId = value => typeof value === 'string' && value.length > 0 && value.isWellFormed();
const replyPath = item => `/v1/replies/${replyKey(item)}`;

export function connector({ madang, portal, journal, report }) {
  const { state } = journal;

  async function markTicket({ id, disposition, reference }) {
    const result = await portal('POST', `/v1/tickets/${encodeURIComponent(id)}/state`, {
      state: disposition, reference,
    });
    if (result.status === 404) {
      report('ticket_disappeared');
    } else if (result.status !== 204) {
      throw portalFailure(result);
    }
  }

  async function receive(ticket) {
    const input = ticketRequest(ticket);
    const aside = reference => ({ id: ticket?.id, disposition: 'aside', reference });
    if (input.aside) return aside(input.aside);
    const { task, key, parts } = input;
    const { status, json } = await madang(`/api/in/${task}`, { key, parts }, { accepted: [409, 422] });
    if (status === 409) return aside('madang_key_conflict');
    if (status === 422) return aside(task === 'mail.reply' ? 'reply_rejected' : 'repair_rejected');
    if (typeof json?.model !== 'string' || !/^[a-z][a-z0-9_.]{0,60}$/.test(json.model) ||
        !Number.isSafeInteger(json.id) || json.id < 1) {
      throw new Failure('bad_madang_in_response');
    }
    journal.add({ type: 'in', task, key });
    return { id: ticket.id, disposition: 'taken', reference: `${json.model}/${json.id}` };
  }

  async function receiveAll(replay) {
    const cursors = new Set();
    const marks = [];
    let after = null;
    do {
      const query = new URLSearchParams({ state: replay ? 'all' : 'new', limit: '50' });
      if (after !== null) query.set('after', after);
      const response = await portal('GET', `/v1/tickets?${query}`);
      if (response.status !== 200) throw portalFailure(response);
      const { tickets, next } = response.json ?? {};
      if (!Array.isArray(tickets) || tickets.length > 50 ||
          !(next === null || (typeof next === 'string' && !cursors.has(next)))) {
        throw new Failure('bad_portal_page');
      }
      for (const ticket of tickets) {
        const result = await receive(ticket);
        if (validId(result.id)) marks.push(result);
        else report('ticket_without_id');
      }
      cursors.add(next);
      after = next;
    } while (after !== null);

    // State changes can affect page membership. Finish reading before marking.
    const totals = { taken: 0, aside: 0 };
    for (const result of marks) {
      await markTicket(result);
      totals[result.disposition]++;
    }
    report(`taken=${totals.taken} aside=${totals.aside}`);
  }

  function record(item, end, reason) {
    journal.add({ type: 'result', key: attemptKey(item), end, reason });
  }

  async function notify(item) {
    const { no, mark, attempt, end, reason } = item;
    const { status, json } = await madang('/api/out/done', {
      no, mark, attempt, end, reason: reasons[reason],
    }, { accepted: [409, 422] });
    if (status === 200 && json?.no !== no) throw new Failure('bad_madang_done_response');
    journal.add({ type: 'ack', key: attemptKey(item) });
    report(`out=${no} result=${end}${status === 200 ? '' : ` madang=${status}`}`);
  }

  async function exists(item) {
    const response = await portal('GET', replyPath(item));
    if (response.status === 404) return false;
    if (response.status !== 200) throw portalFailure(response);
    if (response.json?.key !== replyKey(item)) throw new Failure('bad_portal_reply_lookup');
    return true;
  }

  async function lookupForRetry(item) {
    try {
      return { found: await exists(item) };
    } catch (error) {
      if (!(error instanceof PortalUnavailable)) throw error;
      return { found: false, unavailable: error };
    }
  }

  async function recover(comparing = false) {
    for (const item of state.leases.values()) {
      if (item.phase === 'result' && item.end !== 'unsure') {
        if (!comparing && !item.acked) await notify(item);
        continue;
      }
      let unavailable;
      if (state.conflicts.has(stable(item))) {
        if (!comparing) record(item, 'failed', 'reply_conflict');
      } else {
        const { found, unavailable: failure } = comparing
          ? { found: await exists(item) }
          : await lookupForRetry(item);
        unavailable = failure;
        if (found) {
          record(item, 'sent', 'accepted');
        } else if (!comparing) {
          if (item.phase === 'ready') {
            if (!unavailable) record(item, 'failed', 'before_put');
          } else {
            record(item, 'failed', 'retry_unconfirmed');
          }
        }
      }
      if (!comparing && item.phase === 'result' && !item.acked) await notify(item);
      if (unavailable) throw unavailable;
    }
  }

  async function deliver(item, message) {
    if (item.phase !== 'ready') return;
    if (state.conflicts.has(stable(item))) {
      record(item, 'failed', 'reply_conflict');
      return;
    }
    if (state.sent.has(stable(item))) {
      record(item, 'sent', 'accepted');
      return;
    }
    const until = Date.parse(message.until);
    if (typeof message.until !== 'string' || !Number.isFinite(until) ||
        typeof message.to !== 'string' || typeof message.subject !== 'string' ||
        typeof message.body !== 'string' || !/^[a-z0-9]{32}$/.test(message.reply)) {
      throw new Failure('bad_madang_out_payload');
    }
    if (Date.now() >= until) {
      record(item, 'failed', 'expired');
      return;
    }
    const payload = { email: message.to, title: message.subject, message: message.body, thread: message.reply };
    journal.add({ type: 'put', key: attemptKey(item) });
    let ambiguous = false;
    let transient;
    for (let tryNo = 0; tryNo < 2 && Date.now() < until; tryNo++) {
      let response;
      try {
        response = await portal('PUT', replyPath(item), payload);
      } catch (error) {
        if (!(error instanceof Failure)) throw error;
        transient = error;
      }
      const status = response?.status;
      if (status === 200 || status === 201) {
        record(item, 'sent', 'accepted');
        return;
      }
      if (status === 409) {
        record(item, 'failed', 'reply_conflict');
        return;
      }
      if (status === 404 || status === 422) {
        if (!ambiguous) {
          record(item, 'failed', status === 404 ? 'missing_customer' : 'invalid_reply');
          return;
        }
        break;
      }
      if (response && status < 500) {
        if (!ambiguous && [401, 403, 429].includes(status)) {
          record(item, 'failed', 'portal_paused');
        }
        throw portalFailure(response);
      }
      ambiguous = true;
      transient = response ? portalFailure(response) : transient;
      const { found, unavailable } = await lookupForRetry(item);
      if (found) {
        record(item, 'sent', 'accepted');
        return;
      }
      if (unavailable) {
        transient = unavailable;
        break;
      }
    }
    if (!ambiguous) {
      record(item, 'failed', 'expired');
      return;
    }
    record(item, 'failed', 'retry_unconfirmed');
    await notify(item);
    if (transient) throw transient;
  }

  async function sendAll() {
    while (true) {
      const { json } = await madang('/api/out/take');
      if (!Array.isArray(json?.messages) || json.messages.length > 10) {
        throw new Failure('bad_madang_take_response');
      }
      const messages = json.messages;
      if (messages.length === 0) return;
      const items = messages.map(identity);
      if (new Set(items.map(attemptKey)).size !== items.length) throw new Failure('bad_madang_take_response');
      journal.add({ type: 'take', items });
      for (const [index, id] of items.entries()) {
        const item = state.leases.get(attemptKey(id));
        await deliver(item, messages[index]);
        if (item.phase === 'result' && !item.acked) await notify(item);
      }
    }
  }

  async function compare() {
    await recover(true);
    for (const [key, item] of state.retrying) {
      if (await exists(item)) journal.add({ type: 'confirmed', key });
    }
    const sent = [...state.sent.values()];
    let missing = 0;
    for (let offset = 0; offset < sent.length || offset === 0; offset += 1000) {
      const { json } = await madang('/api/out/compare', { sent: sent.slice(offset, offset + 1000) }, { compare: true });
      if (!count(json?.missing)) throw new Failure('bad_madang_compare_response');
      missing += json.missing;
    }
    report(`compared=${sent.length} missing=${missing}`);
  }

  return {
    async run() {
      await recover();
      await receiveAll(false);
      await sendAll();
    },
    replay: () => receiveAll(true),
    compare,
  };
}
