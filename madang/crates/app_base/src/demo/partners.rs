use crate::partner::number::check_digit;
use crate::partner::{MODEL, TAGS};
use mbase::{Error, Res};
use mkernel::*;

struct Partner {
    code: &'static str,
    name: &'static str,
    /// `company` or `person`.
    kind: &'static str,
    representative: &'static str,
    trade: (&'static str, &'static str),
    /// Province, city, street.
    place: (&'static str, &'static str, &'static str),
    tag: &'static str,
    people: &'static [Person],
}

struct Person {
    kind: &'static str,
    name: &'static str,
    position: &'static str,
    street: &'static str,
}

const fn contact(name: &'static str, position: &'static str) -> Person {
    Person {
        kind: "contact",
        name,
        position,
        street: "",
    }
}

const fn delivery(name: &'static str, street: &'static str) -> Person {
    Person {
        kind: "delivery",
        name,
        position: "",
        street,
    }
}

const CUSTOMERS: &[Partner] = &[
    Partner {
        code: "DC01",
        name: "푸른고래섬 문구점",
        kind: "company",
        representative: "고래상",
        trade: ("소매업", "문구"),
        place: ("KR-11", "가상구", "고래로 12"),
        tag: "소매점",
        people: &[
            contact("문가상", "점장"),
            delivery("뒷문 창고", "고래로 14"),
        ],
    },
    Partner {
        code: "DC02",
        name: "주식회사 구름다리모의출판",
        kind: "company",
        representative: "구다리",
        trade: ("정보통신업", "서적 출판"),
        place: ("KR-41", "모의시", "책나무길 7"),
        tag: "기업",
        people: &[
            contact("한모의", "총무 과장"),
            contact("서가상", "제작 대리"),
            Person {
                kind: "invoice",
                name: "재무팀",
                position: "",
                street: "책나무길 9",
            },
        ],
    },
    Partner {
        code: "DC03",
        name: "달팽이언덕 카페",
        kind: "company",
        representative: "이달팽",
        trade: ("음식점업", "커피"),
        place: ("KR-26", "가상구", "느린길 3"),
        tag: "소매점",
        people: &[contact("오느림", "매니저")],
    },
    Partner {
        code: "DC04",
        name: "주식회사 바람개비가상몰",
        kind: "company",
        representative: "박바람",
        trade: ("소매업", "통신판매"),
        place: ("KR-28", "모의구", "물류로 88"),
        tag: "온라인 판매",
        people: &[
            contact("정가상", "물류 팀장"),
            delivery("제2물류센터", "물류로 92"),
        ],
    },
    Partner {
        code: "DC05",
        name: "종이배모의디자인",
        kind: "company",
        representative: "나종이",
        trade: ("전문서비스업", "디자인"),
        place: ("KR-11", "모의구", "물가길 21"),
        tag: "기업",
        people: &[contact("배모의", "실장")],
    },
    Partner {
        code: "DC06",
        name: "도토리숲 가상유치원",
        kind: "company",
        representative: "신도토",
        trade: ("교육서비스업", "유치원"),
        place: ("KR-30", "가상구", "도토리길 5"),
        tag: "기관",
        people: &[contact("유모의", "행정실")],
    },
    Partner {
        code: "DC07",
        name: "세모네모가상건축사사무소",
        kind: "company",
        representative: "강세모",
        trade: ("전문서비스업", "건축 설계"),
        place: ("KR-27", "모의구", "각진로 45"),
        tag: "기업",
        people: &[contact("민네모", "사무장")],
    },
    Partner {
        code: "DC08",
        name: "참깨마당 가상제과",
        kind: "company",
        representative: "조참깨",
        trade: ("제조업", "빵"),
        place: ("KR-45", "가상시", "고소한길 8"),
        tag: "소매점",
        people: &[contact("백모의", "생산 주임")],
    },
    Partner {
        code: "DC09",
        name: "은하철길 가상숙소",
        kind: "company",
        representative: "하은하",
        trade: ("숙박업", "민박"),
        place: ("KR-49", "모의시", "별빛길 77"),
        tag: "소매점",
        people: &[],
    },
    Partner {
        code: "DC10",
        name: "이손님",
        kind: "person",
        representative: "",
        trade: ("", ""),
        place: ("KR-41", "가상시", "손님길 1"),
        tag: "개인",
        people: &[],
    },
];

const VENDORS: &[Partner] = &[
    Partner {
        code: "DV01",
        name: "주식회사 무지개못 모의제지",
        kind: "company",
        representative: "지무개",
        trade: ("제조업", "종이"),
        place: ("KR-44", "가상시", "펄프로 300"),
        tag: "제조사",
        people: &[contact("임가상", "영업 차장")],
    },
    Partner {
        code: "DV02",
        name: "반딧불가상문구도매",
        kind: "company",
        representative: "남반디",
        trade: ("도매업", "문구"),
        place: ("KR-11", "모의구", "도매시장길 16"),
        tag: "도매상",
        people: &[contact("전모의", "대리")],
    },
    Partner {
        code: "DV03",
        name: "주식회사 쇠똥구리모의포장",
        kind: "company",
        representative: "원구리",
        trade: ("제조업", "골판지 상자"),
        place: ("KR-41", "모의시", "공단로 51"),
        tag: "제조사",
        people: &[contact("곽가상", "영업 과장")],
    },
];

/// Code, name, country, what its tax office calls it, city, street, contact.
const FOREIGN_VENDORS: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
    (
        "DV04",
        "Paperboat Sample Machines Inc.",
        "US",
        "00-0000001",
        "Sampletown",
        "1 Example Street",
        "Sam Sample",
    ),
    (
        "DV05",
        "Moni Baozhuang Fictional Co., Ltd.",
        "CN",
        "000000000000000001",
        "Moni",
        "Xugou Road 8",
        "Li Moni",
    ),
    (
        "DV06",
        "Kakuu Bungu KK",
        "JP",
        "T0000000000001",
        "Kakuu",
        "Mihon 1-2-3",
        "Kakuu Taro",
    ),
];

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    let sales = super::user(tx, "sales")?;
    let mut serial = 1;
    for (partners, role) in [(CUSTOMERS, "is_customer"), (VENDORS, "is_vendor")] {
        for partner in partners {
            serial = next(serial)?;
            let vals = partner.vals(tx, serial)?.set(role, true);
            let vals = match role {
                "is_customer" => vals.set("user_id", sales),
                _ => vals,
            };
            let id = tx.create(MODEL, vals)?;
            for person in partner.people {
                serial = next(serial)?;
                person.build(tx, id, serial)?;
            }
        }
    }
    for (code, name, country, number, city, street, person) in FOREIGN_VENDORS {
        serial = next(serial)?;
        let vals = vals! {
            "code" => *code,
            "name" => *name,
            "is_vendor" => true,
            "country_id" => tx.xid(&format!("base.country/{country}"))?,
            "business_number" => *number,
            "city" => *city,
            "street" => *street,
            "email" => format!("sales{serial}@vendor.example"),
            "tag_ids" => vec![tag(tx, "해외")?],
        };
        let id = tx.create(MODEL, vals)?;
        contact(person, "Sales").build(tx, id, serial)?;
    }
    Ok(())
}

