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

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum NumberParseError {}

impl NumberParseError {
    pub fn probably_not_number(&self) -> bool {
        todo!()
    }
}

struct Cursor<'a> {
    tokens: &'a [NumberToken],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(tokens: &'a [NumberToken]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&'a NumberToken> {
        self.tokens.get(self.pos)
    }

    fn peek_ahead(&self, ahead: usize) -> Option<&'a NumberToken> {
        self.tokens.get(self.pos + ahead)
    }

    fn chomp(&mut self, count: usize) {
        self.pos += count;
    }

    fn eat(&mut self, expected: NumberToken) -> bool {
        if self.peek() == Some(&expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn is_empty(&self) -> bool {
        self.peek().is_none()
    }

    // grammar

    fn first_set_small_part(&self) -> bool {
        match self.peek() {
            Some(&NumberToken::Digit(_)) => true,
            Some(&NumberToken::SmallPower(_)) => true,
            Some(&NumberToken::MultipleOfTen(_)) => true,
            _ => false,
        }
    }

    fn eat_small_part(&mut self) -> Result<u16, NumberParseError> {
        let mut total: u16 = 0;
        let mut previous_power: u8 = 4;
        let mut matched: bool = false;

        loop {
            match self.peek() {
                Some(&NumberToken::Digit(x)) => {
                    if let Some(&NumberToken::SmallPower(p)) = self.peek_ahead(1) {
                        if p >= previous_power {
                            todo!("error with wrong power order")
                        }
                        self.chomp(2);
                        total += (x as u16) * 10u16.pow(p as u32);
                        previous_power = p;
                        matched = true;
                    } else {
                        self.chomp(1);
                        total += x as u16;
                        matched = true;
                        break;
                    }
                }
                Some(&NumberToken::SmallPower(p)) => {
                    if p >= previous_power {
                        todo!("error with wrong power order")
                    }
                    self.chomp(1);
                    total += 10u16.pow(p as u32);
                    previous_power = p;
                    matched = true;
                }
                Some(&NumberToken::MultipleOfTen(x)) => {
                    if 1 >= previous_power {
                        todo!("error with wrong power order")
                    }
                    self.chomp(1);
                    total += x as u16;
                    previous_power = 1;
                    matched = true;
                }
                _ => break,
            }
        }

        if matched {
            Ok(total)
        } else {
            todo!("error with expected small number part")
        }
    }

    fn eat_big_part(&mut self) -> Result<u64, NumberParseError> {
        let mut total: u64 = 0;
        let mut previous_power: u8 = u8::MAX;

        loop {
            let small_part = self.eat_small_part()? as u64;
            match self.peek() {
                Some(&NumberToken::LargePower(p)) => {
                    if p >= previous_power {
                        todo!("error with out of order power")
                    }
                    self.chomp(1);

                    // TODO handle overflow
                    let multiplied_part = small_part * 10u64.pow(p as u32);
                    total += multiplied_part;
                    previous_power = p;

                    if !self.first_set_small_part() {
                        break;
                    }
                }
                _ => {
                    // TODO handle overflow
                    total += small_part;
                    break;
                }
            }
        }

        Ok(total)
    }

    fn eat_integer(&mut self) -> Result<i64, NumberParseError> {
        if self.eat(NumberToken::Zero) {
            return if self.is_empty() {
                Ok(0)
            } else {
                todo!("error for tokens following zero")
            };
        }

        let negative = self.eat(NumberToken::Negative);
        // TODO specialized error for double negative, negative zero, and bare negative

        let magnitude = self.eat_big_part()?;

        // TODO handle overflow
        if negative {
            Ok(-1 * (magnitude as i64))
        } else {
            Ok(magnitude as i64)
        }
    }
}

pub fn parse_integer(tokens: &[NumberToken]) -> Result<i64, NumberParseError> {
    let mut cur = Cursor::new(tokens);

    let i = cur.eat_integer()?;

    if cur.is_empty() {
        Ok(i)
    } else {
        todo!("error with trailing non-number part")
    }
}
