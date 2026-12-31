import argparse
import sys
from pathlib import Path

from . import Failure, settings
from .claude import Claude
from .common import exclusive, secret
from .http import Madang, NoReply
from .relay import Relay


class Parser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, '명령을 읽을 수 없습니다. --help를 보십시오.\n')


def main(arguments=None):
    parser = Parser(prog='madang-ai', description='마당의 초안을 한 차례 씁니다.')
    parser.add_argument('--config', default='madang-ai.ini', help='설정 파일')
    parser.add_argument('command', nargs='?', choices=['sync'], default='sync')
    try:
        options = parser.parse_args(arguments)
        wanted = settings.read(options.config)
        token, key = secret(wanted.madang_token), secret(wanted.ai_key)
        if token == key:
            raise Failure('마당 토큰과 AI 열쇠는 달라야 합니다.')
        lock = Path(str(wanted.madang_token) + '.lock')
        with exclusive(lock):
            madang = Madang(wanted.madang, token, wanted.madang_ca, wanted.madang_timeout)
            Relay(madang, Claude(wanted, key), wanted.max_drafts).run()
        return 0
    except Failure as error:
        print(error, file=sys.stderr)
    except NoReply:
        print('마당의 응답을 받지 못했습니다.', file=sys.stderr)
    except KeyboardInterrupt:
        print('실행을 멈췄습니다.', file=sys.stderr)
    except Exception:
        print('실행을 끝내지 못했습니다. 설정과 연결을 확인하십시오.', file=sys.stderr)
    return 1
