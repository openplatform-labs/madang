import { createHash } from 'node:crypto';

const lineControls = /\p{Cc}+/gu;
const bodyControls = /(?![\n\t])\p{Cc}/gu;
const replyThread = /^[a-z0-9]{32}$/;

export function digest(value) {
  return createHash('sha256').update(JSON.stringify(value)).digest('hex');
}

function clip(value, limit, marker = '') {
  if (value.length <= limit) return value;
  const keep = limit - [...marker].length;
  let index = 0;
  let end = 0;
  let count = 0;
  for (const char of value) {
    if (count === keep) end = index;
    if (count === limit) return value.slice(0, end) + marker;
    count++;
    index += char.length;
  }
  return value;
}

function line(value, limit = 998) {
  return typeof value === 'string'
    ? clip(value.toWellFormed().replace(lineControls, ' ').trim(), limit, '…') || null
    : null;
}

function day(value) {
  if (typeof value !== 'string' || !/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(value) ||
      value.startsWith('0000')) return null;
  const parsed = new Date(value);
  return Number.isFinite(parsed.valueOf()) && parsed.toISOString().slice(0, 10) === value ? value : null;
}

function formatBody(message, photos) {
  const note = '사진 정보 일부를 줄였습니다.';
  const headings = [];
  let space = 5000 - [...note].length - 1;
  for (const photo of Array.isArray(photos) ? photos : []) {
    const name = line(photo?.name, 200);
    const bytes = photo?.bytes;
    if (!name || !Number.isSafeInteger(bytes) || bytes < 0) continue;
    const heading = `사진: ${name} (${bytes}바이트)`;
    space -= [...heading].length + 1;
    if (space < 0) {
      headings.push(note);
      break;
    }
    headings.push(heading);
  }
  const suffix = headings.length ? '\n\n' + headings.join('\n') : '';
  const body = typeof message === 'string'
    ? message.toWellFormed().replace(/\r\n?/g, '\n').replace(bodyControls, '').trim()
    : '';
  return (clip(body, 16000 - [...suffix].length, '\n[접수 내용을 줄였습니다.]') + suffix).trim() || null;
}

export function ticketRequest(ticket) {
  if (typeof ticket?.id !== 'string' || !ticket.id || !ticket.id.isWellFormed()) {
    return { aside: 'bad_ticket_id' };
  }
  if (ticket.kind !== 'repair' && ticket.kind !== 'followup') {
    return { aside: 'unknown_kind' };
  }
  const { email, email_confirmed: confirmed } = ticket.customer ?? {};
  const sender = line(email);
  const usable = sender && sender === email && /^[^\s@,;<>]+@[^\s@,;<>]+$/u.test(sender);
  const parts = {
    sender: usable ? sender : '주소 확인 불가',
    subject: line(ticket.title),
    body: formatBody(ticket.message, ticket.photos),
    is_verified: Boolean(usable && confirmed === true),
  };
  const key = `portal/${digest(ticket.id)}`;
  if (ticket.kind === 'followup') {
    if (!usable) return { aside: 'bad_sender' };
    if (typeof ticket.thread !== 'string' || !replyThread.test(ticket.thread)) {
      return { aside: 'unknown_thread' };
    }
    return {
      task: 'mail.reply', key,
      parts: { ...parts, reply: ticket.thread, is_automatic: false },
    };
  }
  const code = line(ticket.product?.code);
  const serial = line(ticket.product?.serial);
  return {
    task: 'service.portal', key,
    parts: {
      ...parts, product_code: code, serial, preferred_date: day(ticket.preferred_date),
      is_urgent: ticket.urgent === true,
      product_code_changed: code !== null && code !== ticket.product?.code,
      serial_changed: serial !== null && serial !== ticket.product?.serial,
    },
  };
}

export function replyKey({ no, mark }) {
  return `madang-${digest([no, mark])}`;
}
