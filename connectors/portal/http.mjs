import http from 'node:http';
import https from 'node:https';
import { Failure } from './storage.mjs';

export class PortalUnavailable extends Failure {}

const loopback = new Set(['127.0.0.1', 'localhost', '[::1]']);
export function origin(value, madang = false) {
  let url;
  try {
    url = new URL(value);
  } catch {
    throw new Failure('bad_endpoint');
  }
  if (url.username || url.password || url.pathname !== '/' || url.search || url.hash) {
    throw new Failure('bad_endpoint');
  }
  if (madang) {
    if (url.protocol !== 'http:' || !['127.0.0.1', 'localhost'].includes(url.hostname)) {
      throw new Failure('bad_madang_endpoint');
    }
  } else if (url.protocol !== 'https:' && !(url.protocol === 'http:' && loopback.has(url.hostname))) {
    throw new Failure('portal_tls_required');
  }
  if (url.protocol === 'http:' && url.hostname === 'localhost') url.hostname = '127.0.0.1';
  return url;
}

export function transport(base, bearer, madang = false) {
  const limit = madang ? 2 * 1024 * 1024 : 64 * 1024 * 1024;
  return async (method, path, value) => new Promise((resolve, reject) => {
    const body = value === undefined ? null : Buffer.from(JSON.stringify(value));
    const headers = { Authorization: `Bearer ${bearer}`, Accept: 'application/json' };
    if (body) {
      headers['Content-Type'] = 'application/json';
      headers['Content-Length'] = body.length;
    }
    if (madang) headers['X-Madang'] = '1';
    const client = base.protocol === 'https:' ? https : http;
    const badNetwork = () => reject(madang
      ? new Failure('madang_connection_failed')
      : new PortalUnavailable('portal_connection_failed'));
    const request = client.request(base, {
      path, method, headers, agent: false, rejectUnauthorized: true,
    });
    const timer = setTimeout(() => request.destroy(), 15000);
    request.on('error', badNetwork);
    request.on('close', () => clearTimeout(timer));
    request.on('response', response => {
      const chunks = [];
      let length = 0;
      response.on('data', chunk => {
        length += chunk.length;
        if (length > limit) {
          reject(new Failure(madang ? 'madang_response_too_large' : 'portal_response_too_large'));
          request.destroy();
        } else {
          chunks.push(chunk);
        }
      });
      response.on('error', badNetwork);
      response.on('aborted', badNetwork);
      response.on('close', () => {
        if (!response.complete) badNetwork();
      });
      response.on('end', () => {
        let json;
        if (length > 0) {
          try {
            json = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(Buffer.concat(chunks)));
          } catch {
            // Only callers that need a JSON response require it.
          }
        }
        resolve({ status: response.statusCode, json, retryAfter: response.headers['retry-after'] });
      });
    });
    request.end(body);
  });
}

function isObject(value) {
  return Boolean(value && typeof value === 'object' && !Array.isArray(value));
}

export function madangClient(request, state) {
  return async (path, body = {}, { accepted = [], compare = false } = {}) => {
    const { status, json } = await request('POST', path, compare ? body : { ...body, last: state.last });
    if (status === 409) {
      if (isObject(json) && json.stopped === true) throw new Failure('madang_stopped');
      if (!isObject(json) || ('stopped' in json && json.stopped !== false)) {
        throw new Failure('madang_unreadable_409');
      }
    }
    if (status === 200 || accepted.includes(status)) return { status, json };
    throw new Failure(`madang_http_${status}`);
  };
}

export function portalFailure({ status, retryAfter }) {
  if (status >= 500) return new PortalUnavailable(`portal_http_${status}`);
  const seconds = typeof retryAfter === 'string' && /^\d{1,9}$/.test(retryAfter) ? Number(retryAfter) : null;
  return new Failure(status === 429 && seconds !== null
    ? `portal_http_429_retry_after_${seconds}s`
    : `portal_http_${status}`);
}
