import argparse
import sys

from . import Failure, people, settings
from .ldap import Ldap, Unreachable
from .madang import Madang

ENDS = {
    'same': '바뀐 것이 없습니다.',
    'applied': '적용했습니다. 관리 창구의 동기화 기록에 있습니다.',
    'waiting': '계획을 세웠고 승인을 기다립니다. 관리 창구에서 확인하십시오.',
}


def main(arguments):
    parser = argparse.ArgumentParser(prog='madang-ldap', description='AD나 LDAP의 사원을 읽어 마당에 보냅니다.')
    parser.add_argument('--config', default='madang-ldap.ini', help='설정 파일 (기본: madang-ldap.ini)')
    parser.add_argument('--dry-run', action='store_true', help='아무것도 바꾸지 않고 무엇이 바뀔지만 보여 준다')
    parser.add_argument('command', nargs='?', choices=['sync', 'groups'], default='sync',
                        help='sync: 읽어서 보낸다(기본). groups: 그룹의 이름과 ID를 보여 준다. 마당에는 아무것도 보내지 않는다')
    chosen = parser.parse_args(arguments)
    try:
        wanted = settings.read(chosen.config)
        if chosen.command == 'groups':
            return show_groups(wanted)
        return sync(wanted, chosen.dry_run)
    except Failure as failure:
        print(plain(str(failure)), file=sys.stderr)
        return 1


def show_groups(wanted):
    with connect(wanted) as ldap:
        for name, key in people.list_groups(ldap, wanted):
            print(plain(f'{key}  {name}'))
    return 0


def sync(wanted, is_dry):
    madang = Madang(wanted.madang, settings.secret(wanted.token_file), wanted.madang_ca)
    # The directory first: if it can't be reached, Madang needn't hear of it.
    with connect(wanted) as ldap:
        run, groups = madang.begin()
        found = people.read(ldap, wanted, groups)
    for note in found.notes:
        print(plain(note), file=sys.stderr)
    madang.send(run, 'people', found.people)
    madang.send(run, 'groups', found.groups)
    answer = madang.finish(run, len(found.people), len(found.groups), is_dry)
    print(f'사람 {len(found.people)}명, 그룹 {len(found.groups)}개를 읽었습니다.')
    if is_dry:
        plan = answer.get('plan', [])
        for line in plan or ['바뀔 것이 없습니다.']:
            print(plain(line))
        return 0
    if answer.get('end') not in ENDS:
        raise Failure(f"마당이 쓰지 못했습니다: {answer.get('reason') or answer}")
    print(ENDS[answer['end']])
    return 0


def connect(wanted):
    """The first server that answers."""
    password = settings.secret(wanted.password_file)
    for place, url in enumerate(wanted.servers, 1):
        try:
            ldap = Ldap(url, wanted.ldap_ca)
        except Unreachable as error:
            if place == len(wanted.servers):
                raise
            print(plain(f'{error} 다음 서버를 씁니다.'), file=sys.stderr)
            continue
        try:
            ldap.log_in(wanted.user, password)
        except Failure:
            ldap.close()
            raise
        return ldap
    raise Failure('LDAP 서버의 주소가 없습니다.')


def plain(text):
    """Names come from outside, and must not move the cursor of a terminal."""
    return ''.join(c if c.isprintable() else ' ' for c in text)
