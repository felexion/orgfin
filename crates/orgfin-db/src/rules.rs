// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure money rules. No database access; every function here is exact
//! integer arithmetic on centavos.

/// Splits `amount` across `weights` in proportion, rounding each share half
/// up to the centavo. The last non-zero weight takes whatever is left, so
/// the shares always sum to `amount` exactly. Zero weights get zero.
///
/// Returns `None` if the weights are empty, negative, or sum to zero.
pub fn pro_rata(amount: i64, weights: &[i64]) -> Option<Vec<i64>> {
    if weights.iter().any(|&w| w < 0) {
        return None;
    }
    let total: i64 = weights.iter().sum();
    if total == 0 {
        return None;
    }
    let last = weights.iter().rposition(|&w| w > 0)?;
    let mut out = vec![0i64; weights.len()];
    let mut acc = 0i64;
    for (i, &w) in weights.iter().enumerate() {
        if w == 0 {
            continue;
        }
        if i == last {
            out[i] = amount - acc;
        } else {
            let v = div_round_half_up(amount as i128 * w as i128, total as i128) as i64;
            out[i] = v;
            acc += v;
        }
    }
    Some(out)
}

/// `budget × bp / 10000`, half up. 10% is 1000 bp.
pub fn contingency(budget: i64, bp: i64) -> i64 {
    div_round_half_up(budget as i128 * bp as i128, 10_000) as i64
}

/// `amount × bp / 10000`, rounded up: the smallest whole-centavo amount that
/// meets a percentage minimum (40% of 650.00 is 260.00).
pub fn min_share(amount: i64, bp: i64) -> i64 {
    let n = amount as i128 * bp as i128;
    ((n + 9_999) / 10_000) as i64
}

fn div_round_half_up(n: i128, d: i128) -> i128 {
    // n >= 0, d > 0 for every caller.
    (2 * n + d) / (2 * d)
}

#[cfg(test)]
#[allow(clippy::inconsistent_digit_grouping)]
mod tests {
    use super::*;

    #[test]
    fn shares_always_sum_to_the_amount() {
        for amount in [0, 1, 99, 300_00, 591_80, 1_000_00, 9_281_80] {
            for weights in [
                vec![30_00, 80_00, 205_00, 200_00, 135_00],
                vec![3_150_00, 3_415_30, 2_716_50],
                vec![1, 1, 1],
                vec![0, 5, 0, 7, 0],
            ] {
                let s = pro_rata(amount, &weights).unwrap();
                assert_eq!(s.iter().sum::<i64>(), amount, "{amount} over {weights:?}");
                for (share, w) in s.iter().zip(&weights) {
                    if *w == 0 {
                        assert_eq!(*share, 0);
                    }
                }
            }
        }
    }

    #[test]
    fn known_splits() {
        assert_eq!(
            pro_rata(300_00, &[30_00, 80_00, 205_00, 200_00, 135_00]).unwrap(),
            vec![13_85, 36_92, 94_62, 92_31, 62_30]
        );
        assert_eq!(
            pro_rata(591_80, &[3_150_00, 3_415_30, 2_716_50]).unwrap(),
            vec![200_84, 217_76, 173_20]
        );
        // Paying the whole outstanding amount gives exactly the outstanding parts.
        let outstanding = [18_00, 48_00, 123_00, 120_00, 81_00, 210_00];
        assert_eq!(
            pro_rata(600_00, &outstanding).unwrap(),
            outstanding.to_vec()
        );
    }

    #[test]
    fn rejects_bad_weights() {
        assert!(pro_rata(1, &[]).is_none());
        assert!(pro_rata(1, &[0, 0]).is_none());
        assert!(pro_rata(1, &[5, -1]).is_none());
    }

    #[test]
    fn contingency_and_minimum() {
        assert_eq!(contingency(8_438_00, 1000), 843_80);
        assert_eq!(min_share(650_00, 4000), 260_00);
        assert_eq!(min_share(1_000_00, 4000), 400_00);
        assert_eq!(min_share(1, 4000), 1);
    }
}
