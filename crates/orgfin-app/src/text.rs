// SPDX-License-Identifier: GPL-3.0-or-later
//! Amounts and dates as people read them on documents.

/// `928180` as `PHP 9,281.80`.
pub fn php(centavos: i64) -> String {
    let sign = if centavos < 0 { "-" } else { "" };
    format!("{sign}PHP {}", amount(centavos.unsigned_abs()))
}

fn amount(abs: u64) -> String {
    let whole = (abs / 100).to_string();
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out}.{:02}", abs % 100)
}

/// `1500` thousandths as `1.5`; whole numbers without a decimal point.
pub fn quantity(milli: i64) -> String {
    let s = format!("{}.{:03}", milli / 1000, milli % 1000);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `2026-07-26` as `07/26/26`, for a narrow column.
pub fn short_date(iso: &str) -> String {
    chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d")
        .map_or_else(|_| iso.to_owned(), |d| d.format("%m/%d/%y").to_string())
}

/// `2026-07-26` as `July 26, 2026`. Anything else comes back unchanged.
pub fn long_date(iso: &str) -> String {
    match chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d") {
        Ok(d) => d.format("%B %-d, %Y").to_string(),
        Err(_) => iso.to_owned(),
    }
}

const ONES: [&str; 20] = [
    "",
    "ONE",
    "TWO",
    "THREE",
    "FOUR",
    "FIVE",
    "SIX",
    "SEVEN",
    "EIGHT",
    "NINE",
    "TEN",
    "ELEVEN",
    "TWELVE",
    "THIRTEEN",
    "FOURTEEN",
    "FIFTEEN",
    "SIXTEEN",
    "SEVENTEEN",
    "EIGHTEEN",
    "NINETEEN",
];
const TENS: [&str; 10] = [
    "", "", "TWENTY", "THIRTY", "FORTY", "FIFTY", "SIXTY", "SEVENTY", "EIGHTY", "NINETY",
];

fn below_thousand(n: u64) -> String {
    let mut parts = Vec::new();
    if n >= 100 {
        parts.push(format!("{} HUNDRED", ONES[(n / 100) as usize]));
    }
    let r = (n % 100) as usize;
    if r >= 20 {
        if r.is_multiple_of(10) {
            parts.push(TENS[r / 10].to_owned());
        } else {
            parts.push(format!("{}-{}", TENS[r / 10], ONES[r % 10]));
        }
    } else if r > 0 {
        parts.push(ONES[r].to_owned());
    }
    parts.join(" ")
}

fn whole_words(mut n: u64) -> String {
    if n == 0 {
        return "ZERO".to_owned();
    }
    let mut groups = Vec::new();
    for scale in [
        "",
        " THOUSAND",
        " MILLION",
        " BILLION",
        " TRILLION",
        " QUADRILLION",
        " QUINTILLION",
    ] {
        if !n.is_multiple_of(1000) {
            groups.push(format!("{}{scale}", below_thousand(n % 1000)));
        }
        n /= 1000;
        if n == 0 {
            break;
        }
    }
    groups.reverse();
    groups.join(" ")
}

/// `540100` as `FIVE THOUSAND FOUR HUNDRED ONE PESOS ONLY`.
pub fn in_words(centavos: i64) -> String {
    let abs = centavos.unsigned_abs();
    let unit = |n: u64, one: &str, many: &str| {
        format!("{} {}", whole_words(n), if n == 1 { one } else { many })
    };
    let pesos = unit(abs / 100, "PESO", "PESOS");
    match abs % 100 {
        0 => format!("{pesos} ONLY"),
        c => format!("{pesos} AND {} ONLY", unit(c, "CENTAVO", "CENTAVOS")),
    }
}

#[cfg(test)]
#[allow(clippy::inconsistent_digit_grouping)]
mod tests {
    use super::*;

    #[test]
    fn amounts() {
        assert_eq!(php(9_281_80), "PHP 9,281.80");
        assert_eq!(php(0), "PHP 0.00");
        assert_eq!(php(-5), "-PHP 0.05");
        assert_eq!(php(100_000_000_00), "PHP 100,000,000.00");
        assert_eq!(quantity(1500), "1.5");
        assert_eq!(quantity(16_000), "16");
        assert_eq!(long_date("2026-07-06"), "July 6, 2026");
    }

    #[test]
    fn words() {
        assert_eq!(
            in_words(5_401_00),
            "FIVE THOUSAND FOUR HUNDRED ONE PESOS ONLY"
        );
        assert_eq!(
            in_words(9_281_80),
            "NINE THOUSAND TWO HUNDRED EIGHTY-ONE PESOS AND EIGHTY CENTAVOS ONLY"
        );
        assert_eq!(in_words(1_01), "ONE PESO AND ONE CENTAVO ONLY");
        assert_eq!(in_words(50), "ZERO PESOS AND FIFTY CENTAVOS ONLY");
        assert_eq!(in_words(1_000_020_00), "ONE MILLION TWENTY PESOS ONLY");
        assert_eq!(in_words(415_00), "FOUR HUNDRED FIFTEEN PESOS ONLY");
        assert!(!in_words(i64::MAX).is_empty());
    }
}
