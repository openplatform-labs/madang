import argparse
import sys

from . import Failure, settings
from .imap import open_mailbox
from .journal import locked
from .madang import Madang
from .relay import Relay, unchanged
from .smtp import deliver


def main(arguments, hook=None):
    parser = argparse.ArgumentParser(prog='madang-mail', description='메일함 하나와 마당을 잇습니다.')
    parser.add_argument('--config', default='madang-mail.ini', help='설정 파일 (기본: madang-mail.ini)')
    parser.add_argument('--dry-run', action='store_true', help='메일을 읽어 수만 세고 마당에는 보내지 않습니다.')
    parser.add_argument('command', nargs='?', choices=['sync', 'compare'], default='sync',
                        help='sync: 받고 보냅니다. compare: 멈춘 연결의 발신 기록을 맞춥니다.')
    chosen = parser.parse_args(arguments)
    if chosen.dry_run and chosen.command != 'sync':
        parser.error('--dry-run은 sync에서 씁니다.')
    try:
        wanted = settings.read(chosen.config)
        with locked(wanted.journal, chosen.dry_run) as journal:
            madang = None if chosen.dry_run else Madang(wanted, settings.secret(wanted.token_file))
            if chosen.command == 'compare':
                sent, missing = Relay(wanted, journal, madang, None).compare()
                print(f'대조 {sent}건, 마당에 없는 것 {missing}건.')
                return 0
            if not wanted.authserv_id:
                print('authserv_id가 없어 받은 메일의 주소를 모두 미확인으로 둡니다.', file=sys.stderr)
            imap_password = settings.secret(wanted.imap_password)
            smtp_password = (settings.secret(wanted.smtp_password)
                             if wanted.smtp_password and not chosen.dry_run else None)
            checkpoint = hook or unchanged

            def send(row):
                return deliver(row, wanted, smtp_password, hook=checkpoint)

            relay = Relay(wanted, journal, madang, send, checkpoint)
            if not chosen.dry_run:
                relay.recover()
            with open_mailbox(wanted, imap_password, chosen.dry_run) as mailbox:
                counts = relay.receive(mailbox, chosen.dry_run)
            print(f'문의 {counts["inquiry.mail"]}건, 답장 {counts["mail.reply"]}건, 확인 {counts["review"]}건.')
            if chosen.dry_run:
                print(f'발신 결과 알림 대기 {len(journal.pending)}건.')
            else:
                relay.outgoing()
        return 0
    except Failure as error:
        print(error, file=sys.stderr)
        return 1
    except OSError:
        print('연결 또는 인증서 파일을 읽을 수 없습니다.', file=sys.stderr)
        return 1
