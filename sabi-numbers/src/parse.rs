use crate::tokens::NumberToken;
use std::borrow::Borrow;

/*

number ::= [NEGATIVE] positive_number | ZERO
positive_number ::= integer_part | fractional_part | integer_part TEN fractional_part

integer_part ::= decreasing+(t → small_part LARGE_POWER(t)) { t ≥ 0 ; LARGE_POWER(0) = ε }
small_part ::= thousands_part [hundreds_part] [tens_part] [DIGIT]
             | hundreds_part [tens_part] [DIGIT]
             | tens_part [DIGIT]
             | DIGIT

thousands_part ::= [DIGIT] SEN
hundreds_part ::= [DIGIT] HYAKU
tens_part ::= [DIGIT] JUU | PREMULTIPLIED_TEN

fractional_part ::= [WARI → reject] decreasing+(t -> DIGIT FRACTIONAL(t)) { t < 0 }

 */

enum NumberParseError {}

pub fn parse_integer<I, S>(tokens: I) -> Result<i64, NumberParseError>
where
    I: IntoIterator<Item = S>,
    S: Borrow<NumberToken>,
{
    todo!();
}
