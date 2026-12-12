use crate::ast::{Def, ExprF, Name, Pattern, Sabi, SpannedExpr, StrPart, TopLevel, ValDef};
use crate::jmdict_flags::{FstEntry, SurfaceFlags};
use bitflags::bitflags;
use chumsky::pratt::*;
use chumsky::prelude::*;
use sabi_numbers::parse::NumberParseError;
use sabi_numbers::tokens::NumberToken;
use std::borrow::Cow;
use unicode_script::{Script, UnicodeScript};
// TODO turn relevant // comments into /// doc comments
// TODO better error recovery: unified lexer+parser means error handling is hard

// expressions parse whatever form they're in and then are rejected based on context
bitflags! {
    #[derive(Debug, Copy, Clone, PartialEq, Eq)]
    pub struct ClauseForm: u8 {
        // direct noun (value)
        const NOMINAL    = 1 << 0;
        // dictionary form verb/adjective
        const FINITE     = 1 << 1;
        // -te conjugation
        const TE         = 1 << 2;
        // renyoukei conj
        const CONNECTIVE = 1 << 3;
        // sequence of statements before ということ
        const BLOCK      = 1 << 4;
        // こと in XをYすること
        const KOTO       = 1 << 5;

        const FINAL = Self::NOMINAL.bits() | Self::FINITE.bits() | Self::BLOCK.bits();
    }
}

impl ClauseForm {
    fn from_surface_flags(flags: SurfaceFlags) -> ClauseForm {
        let mut cf = ClauseForm::empty();
        if flags.intersects(SurfaceFlags::FINITES) {
            cf |= ClauseForm::FINITE;
        }
        if flags.intersects(SurfaceFlags::TES) {
            cf |= ClauseForm::TE;
        }
        if flags.intersects(SurfaceFlags::CONNECTIVES) {
            cf |= ClauseForm::CONNECTIVE;
        }
        cf
    }
}

fn is_han(c: char) -> bool {
    c.script() == Script::Han || c == '々'
}

fn inflected<'dict, 'src>(
    dict: &'dict fst::Map<&'dict [u8]>,
    forms: &'dict str,
    required: SurfaceFlags,
    grammatical: SurfaceFlags,
) -> impl Parser<'src, &'src str, (SurfaceFlags, Vec<&'dict str>), extra::Err<Rich<'src, char>>> + Clone
{
    custom(move |inp| {
        let before = inp.cursor();
        let rest: &'src str = inp.slice_from(&before..);

        let fst = dict.as_fst();
        let mut node = fst.root();
        let mut out = fst::raw::Output::zero();
        // (byte_len of match, raw bits of entry)
        let mut best: Option<(usize, FstEntry)> = None;

        for (i, b) in rest.bytes().enumerate() {
            // traverse the FST by the given byte
            let Some(idx) = node.find_input(b) else { break };

            let t = node.transition(idx);
            out = out.cat(t.out);
            node = fst.node(t.addr);

            if node.is_final() {
                // i always increases so any accept is always new best
                let byte_len = i + 1;
                let raw_bits = out.cat(node.final_output()).value();
                let fst_entry = FstEntry::from_raw(raw_bits);

                // 話して should be [Verb(hanasu | te)], not [Noun(hanashi), Verb(suru | te)]
                // 出力する should be [Noun(shutsuryoku), Verb(suru)], not [Verb(deru | renyoukei), Noun(chikara), Verb(suru)]
                // the solution is to check if we're splitting up han text when matching a renyoukei:
                let before = rest.get(..byte_len).and_then(|b| b.chars().next_back());
                let after = rest.get(byte_len..).and_then(|a| a.chars().next());
                if fst_entry.flags().intersects(SurfaceFlags::CONNECTIVES)
                    && before.is_some_and(is_han)
                    && after.is_some_and(is_han)
                {
                    // this skips 出る (renyoukei) in 出力
                    continue;
                }

                best = Some((byte_len, fst_entry))
            }
        }

        // FIXME we're producing 0-length spans here because it's correct to not advance inp
        let Some((byte_len, fst_entry)) = best else {
            // TODO check this error message
            return Err(Rich::custom(
                inp.span_since(&before),
                "expected verb/adjective",
            ));
        };

        if !fst_entry.flags().intersects(required) {
            // TODO see if a better error can be produced here
            return Err(Rich::custom(
                inp.span_since(&before),
                "wrong conjugation/PoS",
            ));
        }

        for _ in rest[..byte_len].chars() {
            // advance the input past what we matched
            inp.next();
        }

        Ok((fst_entry.flags(), fst_entry.dictionary_forms(forms)))
    })
    .validate(move |ent @ (flags, _), e, emitter| {
        // if it's ungrammatical, continue with an error

        let intersection = grammatical & flags;
        if intersection.is_empty() {
            // TODO actually print a proper error
            emitter.emit(Rich::custom(
                e.span(),
                format!("expected {:?}, found {:?}", grammatical, flags),
            ))
        }

        ent
    })
}

fn ja_paren<'src: 'b, 'b, O: 'b>(item: BoxedParser<'src, 'b, O>) -> BoxedParser<'src, 'b, O> {
    choice((
        item.clone().delimited_by(just('（'), just('）')),
        item.clone().delimited_by(just('〈'), just('〉')),
        item.delimited_by(just('【'), just('】')),
    ))
    .boxed()
}

fn list_to<'src: 'b, 'b>() -> BoxedParser<'src, 'b, ()> {
    just('と')
        .and_is(choice((just("という"), just("と言う"), just("とは"))).not())
        .ignored()
        .boxed()
}

// 1+
fn explicit_list<'src: 'b, 'b, Item: 'b>(
    item: BoxedParser<'src, 'b, Item>,
) -> BoxedParser<'src, 'b, Vec<Item>> {
    let continue_to = list_to()
        .ignore_then(item.clone())
        .repeated()
        .at_least(1)
        .collect::<Vec<_>>();

    let continue_comma = just('、')
        .ignore_then(item.clone())
        .repeated()
        .at_least(1)
        .collect::<Vec<_>>()
        .then(list_to().ignore_then(item.clone()).or_not())
        .map(|(mut xs, last)| {
            if let Some(x) = last {
                xs.push(x);
            }
            xs
        });

    item.then(choice((continue_to, continue_comma)).or_not())
        .map(|(h, t)| std::iter::once(h).chain(t.into_iter().flatten()).collect())
        .boxed()
}

