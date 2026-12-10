use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum NumberToken {
    // minus sign
    Negative,
    // 0
    Zero,
    // 1..=9
    Digit(u8),
    // 20, 30, 40
    MultipleOfTen(u8),
    // 1 = juu, 2 = hyaku, 3 = sen
    SmallPower(u8),
    // 4 = man, 8 = oku, 12 = chou, etc.
    LargePower(u8),
    // decimal separator
    Point,
    // -1 = bu, -2 = rin, -3 = mou
    Fraction(i8),
    // wari not allowed
    Wari,
}

pub const TOKEN_MATCHES: &[(NumberToken, &[&str])] = &[
    // negative
    (NumberToken::Negative, &["負"]),
    // zero
    (NumberToken::Zero, &["零", "〇"]),
    // digits
    (NumberToken::Digit(1), &["一", "壱", "弌", "壹"]),
    (NumberToken::Digit(2), &["二", "弐", "弍", "貳", "貮"]),
    (NumberToken::Digit(3), &["三", "参", "參", "弎"]),
    (NumberToken::Digit(4), &["四", "肆"]),
    (NumberToken::Digit(5), &["五", "伍"]),
    (NumberToken::Digit(6), &["六", "陸"]),
    (NumberToken::Digit(7), &["七", "漆", "柒"]),
    (NumberToken::Digit(8), &["八", "捌"]),
    (NumberToken::Digit(9), &["九", "玖"]),
    // small powers
    (NumberToken::SmallPower(1), &["十", "拾", "什"]),
    (NumberToken::MultipleOfTen(20), &["廿", "卄"]),
    (NumberToken::MultipleOfTen(30), &["卅", "丗"]),
    (NumberToken::MultipleOfTen(40), &["卌"]),
    (NumberToken::SmallPower(2), &["百", "陌", "佰"]),
    (NumberToken::SmallPower(3), &["千", "阡", "仟"]),
    // large powers
    (NumberToken::LargePower(4), &["万", "萬"]),
    (NumberToken::LargePower(8), &["億"]),
    (NumberToken::LargePower(12), &["兆"]),
    (NumberToken::LargePower(16), &["京"]),
    (NumberToken::LargePower(20), &["垓"]),
    (NumberToken::LargePower(24), &["𥝱", "秭"]),
    (NumberToken::LargePower(28), &["穣", "穰"]),
    (NumberToken::LargePower(32), &["溝"]),
    (NumberToken::LargePower(36), &["澗"]),
    (NumberToken::LargePower(40), &["正"]),
    (NumberToken::LargePower(44), &["載"]),
    (NumberToken::LargePower(48), &["極"]),
    (NumberToken::LargePower(52), &["恒河沙", "恆河沙"]),
    (NumberToken::LargePower(56), &["阿僧祇"]),
    (NumberToken::LargePower(60), &["那由他", "那由多"]),
    (NumberToken::LargePower(64), &["不可思議"]),
    (NumberToken::LargePower(68), &["無量大数", "無量大數"]),
    // wari
    (NumberToken::Wari, &["割"]),
    // point
    (NumberToken::Point, &["点"]),
    // fractions
    (NumberToken::Fraction(-1), &["分"]),
    (NumberToken::Fraction(-2), &["厘", "釐"]),
    (NumberToken::Fraction(-3), &["毛", "毫"]),
    (NumberToken::Fraction(-4), &["糸", "絲"]),
    (NumberToken::Fraction(-5), &["忽"]),
    (NumberToken::Fraction(-6), &["微"]),
    (NumberToken::Fraction(-7), &["繊", "纖"]),
    (NumberToken::Fraction(-8), &["沙"]),
    (NumberToken::Fraction(-9), &["塵"]),
    (NumberToken::Fraction(-10), &["埃"]),
    (NumberToken::Fraction(-11), &["渺"]),
    (NumberToken::Fraction(-12), &["漠"]),
    (NumberToken::Fraction(-13), &["模糊"]),
    (NumberToken::Fraction(-14), &["逡巡"]),
    (NumberToken::Fraction(-15), &["須臾"]),
    (NumberToken::Fraction(-16), &["瞬息"]),
    (NumberToken::Fraction(-17), &["弾指", "彈指"]),
    (NumberToken::Fraction(-18), &["刹那", "剎那"]),
    (NumberToken::Fraction(-19), &["六徳", "六德"]),
    (
        NumberToken::Fraction(-20),
        &["虚空", "空虚", "虛空", "空虛"],
    ),
    (NumberToken::Fraction(-21), &["清浄", "清淨"]),
    (NumberToken::Fraction(-22), &["阿頼耶", "阿賴耶"]),
    (NumberToken::Fraction(-23), &["阿摩羅"]),
    (NumberToken::Fraction(-24), &["涅槃寂静", "涅槃寂靜"]),
];

static MATCHES_BY_FIRST_CHAR: LazyLock<HashMap<char, Vec<(&'static str, NumberToken)>>> =
    LazyLock::new(|| {
        let mut map: HashMap<char, Vec<(&'static str, NumberToken)>> = HashMap::new();
        for &(token, matches) in TOKEN_MATCHES {
            for &entry in matches {
                let first = entry
                    .chars()
                    .next()
                    .expect("all TOKEN_MATCHES are non-empty");
                map.entry(first).or_default().push((entry, token));
            }
        }
        for entry_set in map.values_mut() {
            entry_set.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        }
        map
    });

impl NumberToken {
    pub fn lex<'src>(mut s: &'src str) -> Vec<Result<NumberToken, &'src str>> {
        let mbfc = &*MATCHES_BY_FIRST_CHAR;
        let mut toks = Vec::new();
        let mut pos = 0;
        let mut nonmatch_start: Option<usize> = None;

        while let Some(first) = s[pos..].chars().next() {
            let rest = &s[pos..];
            let matched = mbfc
                .get(&first)
                .and_then(|matches| matches.iter().find(|(pat, _)| rest.starts_with(pat)));

            if let Some((actual_match, tok)) = matched {
                if let Some(start) = nonmatch_start.take() {
                    toks.push(Err(&s[start..pos]));
                }
                toks.push(Ok(*tok));
                pos += actual_match.len();
            } else {
                nonmatch_start.get_or_insert(pos);
                pos += first.len_utf8();
            }
        }

        if let Some(start) = nonmatch_start {
            toks.push(Err(&s[start..pos]));
        }

        toks
    }
}
