use super::MODEL;
use mbase::{Dec, Res};
use mkernel::*;

/// Code, name, symbol, smallest amount, units of a published rate. A symbol that several currencies share gets the
/// letters of the country.
const CURRENCIES: &[(&str, &str, &str, &str, i64)] = &[
    ("KRW", "대한민국 원", "₩", "1", 1),
    ("USD", "미국 달러", "$", "0.01", 1),
    ("EUR", "유로", "€", "0.01", 1),
    ("JPY", "일본 엔", "¥", "1", 100),
    ("CNY", "중국 위안", "CN¥", "0.01", 1),
    ("GBP", "영국 파운드", "£", "0.01", 1),
    ("HKD", "홍콩 달러", "HK$", "0.01", 1),
    ("TWD", "대만 달러", "NT$", "0.01", 1),
    ("SGD", "싱가포르 달러", "S$", "0.01", 1),
    ("AUD", "호주 달러", "A$", "0.01", 1),
    ("NZD", "뉴질랜드 달러", "NZ$", "0.01", 1),
    ("CAD", "캐나다 달러", "C$", "0.01", 1),
    ("CHF", "스위스 프랑", "CHF ", "0.01", 1),
    ("VND", "베트남 동", "₫", "1", 100),
    ("THB", "태국 바트", "฿", "0.01", 1),
    ("IDR", "인도네시아 루피아", "Rp", "0.01", 100),
    ("MYR", "말레이시아 링깃", "RM", "0.01", 1),
    ("PHP", "필리핀 페소", "₱", "0.01", 1),
    ("INR", "인도 루피", "₹", "0.01", 1),
    ("AED", "아랍에미리트 디르함", "AED ", "0.01", 1),
    ("SAR", "사우디아라비아 리얄", "SAR ", "0.01", 1),
];

/// All but the won start archived, so that a company with one currency isn't asked for any.
pub(super) fn seed(tx: &mut Tx) -> Res<()> {
    for (code, name, symbol, rounding, units) in CURRENCIES {
        tx.seed(
            &format!("base.currency/{code}"),
            MODEL,
            vals! {
                "name" => *code,
                "full_name" => *name,
                "symbol" => *symbol,
                "rounding" => Dec::parse(rounding)?,
                "quote_units" => *units,
                "active" => *code == "KRW",
            },
        )?;
    }
    Ok(())
}
