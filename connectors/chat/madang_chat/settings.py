"""Configuration for one Madang connection and its Slack rooms."""

import configparser
import re
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import SplitResult, urlunsplit

from . import Failure
from .common import endpoint, file_path, limit, optional_file, read_config

KNOWN = {
    'madang': {'url', 'token_file', 'ca_file'},
    'slack': {'url', 'token_file', 'ca_file', 'rooms'},
    'chat': {'office', 'journal', 'timeout', 'retry_after_limit'},
}


@dataclass(frozen=True)
class Settings:
    madang: SplitResult
    madang_token: Path
    madang_ca: Path
    slack: SplitResult
    slack_token: Path
    slack_ca: Path
    rooms: tuple
    office: str
    journal: Path
    timeout: int
    retry_after_limit: int


def read(path):
    path = Path(path)
    try:
        config = read_config(path, KNOWN)
        madang, slack, chat = (config[name] for name in ('madang', 'slack', 'chat'))
        rooms = tuple(dict.fromkeys(room.strip() for room in slack['rooms'].split(',')))
        if not all(re.fullmatch(r'[CG][A-Z0-9]{1,127}', room) for room in rooms):
            raise ValueError('rooms')
        office = urlunsplit(endpoint(chat['office'])).rstrip('/')
        return Settings(
            endpoint(madang['url'], madang=True), file_path(path, madang, 'token_file'),
            optional_file(path, madang, 'ca_file'),
            endpoint(slack.get('url', 'https://slack.com/api/')), file_path(path, slack, 'token_file'),
            optional_file(path, slack, 'ca_file'), rooms, office,
            file_path(path, chat, 'journal'), limit(chat, 'timeout', 15, 1, 120),
            limit(chat, 'retry_after_limit', 3, 0, 10),
        )
    except (OSError, KeyError, ValueError, configparser.Error):
        raise Failure('설정을 읽을 수 없습니다. 예제의 주소, 방, 파일과 한도를 확인하십시오.') from None