// 2+
fn explicit_multilist<'src: 'b, 'b, Item: 'b>(
    item: BoxedParser<'src, 'b, Item>,
) -> BoxedParser<'src, 'b, Vec<Item>> {
    let continue_to = list_to()
        .ignore_then(item.clone())
        .repeated()
        .at_least(1)
        .collect::<Vec<_>>();

    let continue_comma = just('、')
        .ignore_then(item.clone())
        .repeated()
        .at_least(1)
        .collect::<Vec<_>>()
        .then(list_to().ignore_then(item.clone()).or_not())
        .map(|(mut xs, last)| {
            if let Some(x) = last {
                xs.push(x);
            }
            xs
        });

    item.then(choice((continue_to, continue_comma)))
        .map(|(h, t)| std::iter::once(h).chain(t).collect())
        .boxed()
}

fn validate_form<'src, R>(
    p: impl Parser<'src, &'src str, R, extra::Err<Rich<'src, char>>> + Clone,
    access: impl Fn(&R) -> ClauseForm + Clone,
    cf: ClauseForm,
) -> impl Parser<'src, &'src str, R, extra::Err<Rich<'src, char>>> + Clone {
    p.validate(move |r, e, emit| {
        if (cf & access(&r)).is_empty() {
            // TODO replace with real error message
            emit.emit(Rich::custom(
                e.span(),
                format!("expected {:?}, found {:?}", cf, access(&r)),
            ))
        }

        r
    })
}

type BoxedParser<'src, 'b, O> =
    chumsky::Boxed<'src, 'b, &'src str, O, extra::Err<Rich<'src, char>>>;

fn make_binop<'dict, 'src, 'b>(
    l: (ClauseForm, SpannedExpr<'dict, 'src>),
    o: Spanned<&'src str>,
    r: (ClauseForm, SpannedExpr<'dict, 'src>),
    e: &mut chumsky::input::MapExtra<'src, 'b, &'src str, extra::Err<Rich<'src, char>>>,
) -> (ClauseForm, SpannedExpr<'dict, 'src>) {
    let (left_form, left) = l;
    let (right_form, right) = r;
    let expr = ExprF::Apply {
        callee: SpannedExpr::boxed(o.span, ExprF::Var(Name::Exact(o.inner))),
        args: vec![left, right],
    };
    (right_form, SpannedExpr::new(e.span(), expr))
}

fn match_digit<'src: 'b, 'b>() -> BoxedParser<'src, 'b, ()> {
    let big_str: String = sabi_numbers::tokens::TOKEN_MATCHES
        .iter()
        .filter_map(|(tok, slice)| {
            if matches!(tok, NumberToken::Zero | NumberToken::Digit(_)) {
                Some(slice.iter().copied())
            } else {
                None
            }
        })
        .flatten()
        .collect();

    one_of(big_str).ignored().boxed()
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum HanClassification<'src> {
    // TODO support more number types
    Number(i64),
    InvalidNumber(NumberParseError),
    Nil,
    Unit,
    Noun(&'src str),
}

fn classify_han<'src>(han: &'src str) -> HanClassification<'src> {
    match han {
        "空" => return HanClassification::Nil,
        "無" => return HanClassification::Unit,
        _ => {}
    }

    let Ok(num_toks) = NumberToken::lex(han)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
    else {
        return HanClassification::Noun(han);
    };

    match sabi_numbers::parse::parse_integer(num_toks.as_slice()) {
        Ok(n) => HanClassification::Number(n),
        Err(npe) if npe.probably_not_number() => HanClassification::Noun(han),
        Err(npe) => HanClassification::InvalidNumber(npe),
    }
}

