"""The other end: the administration of Madang (`docs/ADMIN.md`, 6)."""

import http.client
import json
import ssl
import time
from urllib.parse import urlsplit

from . import Failure
from .ldap import trust

MOST_ROWS = 500
# The server takes 1 MiB, and this leaves room for what stands around the rows.
MOST_BYTES = 900 * 1024
SECONDS = 120
TRIES = 3


class Madang:
    def __init__(self, url, token, ca_file=None, pause=2):
        self.parts = urlsplit(url)
        self.token = token
        self.pause = pause
        self.safe = trust(ca_file) if self.parts.scheme == 'https' else None

    def begin(self):
        """The number of the run, and the ids of the groups to read."""
        answer = self.ask('begin', {})
        return answer['run'], answer['groups']

    def send(self, run, kind, rows):
        for number, part in enumerate(parts(rows)):
            self.ask(kind, {'run': run, 'part': number, 'rows': part})

    def finish(self, run, people, groups, is_dry):
        body = {'run': run, 'people': people, 'groups': groups, 'dry_run': is_dry}
        # Not a second time: if only the answer got lost, it is done already.
        return self.ask('finish', body, tries=1)

    def ask(self, path, body, tries=TRIES):
        for left in reversed(range(tries)):
            try:
                return self.once(path, body)
            except ssl.SSLCertVerificationError as error:
                raise Failure(f'마당의 인증서를 믿을 수 없습니다: {error.verify_message}') from error
            except (OSError, http.client.HTTPException) as error:
                if not left:
                    text = f'마당에 보내지 못했습니다: {error or type(error).__name__}'
                    if path == 'finish':
                        text += '. 적용했는지는 관리 창구에서 볼 수 있고, 다음 실행이 다시 맞춥니다.'
                    raise Failure(text) from error
                time.sleep(self.pause)

    def once(self, path, body):
        # Not `urllib`: it would follow a redirection or a proxy from the environment, and give both the token.
        if self.safe:
            line = http.client.HTTPSConnection(self.parts.hostname, self.parts.port, timeout=SECONDS, context=self.safe)
        else:
            line = http.client.HTTPConnection(self.parts.hostname, self.parts.port, timeout=SECONDS)
        try:
            line.request('POST', f'/api/directory/{path}', json.dumps(body, ensure_ascii=False).encode(), {
                'Authorization': f'Bearer {self.token}', 'Content-Type': 'application/json', 'X-Madang': '1'})
            answer = line.getresponse()
            status, text = answer.status, answer.read()
        finally:
            line.close()
        try:
            told = json.loads(text)
        except ValueError:
            told = {}
        if status == 200 and isinstance(told, dict):
            return told
        why = {404: '관리 창구의 주소가 아닙니다. 업무 창구의 주소를 적지 않았는지 보십시오',
               421: '마당이 이 이름을 모릅니다. --admin-host로 알리십시오', 503: '마당이 바쁩니다'}
        reason = told.get('error') if isinstance(told, dict) else None
        raise Failure(f"마당이 거절했습니다 ({status}): {reason or why.get(status, '까닭을 알 수 없습니다')}")


def parts(rows):
    """At least one, so that the other side also hears of nobody."""
    part, size = [], 0
    for row in rows:
        length = len(json.dumps(row, ensure_ascii=False).encode()) + 2
        if length > MOST_BYTES:
            raise Failure(f"그룹 {row['id']}에 사람이 너무 많아 보낼 수 없습니다.")
        if part and (len(part) >= MOST_ROWS or size + length > MOST_BYTES):
            yield part
            part, size = [], 0
        part.append(row)
        size += length
    yield part
