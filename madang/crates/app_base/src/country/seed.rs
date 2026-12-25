use super::{KOREA, MODEL, STATES};
use mbase::Res;
use mkernel::*;

/// Code, name, phone code, currency. Those that Korean companies trade with most.
const COUNTRIES: &[(&str, &str, &str, &str)] = &[
    ("KR", "대한민국", "82", "KRW"),
    ("US", "미국", "1", "USD"),
    ("CN", "중국", "86", "CNY"),
    ("JP", "일본", "81", "JPY"),
    ("VN", "베트남", "84", "VND"),
    ("TW", "대만", "886", "TWD"),
    ("HK", "홍콩", "852", "HKD"),
    ("SG", "싱가포르", "65", "SGD"),
    ("TH", "태국", "66", "THB"),
    ("ID", "인도네시아", "62", "IDR"),
    ("MY", "말레이시아", "60", "MYR"),
    ("PH", "필리핀", "63", "PHP"),
    ("IN", "인도", "91", "INR"),
    ("AU", "호주", "61", "AUD"),
    ("NZ", "뉴질랜드", "64", "NZD"),
    ("CA", "캐나다", "1", "CAD"),
    ("GB", "영국", "44", "GBP"),
    ("DE", "독일", "49", "EUR"),
    ("FR", "프랑스", "33", "EUR"),
    ("IT", "이탈리아", "39", "EUR"),
    ("ES", "스페인", "34", "EUR"),
    ("NL", "네덜란드", "31", "EUR"),
    ("BE", "벨기에", "32", "EUR"),
    ("CH", "스위스", "41", "CHF"),
    ("AE", "아랍에미리트", "971", "AED"),
    ("SA", "사우디아라비아", "966", "SAR"),
];

/// Where the large part of an address comes first.
const LARGE_FIRST: [&str; 4] = ["KR", "CN", "JP", "TW"];

/// By the codes of ISO 3166-2:KR.
const PROVINCES: &[(&str, &str)] = &[
    ("11", "서울특별시"),
    ("26", "부산광역시"),
    ("27", "대구광역시"),
    ("28", "인천광역시"),
    ("29", "광주광역시"),
    ("30", "대전광역시"),
    ("31", "울산광역시"),
    ("41", "경기도"),
    ("42", "강원특별자치도"),
    ("43", "충청북도"),
    ("44", "충청남도"),
    ("45", "전북특별자치도"),
    ("46", "전라남도"),
    ("47", "경상북도"),
    ("48", "경상남도"),
    ("49", "제주특별자치도"),
    ("50", "세종특별자치시"),
];

pub(super) fn seed(tx: &mut Tx) -> Res<()> {
    for (code, name, phone, currency) in COUNTRIES {
        let order = if LARGE_FIRST.contains(code) {
            "large_first"
        } else {
            "small_first"
        };
        let currency = tx.xid(&format!("base.currency/{currency}"))?;
        tx.seed(
            &format!("base.country/{code}"),
            MODEL,
            vals! {
                "name" => *name,
                "code" => *code,
                "phone_code" => *phone,
                "currency_id" => currency,
                "address_order" => order,
            },
        )?;
    }
    let korea = tx.xid(&format!("base.country/{KOREA}"))?;
    for (code, name) in PROVINCES {
        tx.seed(
            &format!("base.state/KR-{code}"),
            STATES,
            vals! { "country_id" => korea, "code" => *code, "name" => *name },
        )?;
    }
    Ok(())
}
