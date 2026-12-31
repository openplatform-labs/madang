"""The loopback-only connection API. Never use redirects or env proxies."""

import http.client
import json
import socket

from . import Failure
from .settings import trust


class Rejected(Failure):
    def __init__(self, status, stopped=False):
        super().__init__('마당에서 연결을 멈췄습니다.' if stopped else f'마당이 거절했습니다 ({status}).')
        self.status = status
        self.stopped = stopped


def local_socket(address, *args, **kwargs):
    return socket.create_connection(('127.0.0.1', address[1]), *args, **kwargs)


class Madang:
    def __init__(self, settings, token):
        self.url = settings.madang
        self.token = token
        self.timeout = settings.timeout
        self.tls = trust(settings.madang_ca) if self.url.scheme == 'https' else None

    def ask(self, path, body):
        args = self.url.hostname, self.url.port
        if self.tls:
            line = http.client.HTTPSConnection(*args, timeout=self.timeout, context=self.tls)
        else:
            line = http.client.HTTPConnection(*args, timeout=self.timeout)
        if self.url.hostname == 'localhost':
            line._create_connection = local_socket
        status = None
        try:
            line.request('POST', '/api/' + path, json.dumps(body, ensure_ascii=False).encode(), {
                'Authorization': 'Bearer ' + self.token,
                'Content-Type': 'application/json', 'X-Madang': '1',
            })
            answer = line.getresponse()
            status = answer.status
            raw = answer.read(1024 * 1024 + 1)
            data = json.loads(raw) if len(raw) <= 1024 * 1024 else None
        except (OSError, http.client.HTTPException, ValueError, RecursionError):
            if status is not None and status not in (200, 409):
                raise Rejected(status) from None
            # A damaged 409 may also be a stopped connection. Leave the message alone.
            raise Failure('마당의 응답을 받지 못했습니다.') from None
        finally:
            line.close()
        if status != 200:
            if status == 409 and not isinstance(data, dict):
                raise Failure('마당의 409 응답을 읽을 수 없습니다.')
            raise Rejected(status, isinstance(data, dict) and data.get('stopped') is True)
        if not isinstance(data, dict):
            raise Failure('마당의 응답을 읽을 수 없습니다.')
        return data
