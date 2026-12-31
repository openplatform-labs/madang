"""Only these fixed results may enter the journal or a result report."""

OUTCOMES = {
    'sent': ('sent', '', False),
    'wrong_kind': ('failed', '채팅 알림이 아님', True),
    'bad_notice': ('failed', '알림 형식 오류', True),
    'expired': ('failed', '기한 지남', False),
    'roster': ('failed', '방 명단을 끝까지 읽지 못함', False),
    'roster_auth': ('failed', '채팅 권한을 확인하지 못해 명단을 읽지 못함', False),
    'absent': ('failed', '받을 사람이 방에 없음', True),
    'rate': ('failed', '채팅 서비스 호출 한도', False),
    'refused': ('failed', '채팅 서비스가 받지 않음', False),
    'post_auth': ('failed', '채팅 서비스가 권한을 거절함', False),
    'bad_target': ('failed', '채팅 계정 또는 대화를 찾을 수 없음', True),
    'too_long': ('failed', '채팅 글이 너무 김', True),
    'unknown': ('unsure', '채팅 서비스가 받았는지 알 수 없음', False),
    'interrupted': ('unsure', '앞 실행이 끝나지 않음', False),
}
