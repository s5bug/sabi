use crate::tokens::NumberToken;
use std::sync::LazyLock;

const BIG_POWERS: LazyLock<Vec<(u8, &'static str)>> = LazyLock::new(|| {
    let mut results = Vec::new();

    for (tok, sl) in crate::tokens::TOKEN_MATCHES {
        if let &NumberToken::LargePower(p) = tok {
            results.push((p, sl[0]))
        }
    }

    results.push((0, ""));

    // big to small
    results.sort_by(|(a, _), (b, _)| b.cmp(a));
    results
});

const SMALL_POWERS: LazyLock<Vec<(u8, &'static str)>> = LazyLock::new(|| {
    let mut results = Vec::new();

    for (tok, sl) in crate::tokens::TOKEN_MATCHES {
        if let &NumberToken::SmallPower(p) = tok {
            results.push((p, sl[0]))
        }
    }

    results.push((0, ""));

    // big to small
    results.sort_by(|(a, _), (b, _)| b.cmp(a));
    results
});

const DIGITS: [char; 10] = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];

pub fn print_integer(i: i64) -> String {
    if i == 0 {
        return String::from("零");
    }

    let mut res = String::new();

    if i < 0 {
        res.push_str("負");
    }
    let positive = i.unsigned_abs();

    let bp = &*BIG_POWERS;
    let sp = &*SMALL_POWERS;

    for &(be, name) in bp {
        let Some(higher_p10) = 10u64.checked_pow((be + 4) as u32) else {
            continue;
        };
        let Some(current_p10) = 10u64.checked_pow(be as u32) else {
            continue;
        };

        let this_part = (positive % higher_p10) / current_p10;

        if this_part == 0 {
            continue;
        }

        for &(se, name) in sp {
            let higher_p10 = 10u64.pow((se + 1) as u32);
            let current_p10 = 10u64.pow(se as u32);

            let this_part = (this_part % higher_p10) / current_p10;

            if this_part == 0 {
                continue;
            } else if current_p10 == 1 || this_part != 1 {
                res.push(DIGITS[this_part as usize]);
            }

            res.push_str(name);
        }

        res.push_str(name);
    }

    res
}
