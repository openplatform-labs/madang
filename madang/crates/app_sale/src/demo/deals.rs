//! What each customer wanted.

pub(super) struct Deal {
    pub key: &'static str,
    pub partner: &'static str,
    /// The login of the seller.
    pub who: &'static str,
    /// The chance that it came from, or nothing.
    pub chance: &'static str,
    pub customer_ref: &'static str,
    pub rows: &'static [Row],
}

pub(super) enum Row {
    /// Code and quantity, for the price of the list.
    Item(&'static str, i64),
    /// The same in another unit.
    In(&'static str, i64, &'static str),
    /// With a price that was agreed on.
    For(&'static str, i64, i64),
    /// With an option that is chosen with the order.
    With(&'static str, i64, &'static str),
    Heading(&'static str),
    Note(&'static str),
}

use Row::{For, Heading, In, Item, Note, With};

const fn deal(
    key: &'static str,
    partner: &'static str,
    who: &'static str,
    chance: &'static str,
    rows: &'static [Row],
) -> Deal {
    Deal {
        key,
        partner,
        who,
        chance,
        customer_ref: "",
        rows,
    }
}

pub(super) const ALL: &[Deal] = &[
    deal(
        "design",
        "DC05",
        "sales2",
        "",
        &[
            Item("FIL-CL", 30),
            Item("PAP-LBL-21", 6),
            Item("PEN-GEL-BK-05", 24),
            Item("PEN-HB", 24),
        ],
    ),
    deal(
        "hotel",
        "DC09",
        "manager",
        "",
        &[
            Item("DEV-CAL", 2),
            Item("PEN-GEL-BL-05", 48),
            Item("PCK-TP-C", 6),
            Item("SVC-DLV", 1),
        ],
    ),
    Deal {
        key: "paper",
        partner: "DC02",
        who: "sales",
        chance: "복사 용지 상반기 물량",
        customer_ref: "총무 2026-118",
        rows: &[
            In("PAP-A4-75", 240, "박스(5권)"),
            Note("석 달치씩 두 번에 나누어 보냅니다."),
        ],
    },
    deal(
        "menu",
        "DC03",
        "sales",
        "",
        &[With("PCK-BAG-M", 1500, "1도 로고"), Item("SVC-PRT", 1)],
    ),
    deal(
        "model",
        "DC07",
        "sales2",
        "건축 모형 재료",
        &[
            Item("PCK-BX-L", 60),
            Item("PCK-KP", 100),
            Item("PCK-TP-K", 40),
        ],
    ),
    deal(
        "diary",
        "DC07",
        "sales2",
        "직원 다이어리 제작",
        &[Item("PAP-DIARY", 60)],
    ),
    deal(
        "opening",
        "DC03",
        "sales",
        "신규 매장 개점 비품",
        &[
            Heading("계산대와 사무실"),
            Item("DEV-PC", 1),
            Item("DEV-LA", 1),
            Item("DEV-CAL", 4),
            Item("FIL-PB", 20),
            Heading("포장"),
            With("PCK-BAG-L", 1200, "1도 로고"),
            With("PCK-BAG-M", 1500, "1도 로고"),
            Item("SVC-PRT", 2),
        ],
    ),
    deal(
        "books",
        "DC02",
        "sales",
        "신간 발송 상자",
        &[
            Item("PCK-BX-M", 3600),
            Item("PCK-KP", 300),
            Item("PCK-TP-K", 60),
        ],
    ),
    deal(
        "visitor",
        "DC10",
        "sales",
        "",
        &[Item("PEN-HI", 3), Item("PEN-HB", 12), Item("FIL-CL", 5)],
    ),
    deal(
        "yearly-old",
        "DC04",
        "sales",
        "택배 상자 연간 계약",
        &[
            For("PCK-BX-S", 60_000, 315),
            For("PCK-BX-M", 15_000, 570),
            For("PCK-BX-L", 8_000, 1_160),
        ],
    ),
    Deal {
        key: "abroad",
        partner: "DC11",
        who: "manager",
        chance: "",
        customer_ref: "PO-2217",
        rows: &[Item("FIL-CL", 100), Item("PEN-HI", 40), Item("DEV-CAL", 20)],
    },
    deal(
        "drawings",
        "DC07",
        "sales",
        "도면 출력 용지 분기 납품",
        &[
            Item("PAP-A3-75", 240),
            Item("SVC-DLV", 4),
            Note("석 달마다 60권씩 보냅니다."),
        ],
    ),
    deal(
        "gifts",
        "DC08",
        "sales2",
        "연말 선물 상자",
        &[
            With("PCK-BAG-L", 2000, "컬러 로고"),
            Item("PCK-BX-M", 1500),
            Item("PCK-KP", 180),
            Item("SVC-PRT", 3),
        ],
    ),
    deal(
        "pens",
        "DC01",
        "sales2",
        "",
        &[
            In("PEN-GEL-BK-05", 10, "다스"),
            In("PEN-GEL-BL-05", 4, "다스"),
            In("PEN-HB", 5, "다스"),
        ],
    ),
    deal(
        "till",
        "DC01",
        "sales2",
        "계산대 용지 정기 납품",
        &[
            Item("PCK-LBL", 168),
            Note("달마다 14롤씩 열두 달 동안 보냅니다."),
        ],
    ),
    deal(
        "shelves",
        "DC05",
        "sales2",
        "",
        &[Item("FIL-PB", 10), Item("PCK-BX-S", 100)],
    ),
    Deal {
        key: "winter",
        partner: "DC01",
        who: "sales",
        chance: "겨울 행사 포장지",
        customer_ref: "",
        rows: &[
            Item("PCK-KP", 500),
            Item("PCK-TP-K", 150),
            Item("SVC-PRT", 4),
        ],
    },
    deal(
        "cushions",
        "DC04",
        "sales",
        "물류 완충재",
        &[Item("PCK-BW", 320), Item("PCK-KP", 300)],
    ),
    deal(
        "school",
        "DC06",
        "sales",
        "새 학기 문구 세트",
        &[
            Heading("한 세트 35,000원, 120인분"),
            Item("PEN-HI", 240),
            In("PEN-HB", 240, "다스"),
            Item("FIL-CL", 360),
            Item("PAP-STK-76", 120),
            Item("PEN-ER", 240),
        ],
    ),
    deal(
        "favours",
        "DC06",
        "sales2",
        "행사 답례품 포장",
        &[With("PCK-BAG-S", 800, "1도 로고"), Item("SVC-PRT", 1)],
    ),
    deal(
        "rooms",
        "DC09",
        "manager",
        "숙소 비품과 안내 카드",
        &[
            Heading("객실 40개, 네 번에 나누어"),
            Item("PEN-GEL-BK-05", 1_600),
            Item("PAP-STK-76", 800),
            Item("DEV-CAL", 40),
            Heading("안내 카드"),
            Item("PAP-LBL-21", 360),
            Item("SVC-PRT", 6),
        ],
    ),
    deal(
        "yearly",
        "DC04",
        "sales",
        "택배 상자 연간 계약",
        &[
            For("PCK-BX-S", 60_000, 300),
            For("PCK-BX-M", 15_000, 555),
            For("PCK-BX-L", 8_000, 1_130),
            Note("한 해 수량입니다. 달마다 부르시는 만큼 보냅니다."),
        ],
    ),
    deal(
        "bakery",
        "DC08",
        "sales",
        "빵 봉투 인쇄",
        &[
            With("PCK-BAG-S", 3_000, "1도 로고"),
            With("PCK-BAG-M", 2_000, "1도 로고"),
            With("PCK-BAG-L", 1_000, "1도 로고"),
            Item("SVC-PRT", 3),
        ],
    ),
    deal(
        "today",
        "DC06",
        "sales",
        "",
        &[
            In("PEN-HB", 6, "다스"),
            Item("PEN-HI", 8),
            Item("FIL-CLIP", 20),
        ],
    ),
    deal(
        "labels",
        "DC04",
        "sales2",
        "선반 이름표와 테이프",
        &[Item("PAP-LBL-21", 30), Item("PCK-TP-K", 80)],
    ),
];
