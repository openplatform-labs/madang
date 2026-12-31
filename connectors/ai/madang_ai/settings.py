"""Configuration for one draft connection and one Claude endpoint."""

import configparser
import re
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import SplitResult

from . import Failure
from .common import endpoint, file_path, limit, optional_file, read_config

KNOWN = {
    'madang': {'url', 'token_file', 'ca_file', 'timeout'},
    'ai': {'url', 'key_file', 'ca_file', 'model', 'max_tokens', 'effort',
           'fallbacks', 'timeout', 'max_drafts'},
}


@dataclass(frozen=True)
class Settings:
    madang: SplitResult
    madang_token: Path
    madang_ca: Path
    madang_timeout: int
    ai: SplitResult
    ai_key: Path
    ai_ca: Path
    model: str
    max_tokens: int
    effort: str
    fallbacks: bool
    timeout: int
    max_drafts: int


def read(path):
    path = Path(path)
    try:
        config = read_config(path, KNOWN)
        madang, ai = config['madang'], config['ai']
        model = ai.get('model', 'claude-opus-5-6')
        effort = ai.get('effort', 'medium')
        if (not re.fullmatch(r'[a-zA-Z0-9][a-zA-Z0-9_.:-]{0,127}', model)
                or not re.fullmatch(r'[a-z][a-z0-9_-]{0,31}', effort)):
            raise ValueError('model')
        return Settings(
            endpoint(madang['url'], madang=True), file_path(path, madang, 'token_file'),
            optional_file(path, madang, 'ca_file'), limit(madang, 'timeout', 8, 1, 10),
            endpoint(ai.get('url', 'https://api.anthropic.com')), file_path(path, ai, 'key_file'),
            optional_file(path, ai, 'ca_file'), model, limit(ai, 'max_tokens', 16000, 1, 1000000),
            effort, ai.getboolean('fallbacks', True), limit(ai, 'timeout', 120, 1, 240),
            limit(ai, 'max_drafts', 10, 1, 100),
        )
    except (OSError, KeyError, ValueError, configparser.Error):
        raise Failure('설정을 읽을 수 없습니다. 예제의 주소, 파일과 한도를 확인하십시오.') from None
