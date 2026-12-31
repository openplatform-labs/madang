import argparse
import sys

from . import Failure, settings
from .common import secret
from .http import Madang, NoReply
from .journal import locked
from .relay import Relay
from .slack import Slack


class Parser(argparse.ArgumentParser):
    def error(self, _message):
        self.exit(2, '명령을 읽을 수 없습니다. --help를 보십시오.\n')


def main(arguments=None):
    parser = Parser(prog='madang-chat', description='채팅 알림을 한 묶음 가져와 보냅니다.')
    parser.add_argument('--config', default='madang-chat.ini', help='설정 파일')
    parser.add_argument('command', nargs='?', choices=['sync', 'compare'], default='sync')
    try:
        options = parser.parse_args(arguments)
        wanted = settings.read(options.config)
        token = secret(wanted.madang_token)
        slack_token = secret(wanted.slack_token) if options.command == 'sync' else None
        if token == slack_token:
            raise Failure('마당 토큰과 채팅 토큰은 달라야 합니다.')
        with locked(wanted.journal) as journal:
            madang = Madang(wanted.madang, token, wanted.madang_ca, wanted.timeout)
            if options.command == 'compare':
                sent, missing = Relay(journal, madang, None).compare()
                print(f'대조 {sent}건, 마당에 없는 것 {missing}건.')
            else:
                Relay(journal, madang, Slack(wanted, slack_token)).run()
        return 0
    except Failure as error:
        print(error, file=sys.stderr)
    except NoReply:
        print('마당의 응답을 받지 못했습니다.', file=sys.stderr)
    except KeyboardInterrupt:
        print('실행을 멈췄습니다.', file=sys.stderr)
    except Exception:
        print('실행을 끝내지 못했습니다. 설정, 연결과 기록을 확인하십시오.', file=sys.stderr)
    return 1