impl Partner {
    fn vals(&self, tx: &mut Tx, serial: i64) -> Res<Vals> {
        let (state, city, street) = self.place;
        let mut vals = vals! {
            "code" => self.code,
            "name" => self.name,
            "type" => self.kind,
            "representative" => self.representative,
            "business_type" => self.trade.0,
            "business_item" => self.trade.1,
            "country_id" => tx.xid("base.country/KR")?,
            "state_id" => tx.xid(&format!("base.state/{state}"))?,
            "zip" => format!("00{serial:03}"),
            "city" => city,
            "street" => street,
            "phone" => format!("02-0000-1{serial:03}"),
            "email" => format!("office{serial}@partner.example"),
            "tag_ids" => vec![tag(tx, self.tag)?],
        };
        if self.kind == "company" {
            vals.put("business_number", business_number(12, serial)?);
        }
        Ok(vals)
    }
}

impl Person {
    fn build(&self, tx: &mut Tx, partner: i64, serial: i64) -> Res<()> {
        let mut vals = vals! {
            "parent_id" => partner,
            "type" => self.kind,
            "name" => self.name,
            "position" => self.position,
            "mobile" => format!("010-0000-1{serial:03}"),
            "email" => format!("person{serial}@partner.example"),
        };
        if !self.street.is_empty() {
            for field in ["country_id", "state_id", "zip", "city"] {
                vals.put(field, tx.get(MODEL, partner, field)?);
            }
            vals.put("street", self.street);
        }
        tx.create(MODEL, vals)?;
        Ok(())
    }
}

fn next(serial: i64) -> Res<i64> {
    serial.checked_add(1).ok_or(Error::Overflow)
}

fn tag(tx: &mut Tx, name: &str) -> Res<i64> {
    match tx.find(TAGS, field("name").eq(name))? {
        Some(tag) => Ok(tag),
        None => tx.create(TAGS, vals! { "name" => name }),
    }
}

/// With the right last digit, so that it passes for a number, but from the tax office 000, so that it is nobody's.
pub(super) fn business_number(kind: i64, serial: i64) -> Res<String> {
    let text = format!("000{kind:02}{serial:04}");
    let digits: Vec<u32> = text
        .chars()
        .filter_map(|letter| letter.to_digit(10))
        .collect();
    let last = check_digit(&digits);
    let last = last.ok_or_else(|| Error::Bug(format!("{text} has not nine digits")))?;
    Ok(format!("{text}{last}"))
}