// lifetimes:
// - 'src outlives (exclusive in practice) 'b because the parser ('b) borrows from 'src
// - 'dict outlives (inclusive) 'src because the parser can produce 'dict spans
pub fn sabi_parser<'dict: 'src, 'src: 'b, 'b>(
    dict: &'dict fst::Map<&'dict [u8]>,
    forms: &'dict str,
) -> BoxedParser<'src, 'b, Sabi<'dict, 'src>> {
    // begin Tokens

    let chuu_comment = just('註')
        .ignore_then(any().and_is(just('。').not()).repeated())
        .ignore_then(just('。'))
        .ignored();
    let kome_comment = just('※')
        .ignore_then(any().and_is(just('\n').not()).repeated())
        .ignore_then(just('\n').ignored().or(end()))
        .ignored();
    let comment = choice((chuu_comment, kome_comment));

    let ws = any().filter(|c: &char| c.is_whitespace()).ignored();
    let trivia: BoxedParser<'src, 'b, ()> = choice((ws, comment)).repeated().ignored().boxed();

    macro_rules! tok {
        ($p:expr) => {
            ($p).then_ignore(trivia.clone())
        };
    }

    let end_of_declaration = tok!(just('。')).ignored();

    let comma = tok!(just('、')).ignored();
    let ha = tok!(just('は')).ignored();
    let mo = tok!(just('も')).ignored();
    let de = tok!(just('で')).ignored();
    let ni = tok!(just('に')).ignored();

    let copula_final: BoxedParser<'src, 'b, ClauseForm> = tok!(choice((
        just("でございます"),
        just("で御座います"),
        just("である"),
        just("で在る"),
        just("です"),
        just("だ"),
    )))
    .to(ClauseForm::FINITE)
    .boxed();
    let copula_connective: BoxedParser<'src, 'b, ClauseForm> =
        tok!(choice((just("であり"), just("で在り"), just("で"))))
            .to(ClauseForm::CONNECTIVE)
            .boxed();

    let suru_finite_raw =
        choice((just("します"), just("為ます"), just("する"), just("為る"))).to(ClauseForm::FINITE);
    let suru_te_raw = choice((just("して"), just("為て"))).to(ClauseForm::TE);
    let suru_conn_raw = choice((
        just("し"),
        // no "為" here to allow for 行為 to be treated as a noun
    ))
    .to(ClauseForm::CONNECTIVE);

    let suru_any_raw = choice((suru_finite_raw, suru_te_raw, suru_conn_raw));
    let suru_any: BoxedParser<'src, 'b, ClauseForm> = tok!(suru_any_raw).boxed();
    let suru_validate_finite = validate_form(suru_any.clone(), |x| *x, ClauseForm::FINITE);

    // the computer does for the user
    let kureru_finite = tok!(choice((
        just("くれます"),
        just("呉れます"),
        just("くれる"),
        just("呉れる"),
    )))
    .to(ClauseForm::FINITE);
    let kureru_te = tok!(choice((just("くれて"), just("呉れて")))).to(ClauseForm::TE);
    let kureru_conn = tok!(choice((just("くれ"), just("呉れ")))).to(ClauseForm::CONNECTIVE);

    // the computer does something regrettable (failure paths, etc.) or irreversible
    let shimau_finite = tok!(choice((
        just("しまいます"),
        just("仕舞います"),
        just("終います"),
        just("了います"),
        just("蔵います"),
        just("しまう"),
        just("仕舞う"),
        just("終う"),
        just("了う"),
        just("蔵う"),
    )))
    .to(ClauseForm::FINITE);
    let shimau_te = tok!(choice((
        just("しまって"),
        just("仕舞って"),
        just("終って"),
        just("了って"),
        just("蔵って"),
    )))
    .to(ClauseForm::TE);
    let shimau_conn = tok!(choice((
        just("しまい"),
        just("仕舞い"),
        just("終い"),
        just("了い"),
        just("蔵い"),
    )))
    .to(ClauseForm::CONNECTIVE);

    let verb_followup: BoxedParser<'src, 'b, ClauseForm> = choice((
        kureru_finite,
        kureru_te,
        kureru_conn,
        shimau_finite,
        shimau_te,
        shimau_conn,
    ))
    .boxed();

    let lambda_aru = tok!(choice((just("或る"), just("或")))).ignored();

    let list_made_raw = choice((just("まで"), just("迄")));
    let list_made = tok!(list_made_raw);
    let list_miman_raw = just("未満");
    let list_miman = tok!(list_miman_raw);
    let list_ijou_raw = just("以上");
    let list_ijou = tok!(list_ijou_raw);

    let case = tok!(just("場合は")).ignored();
    let otherwise = tok!(choice((
        just("けれども"),
        just("けれど"),
        just("けど"),
        just("が")
    )))
    .ignored();

    let moshi = tok!(choice((
        just("もしかしたら"),
        just("若しかしたら"),
        just("若しも"),
        just("もしも"),
        just("もし"),
        just("若し"),
    )))
    .ignored();

    let condition_whether = tok!(just("かどうか"));

    let defn_toiu = tok!(choice((just("という"), just("と言う")))).ignored();
    let defn_koto = tok!(choice((just("こと"), just("事")))).ignored();

    // 足する is likely a part of ???足 (noun) + suru, so let the ru hang on
    let arith_add = just("足す").and_is(just("足する").not());
    let arith_sub = just("引く");
    let arith_mul = just("掛ける");
    let arith_div = just("割る");
    let arith_verb_raw = choice((arith_add, arith_sub, arith_mul, arith_div));

    // tadashi functions as where (x where y = z, t = u)
    let tadashi_raw = choice((just("ただし"), just("但し")));
    let tadashi = tok!(tadashi_raw).ignored();

    // nouns end when followed by suru / its forms (ends in kana, note we exclude bare 為 from suru_conn), or by arithmetic op, or by `where`/tadashi
    let noun_stop_boundary = choice((
        suru_any_raw.ignored(),
        list_made_raw.ignored(),
        list_miman_raw.ignored(),
        list_ijou_raw.ignored(),
        arith_verb_raw.ignored(),
        tadashi_raw.ignored(),
    ));

    // variables are kata (kata | number)* tachi?
    let tachi = just('達').ignored();
    let katakana_char = just('ー')
        .or(any().filter(|c: &char| c.script() == Script::Katakana))
        .ignored();

    let variable_name: BoxedParser<'src, 'b, &'src str> = tok!(
        katakana_char
            .ignore_then(choice((katakana_char.ignored(), match_digit().ignored(),)).repeated())
            .ignore_then(tachi.or_not())
            .ignored()
            .to_slice()
    )
    .boxed();

    // noun must be made of han
    let han_char = just('々')
        .or(any().filter(|c: &char| c.script() == Script::Han))
        .ignored();
    let han_word_raw: BoxedParser<'src, 'b, &'src str> = han_char
        .and_is(noun_stop_boundary.not())
        .repeated()
        .at_least(1)
        .to_slice()
        .boxed();

    let classified_han_raw: BoxedParser<'src, 'b, HanClassification<'src>> =
        han_word_raw.map(classify_han).boxed();

    let classified_han: BoxedParser<'src, 'b, HanClassification<'src>> =
        tok!(classified_han_raw.clone()).boxed();

    let noun: BoxedParser<'src, 'b, &'src str> = classified_han
        .clone()
        .try_map(|ch, span| {
            if let HanClassification::Noun(n) = ch {
                Ok(n)
            } else {
                // TODO make this error better
                Err(Rich::custom(span, "expected noun"))
            }
        })
        .boxed();

    let raw_number: BoxedParser<'src, 'b, i64> = classified_han_raw
        .clone()
        .try_map(|ch, span| {
            if let HanClassification::Number(vn) = ch {
                Ok(Ok(vn))
            } else if let HanClassification::InvalidNumber(npe) = ch {
                Ok(Err(npe))
            } else {
                // TODO make this error better
                Err(Rich::custom(span, "expected number"))
            }
        })
        .validate(|r, e, emit| {
            match r {
                Ok(n) => n,
                Err(npe) => {
                    // TODO make this error better
                    emit.emit(Rich::custom(e.span(), "invalid number"));
                    0i64
                }
            }
        })
        .boxed();

    let number: BoxedParser<'src, 'b, i64> = tok!(raw_number.clone()).boxed();

    // end Tokens

    let cons_list: BoxedParser<'src, 'b, _> = recursive::<_, Pattern<'src>, _, _, _>(|cons_list| {
        let cons_elmt = choice((
            ja_paren(cons_list.boxed()),
            variable_name.clone().map(|v| Pattern::Var(v)),
            tok!(just('空')).to(Pattern::Nil),
        ));

        cons_elmt
            .clone()
            .then_ignore(tok!(just('・')))
            .repeated()
            .at_least(1)
            .foldr(cons_elmt.clone(), |head, tail| {
                Pattern::Cons(Box::new(head), Box::new(tail))
            })
    })
    .boxed();

    let param_pattern: BoxedParser<'src, 'b, Pattern> = choice((
        cons_list.clone(),
        ja_paren(cons_list.clone()),
        variable_name.clone().map(Pattern::Var),
        classified_han
            .clone()
            .filter(|ch| *ch == HanClassification::Nil)
            .to(Pattern::Nil),
    ))
    .boxed();

    let param_list: BoxedParser<'src, 'b, Vec<Pattern>> = explicit_list(param_pattern).boxed();

    let binding_lhs = choice((
        cons_list.clone(),
        variable_name.clone().map(Pattern::Var),
        noun.clone().map(Pattern::Var),
    ));

    let expr = {
        let mut expr = Recursive::declare();
        let mut single_expr = Recursive::declare();
        let mut stmt_seq = Recursive::declare();

        let expr_final_form: BoxedParser<'src, 'b, (ClauseForm, SpannedExpr<'dict, 'src>)> =
            validate_form(expr.clone(), |(c, _)| *c, ClauseForm::FINAL).boxed();
        let single_expr_final_form: BoxedParser<'src, 'b, (ClauseForm, SpannedExpr<'dict, 'src>)> =
            validate_form(single_expr.clone(), |(c, _)| *c, ClauseForm::FINAL).boxed();

        let if_branch_ender = choice((
            tok!(just("そうでなければ")).ignored(),
            tok!(just("そうでない")).then(case.clone()).ignored(),
        ));
        let stmt_comma = comma.clone().then_ignore(if_branch_ender.not());

        let paren_expr = ja_paren(expr_final_form.clone()).map(|(_, e)| (ClauseForm::NOMINAL, e));

        // strings can be written with 「」 or 『』, interpolation with 《》
        let interp_open = just('《');
        let interp_close = just('》');
        let interp = expr_final_form
            .clone()
            .delimited_by(interp_open, interp_close)
            .map_with(|(_, expr), e| StrPart::Interpolation(expr));

        let escape_char = just('※');
        let escape_kome: BoxedParser<'src, 'b, char> = escape_char.to('※').boxed();
        // TODO escapes for 「」『』
        let escape_newline: BoxedParser<'src, 'b, char> = just('行').to('\n').boxed();
        // leaving out tab on purpose for now, but ※表 if I ever add it
        // todo make this use the proper expression parenthetical?
        let escape_unicode: BoxedParser<'src, 'b, char> = just('字')
            .ignore_then(
                // TODO han_word_raw and manual classification to forbid ws/comments
                raw_number
                    .clone()
                    .validate(|cn: i64, e, emit| {
                        let Ok(in_range) = u32::try_from(cn) else {
                            // TODO make this error better
                            emit.emit(Rich::custom(e.span(), "invalid unicode escape"));
                            return '\0';
                        };
                        let Ok(as_char) = char::try_from(in_range) else {
                            emit.emit(Rich::custom(e.span(), "invalid unicode escape"));
                            return '\0';
                        };
                        as_char
                    })
                    .delimited_by(just("【"), just("】")),
            )
            .boxed();
        let escape = escape_char.ignore_then(choice((escape_kome, escape_newline, escape_unicode)));

        let escape_cow = escape
            .clone()
            .map(String::from)
            .map(Cow::Owned)
            .map(StrPart::Literal);

        let mk_string = |open: char, close: char| -> BoxedParser<'src, 'b, Vec<StrPart<'src, _>>> {
            let nonempty_text_part = any()
                .and_is(choice((just(close), interp_open, escape_char)).not())
                .repeated()
                .at_least(1)
                .to_slice()
                .map(|sl: &str| StrPart::Literal(Cow::Borrowed(sl)));
            choice((interp.clone(), escape_cow, nonempty_text_part))
                .repeated()
                .collect::<Vec<_>>()
                .delimited_by(just(open), just(close))
                .boxed()
        };
        let string = mk_string('「', '」').then_ignore(trivia.clone());

        let char: BoxedParser<'src, 'b, char> = choice((
            any().and_is(choice((just('』'), escape_char)).not()),
            escape.clone(),
        ))
        .delimited_by(just('『'), just('』'))
        .then_ignore(trivia.clone())
        .boxed();

        let atom = choice((
            string.map(ExprF::Str),
            char.map(ExprF::Char),
            variable_name.clone().map(Name::Exact).map(ExprF::Var),
            classified_han_raw
                .clone()
                .validate(|ch, e, emit| {
                    match ch {
                        HanClassification::Number(i) => ExprF::Int(i),
                        HanClassification::InvalidNumber(npe) => {
                            // TODO make this error better
                            emit.emit(Rich::custom(e.span(), "invalid number"));
                            // TODO ExprF::Error
                            ExprF::Int(0)
                        }
                        HanClassification::Nil => ExprF::Nil,
                        HanClassification::Unit => ExprF::Unit,
                        HanClassification::Noun(sl) => ExprF::Var(Name::Exact(sl)),
                    }
                })
                .then_ignore(trivia.clone()),
        ))
        .map_with(|expr, e| SpannedExpr::new(e.span(), expr))
        .map(|expr| (ClauseForm::NOMINAL, expr));

        let arg = choice((paren_expr.clone(), atom.clone()));

        let lambda: BoxedParser<'src, 'b, _> = lambda_aru
            .clone()
            .ignore_then(param_list.clone())
            .then_ignore(de.clone())
            .then_ignore(comma.clone().or_not())
            .then(stmt_seq.clone())
            .map_with(|(params, (form, body)), e| {
                let expr = ExprF::Lambda {
                    params,
                    body: Box::new(body),
                };
                (form, SpannedExpr::new(e.span(), expr))
            })
            .boxed();

        // suru can target a lambda, variable name, or a noun
        let suru_verb = choice((
            lambda.clone().map(|(_, e)| e),
            variable_name
                .clone()
                .map(Name::Exact)
                .map(ExprF::Var)
                .map_with(|expr, e| SpannedExpr::new(e.span(), expr)),
            noun.clone()
                .map(Name::Exact)
                .map(ExprF::Var)
                .map_with(|expr, e| SpannedExpr::new(e.span(), expr)),
        ))
        .then(suru_any.clone())
        .map(|(expr, suru_form)| (suru_form, expr));

        // to act on something we can either choose a noun/lambda to suru it with or an already-defined verb
        let base_verb = choice((
            inflected(dict, forms, SurfaceFlags::VERBS, SurfaceFlags::VERBS).map_with(
                |(flags, candidates), e| {
                    let form = ClauseForm::from_surface_flags(flags);
                    let expr = ExprF::Var(Name::Candidates(candidates));
                    (form, SpannedExpr::new(e.span(), expr))
                },
            ),
            suru_verb.clone(),
        ));

        // TODO validate the base verb form to make sure the followup is only present against _TE
        let verb = base_verb
            .then(verb_followup.clone().or_not())
            .validate(|((base_form, base_expr), followup), e, emit| {
                if let Some(followup) = followup {
                    if !base_form.intersects(ClauseForm::TE) {
                        // TODO improve this error message
                        emit.emit(Rich::custom(e.span(), "-te form expected before followup"))
                    }
                    (followup, base_expr)
                } else {
                    (base_form, base_expr)
                }
            })
            .then_ignore(trivia.clone());

        let nullary_base_verb = choice((
            inflected(
                dict,
                forms,
                SurfaceFlags::VERBS - SurfaceFlags::VERB_CONNECTIVE,
                SurfaceFlags::VERBS - SurfaceFlags::VERB_CONNECTIVE,
            )
            .map_with(|(flags, candidates), e| {
                let form = ClauseForm::from_surface_flags(flags);
                let expr = ExprF::Var(Name::Candidates(candidates));
                (form, SpannedExpr::new(e.span(), expr))
            }),
            suru_verb.clone(),
        ));

        let nullary_verb: BoxedParser<'src, 'b, _> = nullary_base_verb
            .then(verb_followup.clone().or_not())
            .then(defn_koto.clone().or_not())
            .validate(|(((base_form, base_expr), followup), koto), e, emit| {
                let before_koto_form = if let Some(followup) = followup {
                    if !base_form.intersects(ClauseForm::TE) {
                        // TODO make this error better
                        emit.emit(Rich::custom(e.span(), "-te form expected before followup"))
                    }
                    followup
                } else {
                    base_form
                };
                let form = if koto.is_some() {
                    // TODO improve this errorlet form = if koto.is_some() {
                    //             if !verb_form.intersects(ClauseForm::FINITE) {
                    //                 emit.emit(Rich::custom(e.span(), "expected finite verb before こと"));
                    //             }
                    //             ClauseForm::NOMINAL | ClauseForm::KOTO
                    //         } else {
                    //             verb_form
                    //         }; message
                    // TODO create helpers for common errors
                    if !before_koto_form.intersects(ClauseForm::FINITE) {
                        emit.emit(Rich::custom(
                            e.span(),
                            "expected dictionary-form verb before koto",
                        ));
                    }
                    ClauseForm::NOMINAL | ClauseForm::KOTO
                } else {
                    before_koto_form
                };
                let expr = ExprF::Apply {
                    callee: Box::new(base_expr),
                    args: vec![],
                };
                (form, SpannedExpr::new(e.span(), expr))
            })
            .then_ignore(trivia.clone())
            .boxed();

        // prefixed_arg allows XいYでZる to be [like] Z(X(Y))
        let prefixed_arg: BoxedParser<'src, 'b, (ClauseForm, SpannedExpr<'dict, 'src>)> =
            inflected(
                dict,
                forms,
                SurfaceFlags::ADJ_I_FINITE,
                SurfaceFlags::ADJ_I_FINITE,
            )
            .map(|(_, candidates)| Name::Candidates(candidates))
            .spanned()
            .repeated()
            .foldr_with(arg, |head, (tail_form, tail), e| {
                let expr = ExprF::Apply {
                    callee: SpannedExpr::boxed(head.span, ExprF::Var(head.inner)),
                    args: vec![tail],
                };
                (tail_form, SpannedExpr::new(e.span(), expr))
            })
            .boxed();

        let arith_expr: BoxedParser<'src, 'b, (ClauseForm, SpannedExpr<'dict, 'src>)> =
            prefixed_arg
                .clone()
                .pratt((
                    infix(
                        left(1),
                        tok!(choice((arith_add, arith_sub)).spanned()),
                        make_binop,
                    ),
                    infix(
                        left(2),
                        tok!(choice((arith_mul, arith_div)).spanned()),
                        make_binop,
                    ),
                ))
                .boxed();

        // 0..=
        let range_zero_made = list_made.clone();
        // 0..
        let range_zero_miman = list_miman.clone();
        // ..=
        let range_tilde =
            tok!(choice((just('\u{301C}'), just('\u{FF5E}')))).ignore_then(arith_expr.clone());
        let range_kara_made = tok!(just("から"))
            .ignore_then(arith_expr.clone())
            .then_ignore(list_made.clone());
        // ..
        let range_ijou_miman = list_ijou
            .ignore_then(arith_expr.clone())
            .then_ignore(list_miman.clone());

        let range_expr: BoxedParser<'src, 'b, _> = arith_expr
            .clone()
            .then(choice((
                range_zero_made.to((None, true)),
                range_zero_miman.to((None, false)),
                range_tilde.map(|end| (Some(end), true)),
                range_kara_made.map(|(_, end)| (Some((ClauseForm::NOMINAL, end)), true)),
                range_ijou_miman.map(|(_, end)| (Some((ClauseForm::NOMINAL, end)), false)),
            )))
            .map_with(|((_, end_or_start), (definite_end, inclusive)), e| {
                let (form, start, end) = if let Some((form, end)) = definite_end {
                    (form, Some(end_or_start), end)
                } else {
                    (ClauseForm::NOMINAL, None, end_or_start)
                };
                let expr = ExprF::Range {
                    lower: start.map(Box::new),
                    upper: Box::new(end),
                    inclusive,
                };
                (form, SpannedExpr::new(e.span(), expr))
            })
            .boxed();

        let cons_expr: BoxedParser<'src, 'b, _> = prefixed_arg
            .clone()
            .then_ignore(tok!(just('・')))
            .repeated()
            .at_least(1)
            .foldr_with(prefixed_arg.clone(), |(_, head), (tail_form, tail), e| {
                let expr = ExprF::Cons(Box::new(head), Box::new(tail));
                (tail_form, SpannedExpr::new(e.span(), expr))
            })
            .boxed();

        let list_item: BoxedParser<'src, 'b, (ClauseForm, SpannedExpr<'dict, 'src>)> =
            choice((range_expr.clone(), cons_expr.clone(), arith_expr.clone())).boxed();

        let list_expr: BoxedParser<'src, 'b, _> = explicit_multilist(list_item.clone())
            .map_with(|l, e| {
                let expr = ExprF::List(l.into_iter().map(|(_, e)| e).collect());
                (ClauseForm::NOMINAL, SpannedExpr::new(e.span(), expr))
            })
            .boxed();

        let arg_list: BoxedParser<'src, 'b, _> = explicit_list(list_item.clone()).boxed();

        // TODO add ooiwake[deha, ja, ga]nai and ookunai
        // TODO map to binops
        let compare_direction = tok!(choice((just("多い"), just("少ない"))));
        let compare_suffix = choice((
            ni.clone().ignore_then(tok!(just("等しい")).spanned()),
            tok!(just("より")).ignore_then(compare_direction.spanned()),
        ))
        .map(|spanned| spanned.map(Name::Exact))
        .map(|spanned| spanned.map(ExprF::Var))
        .map(|spanned| SpannedExpr::new(spanned.span, spanned.inner));
        let compare_expr: BoxedParser<'src, 'b, _> = prefixed_arg
            .clone()
            .then_ignore(tok!(just('が')))
            .then(prefixed_arg.clone())
            .then(compare_suffix)
            .map_with(|(((_, x), (_, y)), adjective), e| {
                let form = ClauseForm::FINITE;
                let expr = ExprF::Apply {
                    callee: Box::new(adjective),
                    args: vec![x, y],
                };
                (form, SpannedExpr::new(e.span(), expr))
            })
            .boxed();

        let exists = tok!(choice((just("がある"), just("が有る"))))
            .to_span()
            .map(|span| SpannedExpr::new(span, ExprF::Var(Name::Exact("有る"))));
        let has_expr: BoxedParser<'src, 'b, _> = prefixed_arg
            .clone()
            .then_ignore(ni.clone())
            .then(prefixed_arg.clone())
            .then(exists)
            .map_with(|(((_, m), (_, k)), v), e| {
                let form = ClauseForm::FINITE;
                let expr = ExprF::Apply {
                    callee: Box::new(v),
                    args: vec![m, k],
                };
                (form, SpannedExpr::new(e.span(), expr))
            })
            .boxed();

        let verb_call = tok!(just("を"))
            .ignore_then(arg_list.clone().then_ignore(de.clone()).or_not())
            .then(verb)
            .then(defn_koto.clone().or_not())
            .validate(|((args, (verb_form, callee)), koto), e, emit| {
                let form = if koto.is_some() {
                    // TODO improve this error
                    if !verb_form.intersects(ClauseForm::FINITE) {
                        emit.emit(Rich::custom(
                            e.span(),
                            "expected dictionary-form verb before koto",
                        ));
                    }
                    ClauseForm::NOMINAL | ClauseForm::KOTO
                } else {
                    verb_form
                };
                (form, args.unwrap_or_default(), callee)
            });
        let noun_call = tok!(just("の"))
            .ignore_then(arg_list.clone().then_ignore(tok!(just("での"))).or_not())
            .then(
                choice((noun.clone(), variable_name.clone()))
                    .map(Name::Exact)
                    .map(ExprF::Var)
                    .map_with(|expr, e| SpannedExpr::new(e.span(), expr)),
            )
            .map(|(args, callee)| (ClauseForm::NOMINAL, args.unwrap_or_default(), callee));

        // TODO BEGIN AI slop I don't understand yet
        enum ApplyPostfix<'dict, 'src> {
            Cons(SpannedExpr<'dict, 'src>),
            Call {
                broadcast: bool,
                form: ClauseForm,
                extra_args: Vec<(ClauseForm, SpannedExpr<'dict, 'src>)>,
                callee: SpannedExpr<'dict, 'src>,
            },
        }

        let call_suffix = tok!(just("の皆"))
            .ignored()
            .or_not()
            .then(choice((verb_call.clone(), noun_call.clone())))
            .boxed();

        let cons_tail = tok!(just('・'))
            .ignore_then(choice((cons_expr.clone(), prefixed_arg.clone())))
            .boxed();

        let continue_to = tok!(list_to())
            .ignore_then(list_item.clone())
            .repeated()
            .at_least(1)
            .collect::<Vec<_>>();
        let continue_comma = comma
            .clone()
            .ignore_then(list_item.clone())
            .repeated()
            .at_least(1)
            .collect::<Vec<_>>()
            .then(tok!(list_to()).ignore_then(list_item.clone()).or_not())
            .map(|(mut xs, last)| {
                if let Some(x) = last {
                    xs.push(x);
                }
                xs
            });
        let list_cont: BoxedParser<'src, 'b, Vec<(ClauseForm, SpannedExpr<'dict, 'src>)>> =
            choice((continue_to, continue_comma)).boxed();

        let make_apply = |span,
                          mut args: Vec<SpannedExpr<'dict, 'src>>,
                          broadcast: bool,
                          extra_args: Vec<(ClauseForm, SpannedExpr<'dict, 'src>)>,
                          callee: SpannedExpr<'dict, 'src>| {
            let extra = extra_args.into_iter().map(|(_, e)| e).collect();
            let expr = if broadcast {
                ExprF::Map {
                    targets: args,
                    callee: Box::new(callee),
                    extra_args: extra,
                }
            } else {
                args.extend(extra);
                ExprF::Apply {
                    callee: Box::new(callee),
                    args,
                }
            };
            SpannedExpr::new(span, expr)
        };

        let apply_expr: BoxedParser<'src, 'b, (ClauseForm, SpannedExpr<'dict, 'src>)> =
            custom(move |inp| {
                let start = inp.cursor();
                let args: Vec<_> = inp
                    .parse(arg_list.clone())?
                    .into_iter()
                    .map(|(_, e)| e)
                    .collect();
                let (broadcast, (mut form, extra_args, callee)) = inp.parse(call_suffix.clone())?;
                let mut acc = make_apply(
                    inp.span_since(&start),
                    args,
                    broadcast.is_some(),
                    extra_args,
                    callee,
                );

                while form.intersects(ClauseForm::NOMINAL) {
                    let cp = inp.save();
                    if let Ok((_, rhs)) = inp.parse(cons_tail.clone()) {
                        acc = SpannedExpr::new(
                            inp.span_since(&start),
                            ExprF::Cons(Box::new(acc), Box::new(rhs)),
                        );
                        form = ClauseForm::NOMINAL;
                        continue;
                    }
                    inp.rewind(cp);

                    let cp = inp.save();
                    if let Ok(rest) = inp.parse(list_cont.clone()) {
                        let mut items = vec![acc];
                        items.extend(rest.into_iter().map(|(_, e)| e));

                        let cp_call = inp.save();
                        if let Ok((broadcast, (next_form, extra_args, callee))) =
                            inp.parse(call_suffix.clone())
                        {
                            acc = make_apply(
                                inp.span_since(&start),
                                items,
                                broadcast.is_some(),
                                extra_args,
                                callee,
                            );
                            form = next_form;
                            continue;
                        }
                        inp.rewind(cp_call);

                        acc = SpannedExpr::new(inp.span_since(&start), ExprF::List(items));
                        form = ClauseForm::NOMINAL;
                        break;
                    }
                    inp.rewind(cp);

                    let cp = inp.save();
                    if let Ok((broadcast, (next_form, extra_args, callee))) =
                        inp.parse(call_suffix.clone())
                    {
                        acc = make_apply(
                            inp.span_since(&start),
                            vec![acc],
                            broadcast.is_some(),
                            extra_args,
                            callee,
                        );
                        form = next_form;
                        continue;
                    }
                    inp.rewind(cp);

                    break;
                }

                Ok((form, acc))
            })
            .boxed();
        // END AI slop I don't understand yet

        let condition: BoxedParser<'src, 'b, (ClauseForm, SpannedExpr<'dict, 'src>)> = choice((
            compare_expr.clone(),
            has_expr.clone(),
            validate_form(apply_expr.clone(), |(c, _)| *c, ClauseForm::FINAL),
            validate_form(nullary_verb.clone(), |(c, _)| *c, ClauseForm::FINAL),
            prefixed_arg.clone(),
        ))
        .boxed();

        let true_branch_closer = copula_final.clone().then(otherwise).ignored();

        let condition_plain_if = case
            .clone()
            .ignore_then(comma.clone().or_not())
            .ignore_then(stmt_seq.clone())
            .then_ignore(true_branch_closer.clone().or_not())
            .then_ignore(comma.clone().or_not())
            .then_ignore(tok!(just("そうでない")).then(case.clone()))
            .then_ignore(comma.clone().or_not())
            .then(stmt_seq.clone())
            .then(copula_final.clone().or_not());
        let moshi_if_expr: BoxedParser<'src, 'b, _> = moshi
            .ignore_then(condition.clone())
            .then_ignore(tok!(just("なら")))
            .then_ignore(comma.clone().or_not())
            .then(stmt_seq.clone())
            .then_ignore(true_branch_closer.clone().or_not())
            .then_ignore(comma.clone().or_not())
            .then_ignore(tok!(just("そうでなければ")))
            .then_ignore(comma.clone().or_not())
            .then(stmt_seq.clone())
            .then(copula_final.clone().or_not())
            .map_with(
                |((((_, cond), (_, ift)), (false_form, iff)), copula_final), e| {
                    let form = copula_final.unwrap_or(false_form);
                    let expr = ExprF::If {
                        condition: Box::new(cond),
                        if_true: Box::new(ift),
                        if_false: Box::new(iff),
                    };
                    (form, SpannedExpr::new(e.span(), expr))
                },
            )
            .boxed();

        let condition_expr: BoxedParser<'src, 'b, _> = condition
            .clone()
            .then(choice((
                condition_plain_if.map(Some),
                condition_whether.to(None),
            )))
            .map_with(|((_, cond), if_body), e| {
                if let Some((((_, ift), (false_form, iff)), copula_final)) = if_body {
                    let form = copula_final.unwrap_or(false_form);
                    let expr = ExprF::If {
                        condition: Box::new(cond),
                        if_true: Box::new(ift),
                        if_false: Box::new(iff),
                    };
                    (form, SpannedExpr::new(e.span(), expr))
                } else {
                    (ClauseForm::NOMINAL, cond)
                }
            })
            .boxed();

        // prevent blocks from left-recursing
        let single_expr_core = choice((
            lambda.clone(),
            moshi_if_expr.clone(),
            condition_expr.clone(),
            compare_expr.clone(),
            has_expr.clone(),
            apply_expr.clone(),
            list_expr.clone(),
            range_expr.clone(),
            cons_expr.clone(),
            nullary_verb.clone(),
            arith_expr.clone(),
        ));

        let where_bind = binding_lhs
            .clone()
            .then_ignore(choice((ha.clone(), mo.clone())))
            .then_ignore(comma.clone().or_not())
            .then(single_expr_final_form.clone());

        let where_tail: BoxedParser<'src, 'b, _> = comma
            .clone()
            .or_not()
            .ignore_then(tadashi)
            .ignore_then(
                where_bind
                    .clone()
                    .then_ignore(copula_connective.clone().then_ignore(comma.clone()))
                    .repeated()
                    .collect::<Vec<_>>(),
            )
            .then(where_bind.clone())
            .then(copula_final.clone().or_not())
            .map(|((init, (last_pat, (last_form, last_rhs))), copula)| {
                let mut bindings: Vec<_> =
                    init.into_iter().map(|(pat, (_, rhs))| (pat, rhs)).collect();
                bindings.push((last_pat, last_rhs));
                let form = copula.unwrap_or(last_form);
                (form, bindings)
            })
            .boxed();

        single_expr.define(
            single_expr_core
                .then(where_tail.or_not())
                .map_with(|((body_form, body), where_clause), e| {
                    if let Some((tail_form, bindings)) = where_clause {
                        let expr = ExprF::LetRec {
                            bindings,
                            body: Box::new(body),
                        };
                        (tail_form, SpannedExpr::new(e.span(), expr))
                    } else {
                        (body_form, body)
                    }
                })
                .boxed(),
        );

        enum NonfinalStatement<'src, 'dict> {
            Bind(Pattern<'src>, SpannedExpr<'dict, 'src>),
            LetRec(Vec<(Pattern<'src>, SpannedExpr<'dict, 'src>)>),
            Action(SpannedExpr<'dict, 'src>),
        }

        let action_stmt = single_expr
            .clone()
            .then_ignore(stmt_comma.clone())
            .validate(|(found_form, expr), e, emit| {
                let expected_form = ClauseForm::TE | ClauseForm::CONNECTIVE;
                if (found_form & expected_form).is_empty() {
                    emit.emit(Rich::custom(
                        e.span(),
                        format!("expected {:?}, found {:?}", expected_form, found_form),
                    ));
                }
                NonfinalStatement::Action(expr)
            });

        let bind_ha_pair: BoxedParser<'src, 'b, (Pattern<'src>, SpannedExpr<'dict, 'src>)> =
            binding_lhs
                .clone()
                .then_ignore(choice((ha.clone(), mo.clone())))
                .then_ignore(comma.clone().or_not())
                .then(single_expr.clone())
                .then(choice((
                    defn_toiu
                        .clone()
                        .then_ignore(defn_koto.clone())
                        .then_ignore(copula_connective.clone())
                        .then_ignore(stmt_comma.clone())
                        .to(ClauseForm::FINAL),
                    copula_connective
                        .clone()
                        .then_ignore(stmt_comma.clone())
                        .to(ClauseForm::NOMINAL),
                    stmt_comma
                        .clone()
                        .to(ClauseForm::TE | ClauseForm::CONNECTIVE),
                )))
                .validate(|((pat, (found_form, rhs)), expected_form), e, emit| {
                    if (found_form & expected_form).is_empty() {
                        emit.emit(Rich::custom(
                            e.span(),
                            format!("expected {:?}, found {:?}", expected_form, found_form),
                        ));
                    }
                    (pat, rhs)
                })
                .boxed();

        let let_rec_defn = choice((noun.clone(), variable_name.clone()))
            .map(Pattern::Var)
            .then_ignore(tok!(just("とは")))
            .then_ignore(comma.clone().or_not())
            .then(
                param_list
                    .clone()
                    .then_ignore(de.clone())
                    .then_ignore(comma.clone().or_not())
                    .or_not(),
            )
            .then(stmt_seq.clone())
            .then_ignore(defn_toiu.clone())
            .then_ignore(defn_koto.clone())
            .then_ignore(copula_connective.clone())
            .then_ignore(stmt_comma.clone())
            .map_with(|((pat, params), (_, body)), e| {
                let rhs = match params {
                    Some(params) => SpannedExpr::new(
                        e.span(),
                        ExprF::Lambda {
                            params,
                            body: Box::new(body),
                        },
                    ),
                    None => body,
                };
                (pat, rhs)
            });

        let let_rec_stmt = tok!(just('●'))
            .ignore_then(choice((let_rec_defn, bind_ha_pair.clone())))
            .repeated()
            .at_least(1)
            .collect::<Vec<_>>()
            .map(NonfinalStatement::LetRec);

        let bind_ha_stmt = bind_ha_pair.map(|(pat, rhs)| NonfinalStatement::Bind(pat, rhs));

        let nonfinal_stmt = choice((let_rec_stmt, bind_ha_stmt, action_stmt));

        stmt_seq.define(nonfinal_stmt.repeated().foldr_with(
            single_expr_final_form.clone(),
            |stmt, (form, body), e| {
                let node = match stmt {
                    NonfinalStatement::Bind(pat, rhs) => ExprF::Let {
                        pattern: pat,
                        rhs: Box::new(rhs),
                        body: Box::new(body),
                    },
                    NonfinalStatement::LetRec(bindings) => ExprF::LetRec {
                        bindings,
                        body: Box::new(body),
                    },
                    NonfinalStatement::Action(first) => {
                        ExprF::Sequence(Box::new(first), Box::new(body))
                    }
                };
                (form, SpannedExpr::new(e.span(), node))
            },
        ));

        let block_expr = stmt_seq
            .clone()
            .then_ignore(defn_toiu.clone())
            .then_ignore(defn_koto.clone())
            .map(|(_, expr)| (ClauseForm::BLOCK, expr));

        expr.define(choice((block_expr, single_expr.clone())));
        expr
    };

    let defn_name = choice((
        inflected(
            dict,
            forms,
            !SurfaceFlags::VERB_CONNECTIVE,
            SurfaceFlags::FINITES,
        )
        .to_slice()
        .then_ignore(trivia.clone()),
        choice((noun.clone(), variable_name.clone()))
            .then_ignore(suru_validate_finite.clone().or_not()),
    ));

    /*
     * XとはYのことだ → alias X to Y (noun)
     * XとはYことだ → alias X to Y (verb)
     * Xとは[Y...,Z]ということだ → evaluate block [Y...,Z] and assign to X
     *   so とは is for defns
     * XはYだ → evaluate expr Y and assign to X
     * Xは[Y...,Z]ということだ → evaluate block [Y...,Z] and assign to X
     *   は is for let/ins
     */
    let defn_body = expr
        .clone()
        .then(
            tok!(just('の'))
                .ignored()
                .or_not()
                .then_ignore(defn_koto)
                .or_not(),
        )
        .validate(|((form, exp), nokoto), e, emit| {
            // TODO improve this message
            match nokoto {
                None if form.intersects(ClauseForm::BLOCK | ClauseForm::KOTO) => {}
                Some(None) if form.intersects(ClauseForm::FINITE) => {}
                Some(Some(()))
                    if form.intersects(ClauseForm::NOMINAL)
                        && !form.intersects(ClauseForm::KOTO) => {}
                _ => emit.emit(Rich::custom(e.span(), "mismatched defn ender")),
            }
            exp
        });

    let defn = defn_name
        .clone()
        .then_ignore(tok!(just("とは")))
        .then_ignore(comma.clone().or_not())
        .then(
            param_list
                .then_ignore(de.clone())
                .then_ignore(comma.clone().or_not())
                .or_not(),
        )
        .then(defn_body)
        .then_ignore(copula_final.clone())
        .then_ignore(end_of_declaration.clone())
        .map_with(|((name, params), body), e| Def {
            span: e.span(),
            name,
            params: params.unwrap_or_default(),
            body,
        });

    let val_def = binding_lhs
        .clone()
        .then_ignore(ha.clone())
        .then_ignore(comma.clone().or_not())
        .then(validate_form(
            expr.clone(),
            |(c, _)| *c,
            ClauseForm::NOMINAL | ClauseForm::BLOCK,
        ))
        .then_ignore(copula_final.clone())
        .then_ignore(end_of_declaration.clone())
        .map_with(|(pattern, (_, body)), e| ValDef {
            span: e.span(),
            pattern,
            body,
        });

    let program = trivia
        .clone()
        .ignore_then(
            choice((defn.map(TopLevel::Def), val_def.map(TopLevel::Val)))
                .repeated()
                .collect::<Vec<_>>(),
        )
        .map(|defs| Sabi { defs });

    program.boxed()
}
