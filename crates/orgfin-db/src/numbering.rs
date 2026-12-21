// SPDX-License-Identifier: GPL-3.0-or-later
//! Document numbers.
//!
//! Numbers come from a per-type, per-period sequence that is bumped inside the
//! same transaction that inserts the document, so a failed posting leaves no
//! gap and two documents can never share a number.

use rusqlite::{params, Transaction};

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedNumber {
    pub period_key: String,
    pub seq: i64,
    pub number: String,
}

/// Takes the next number for `doc_type`.
///
/// `ay_code` is the academic year code ('2627'); `issued_on` is the document
/// date ('2026-11-14'), used for calendar-year patterns.
pub fn next_number(
    tx: &Transaction,
    doc_type: &str,
    ay_code: &str,
    issued_on: &str,
) -> Result<IssuedNumber> {
    let (pattern, reset): (String, String) = tx.query_row(
        "SELECT pattern, reset_period FROM doc_type WHERE code = ?1",
        [doc_type],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let org: String = tx.query_row("SELECT short_code FROM org WHERE id = 1", [], |r| r.get(0))?;
    let yyyy = issued_on
        .get(0..4)
        .filter(|y| y.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| Error::Numbering(format!("bad date {issued_on}")))?;
    let period_key = match reset.as_str() {
        "academic_year" => ay_code.to_owned(),
        "calendar_year" => yyyy.to_owned(),
        _ => "all".to_owned(),
    };
    let seq: i64 = tx.query_row(
        "INSERT INTO doc_sequence (doc_type, period_key, last_value) VALUES (?1, ?2, 1)
         ON CONFLICT (doc_type, period_key) DO UPDATE SET last_value = last_value + 1
         RETURNING last_value",
        params![doc_type, period_key],
        |r| r.get(0),
    )?;
    let number = render(&pattern, &org, doc_type, ay_code, yyyy, seq)?;
    Ok(IssuedNumber {
        period_key,
        seq,
        number,
    })
}

/// Renders a number pattern. Tokens: {org} {doc} {ay} {yyyy} {yy} {seq} {seq:N}.
pub fn render(
    pattern: &str,
    org: &str,
    doc: &str,
    ay: &str,
    yyyy: &str,
    seq: i64,
) -> Result<String> {
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut rest = pattern;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after
            .find('}')
            .ok_or_else(|| Error::Numbering(format!("unclosed token in pattern {pattern:?}")))?;
        let token = &after[..end];
        match token {
            "org" => out.push_str(org),
            "doc" => out.push_str(doc),
            "ay" => out.push_str(ay),
            "yyyy" => out.push_str(yyyy),
            "yy" => out.push_str(&yyyy[2..]),
            "seq" => out.push_str(&seq.to_string()),
            t if t.starts_with("seq:") => {
                let width: usize = t[4..]
                    .parse()
                    .map_err(|_| Error::Numbering(format!("bad width in {{{t}}}")))?;
                out.push_str(&format!("{seq:0width$}"));
            }
            t => return Err(Error::Numbering(format!("unknown token {{{t}}}"))),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn default_pattern() {
        let n = render(
            "ORGFIN-{org}-{doc}-AY{ay}-{seq:3}",
            "JITS",
            "DV",
            "2627",
            "2026",
            1,
        )
        .unwrap();
        assert_eq!(n, "ORGFIN-JITS-DV-AY2627-001");
    }

    #[test]
    fn legacy_jits_patterns() {
        assert_eq!(
            render("DV-{yyyy}-{seq:3}", "JITS", "DV", "2627", "2026", 12).unwrap(),
            "DV-2026-012"
        );
        assert_eq!(
            render("LR{ay}-{seq:2}", "JITS", "LR", "2627", "2026", 1).unwrap(),
            "LR2627-01"
        );
        assert_eq!(
            render("CRR-{yy}-{seq:2}", "JITS", "CRR", "2627", "2026", 1).unwrap(),
            "CRR-26-01"
        );
    }

    #[test]
    fn rejects_unknown_tokens() {
        assert!(render("{nope}-{seq}", "JITS", "DV", "2627", "2026", 1).is_err());
        assert!(render("{seq", "JITS", "DV", "2627", "2026", 1).is_err());
    }
}
