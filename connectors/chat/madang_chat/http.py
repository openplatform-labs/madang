"""Direct HTTPS or loopback HTTP, with a bounded body and request time."""

import http.client
import json
import signal
import socket
import ssl
import time
from contextlib import contextmanager
from dataclasses import dataclass

from . import Failure

MIB = 1024 * 1024


class NoReply(Exception):
    """The request has no usable HTTP response."""


class Expired(NoReply):
    """The cutoff passed before we began writing the request."""


@dataclass(frozen=True)
class Reply:
    status: int
    data: object = None
    retry_after: str = None


def alarm(_signum, _frame):
    raise TimeoutError()


@contextmanager
def time_limit(seconds):
    # A socket timeout alone restarts on each read. Use a wall-clock limit in the CLI.
    previous = signal.signal(signal.SIGALRM, alarm)
    try:
        signal.setitimer(signal.ITIMER_REAL, seconds)
        yield
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous)


def local_socket(address, *args, **kwargs):
    # Keep the original Host and TLS server name without consulting DNS.
    return socket.create_connection(('127.0.0.1', address[1]), *args, **kwargs)


class Http:
    def __init__(self, url, ca_file=None):
        self.url = url
        self.tls = None
        if url.scheme == 'https':
            self.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            self.tls.load_default_certs()
            if ca_file:
                self.tls.load_verify_locations(cafile=ca_file)

    def request(self, method, path, headers, body=None, *, timeout, cutoff=None, limit=MIB):
        if cutoff is not None:
            timeout = min(timeout, cutoff - time.time())
        if timeout <= 0:
            raise Expired()
        address = self.url.hostname, self.url.port
        if self.tls:
            line = http.client.HTTPSConnection(*address, timeout=timeout, context=self.tls)
        else:
            line = http.client.HTTPConnection(*address, timeout=timeout)
        if self.url.hostname == 'localhost':
            line._create_connection = local_socket
        status = None
        try:
            wire = None if body is None else json.dumps(body, ensure_ascii=True, allow_nan=False).encode('ascii')
            with time_limit(timeout):
                line.connect()
                if cutoff is not None and time.time() >= cutoff:
                    raise Expired()
                line.request(method, path, wire, headers)
                answer = line.getresponse()
                status = answer.status
                retry = answer.getheader('Retry-After')
                if status not in (200, 409):
                    return Reply(status, retry_after=retry)
                if answer.length is not None and answer.length > limit:
                    return Reply(status)
                expected = answer.length
                raw = answer.read(limit + 1)
                if len(raw) > limit or (expected is not None and len(raw) != expected):
                    return Reply(status)
                return Reply(status, json.loads(raw.decode('utf-8')), retry)
        except (OSError, http.client.HTTPException, ValueError, RecursionError):
            # A known status is still useful when its body is lost or malformed.
            if status is not None:
                return Reply(status)
            raise NoReply() from None
        finally:
            line.close()


class Rejected(Failure):
    def __init__(self, status, stopped=False):
        super().__init__('마당에서 연결을 멈췄습니다.' if stopped else f'마당이 거절했습니다 ({status}).')
        self.status = status
        self.stopped = stopped


class Madang:
    def __init__(self, url, token, ca_file, timeout):
        self.http = Http(url, ca_file)
        self.timeout = timeout
        self.headers = {
            'Authorization': 'Bearer ' + token,
            'Content-Type': 'application/json',
            'X-Madang': '1',
        }

    def ask(self, path, body, *, timeout=None):
        reply = self.http.request('POST', '/api/' + path, self.headers, body,
                                  timeout=self.timeout if timeout is None else timeout)
        if reply.status == 409:
            data = reply.data
            if (not isinstance(data, dict)
                    or ('stopped' in data and type(data['stopped']) is not bool)):
                raise Failure('마당의 409 응답을 읽을 수 없습니다.')
            raise Rejected(409, data.get('stopped') is True)
        if reply.status != 200:
            raise Rejected(reply.status)
        if not isinstance(reply.data, dict):
            raise NoReply()
        return reply.data
