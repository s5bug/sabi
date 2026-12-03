use crate::ast::{ExprF, Sabi, SpannedExpr, StrPart};
use crate::jmdict_flags::{FstEntry, SurfaceFlags};
use chumsky::prelude::*;
use std::borrow::Cow;
use unicode_script::{Script, UnicodeScript};

const NUMBER_KANJI: &str = concat!(
    "零〇", // 0
    // TODO support multi-character 10^-13 and below
    "漠",         // 10^-12
    "渺",         // 10^-11
    "埃",         // 10^-10
    "塵",         // 10^-9
    "沙",         // 10^-8
    "繊",         // 10^-7
    "微",         // 10^-6
    "忽",         // 10^-5
    "糸",         // 10^-4
    "毛",         // 10^-3
    "厘",         // 10^-2
    "分",         // 10^-1
    "割",         // flagged in validation: Sabi doesn't support wari-based measurements, use ichibu
    "一壱弌壹",   // 1
    "二弐弍貳貮", // 2
    "三参參弎",   // 3
    "四肆",       // 4
    "五伍",       // 5
    "六陸",       // 6
    "七漆柒",     // 7
    "八捌",       // 8
    "九玖",       // 9
    "十拾什",     // 10
    "廿卄",       // 20
    "卅丗",       // 30
    "卌",         // 40
    "百陌佰",     // 10^2
    "千阡仟",     // 10^3
    "万萬",       // 10^4
    "億",         // 10^8
    "兆",         // 10^12
    "京",         // 10^16
    "垓",         // 10^20
    "𥝱秭",       // 10^24
    "穣",         // 10^28
    "溝",         // 10^32
    "澗",         // 10^36
    "正",         // 10^40
    "載",         // 10^44
    "極",         // 10^48
                  // TODO support multi-character 10^52 and up
);

fn is_valid_number_form(s: &str) -> bool {
    let digits = s.strip_prefix("負").unwrap_or(s);
    !digits.is_empty() && digits.chars().all(|c| NUMBER_KANJI.contains(c))
}

fn inflected<'dict, 'src>(
    dict: &'dict fst::Map<&'dict [u8]>,
    forms: &'dict str,
    required: SurfaceFlags,
) -> impl Parser<'src, &'src str, (SurfaceFlags, Vec<&'dict str>), extra::Err<Rich<'src, char>>> + Clone
{
    custom(move |inp| {
        let before = inp.cursor();
        let rest: &'src str = inp.slice_from(&before..);

        let fst = dict.as_fst();
        let mut node = fst.root();
        let mut out = fst::raw::Output::zero();
        // (byte_len of match, raw bits of entry)
        let mut best: Option<(usize, u64)> = None;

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
                best = Some((byte_len, raw_bits))
            }
        }

        // FIXME inp has not advanced, so we're producing 0-length spans here
        let Some((byte_len, raw_bits)) = best else {
            // TODO check this error message
            return Err(Rich::custom(
                inp.span_since(&before),
                "expected verb/adjective",
            ));
        };
        let entry = FstEntry::from_raw(raw_bits);
        if !entry.flags().intersects(required) {
            // TODO maybe `required` should be removed and instead handled @ the consumer?
            // TODO fix this error message to mention the valid conjugations?
            return Err(Rich::custom(inp.span_since(&before), "wrong conjugation"));
        }

        for _ in rest[..byte_len].chars() {
            // advance the input past what we matched
            // TODO can/should this be moved up rather than slice iterating?
            inp.next();
        }
        Ok((entry.flags(), entry.dictionary_forms(forms)))
    })
}

pub fn sabi_parser<'dict, 'src>(
    dict: &'dict fst::Map<&'dict [u8]>,
    forms: &'dict str,
) -> impl Parser<'src, &'src str, Sabi<'dict, 'src>, extra::Err<Rich<'src, char>>> {
    // begin Tokens

    let comment = (choice((just('註'), just('注')))
        .ignore_then(any().and_is(just('。').not()).repeated())
        .ignore_then(just('。')))
    .ignored();

    let end_of_declaration = just('。').ignored();

    let copula_final = choice((
        just("でございます"),
        just("で御座います"),
        just("である"),
        just("で在る"),
        just("です"),
        just("だ"),
    ))
    .ignored();
    let copula_connective = choice((just("であり"), just("で在り"), just("で"))).ignored();

    let suru_finite =
        choice((just("します"), just("為ます"), just("する"), just("為る"))).ignored();
    let suru_te = choice((just("して"), just("為て"))).ignored();
    let suru_conn = choice((
        just("し"),
        // no "為" here to allow for 行為 to be treated as a noun
    ))
    .ignored();

    // the computer does for the user
    let kureru_finite = choice((
        just("くれます"),
        just("呉れます"),
        just("くれる"),
        just("呉れる"),
    ))
    .ignored();
    let kureru_te = choice((just("くれて"), just("呉れて"))).ignored();
    let kureru_conn = choice((just("くれ"), just("呉れ"))).ignored();

    // the computer does something regrettable (failure paths, etc.)
    let shimau_finite = choice((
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
    ))
    .ignored();
    let shimau_te = choice((
        just("しまって"),
        just("仕舞って"),
        just("終って"),
        just("了って"),
        just("蔵って"),
    ))
    .ignored();
    let shimau_conn = choice((
        just("しまい"),
        just("仕舞い"),
        just("終い"),
        just("了い"),
        just("蔵い"),
    ))
    .ignored();

    let lambda_aru = choice((just("或る"), just("或"))).ignored();

    let defn_toiu = choice((just("という"), just("と言う"))).ignored();
    let defn_koto = choice((just("こと"), just("事"))).ignored();

    // todo mark these with their AST-level infix op?
    // it's possible some clever parsing could be used to rewrite into the equiv of を足す, we'll see
    let arith_verb = choice((
        // 足する is likely a part of ???足 (noun) + suru, so let the ru hang on
        just("足す").and_is(just("足する").not()),
        just("引く"),
        just("掛ける"),
        just("割る"),
    ));

    // nouns end when followed by suru / its forms (ends in kana, note we exclude bare 為 from suru_conn) or by arithmetic op
    let noun_stop_boundary = choice((suru_finite, suru_te, suru_conn, arith_verb.ignored()));

    // variables are kata (kata | number)* tachi?
    let tachi = just('達').ignored();
    let katakana_char = just('ー')
        .or(any().filter(|c: &char| c.script() == Script::Katakana))
        .ignored();
    let number_kanji = one_of(NUMBER_KANJI).ignored();

    let variable_name = katakana_char
        .ignore_then(choice((katakana_char, number_kanji)).repeated())
        .ignore_then(tachi.or_not())
        .ignored()
        .to_slice();

    // noun must be made of han
    let han_char = just('々')
        .or(any().filter(|c: &char| c.script() == Script::Han))
        .ignored();
    let han_word = han_char
        .and_is(noun_stop_boundary.not())
        .repeated()
        .at_least(1)
        .to_slice();

    // TODO fix `number` to validate and actually parse
    let number = han_word.filter(|s: &&str| is_valid_number_form(s));
    let noun = han_word.filter(|s: &&str| !is_valid_number_form(s));

    // end Tokens

    let expr = recursive::<_, SpannedExpr<'dict, 'src>, _, _, _>(|expr| {
        // strings can be written with 「」 or 『』, interpolation with 《》
        let interp_open = just('《');
        let interp_close = just('》');
        let interp = expr
            .delimited_by(interp_open, interp_close)
            .map_with(|expr, e| StrPart::Interpolation(expr));

        let escape_char = just('※');
        let escape_kome = escape_char.to("※");
        // TODO escapes for 「」『』
        let escape_newline = just('行').to("\n");
        // leaving out tab on purpose for now, but ※表 if I ever add it
        // todo make this use the proper expression parenthetical?
        let escape_unicode = just('字').ignore_then(
            number
                .map(|sl: &'src str| todo!())
                .delimited_by(just("【"), just("】")),
        );
        let escape = escape_char
            .ignore_then(choice((
                escape_kome.map(|sr: &'static str| Cow::Borrowed(sr)),
                escape_newline.map(|sr: &'static str| Cow::Borrowed(sr)),
                escape_unicode.map(|so: String| Cow::Owned(so)),
            )))
            .map(|cow| StrPart::Literal(cow));

        let mk_string = |open: char, close: char| {
            let nonempty_text_part = any()
                .and_is(choice((just(close), interp_open, escape_char)).not())
                .repeated()
                .at_least(1)
                .to_slice()
                .map(|sl: &str| StrPart::Literal(Cow::Borrowed(sl)));
            choice((interp, escape, nonempty_text_part))
                .repeated()
                .collect::<Vec<_>>()
                .delimited_by(just(open), just(close))
        };
        let string = choice((mk_string('「', '」'), mk_string('『', '』')))
            .map_with(|parts, e| SpannedExpr::new(e.span(), ExprF::Str(parts)));

        let lambda = lambda_aru
            .ignore_then(var_list)
            .then_ignore(just('で'))
            .then(expr)
            .map_with(|(params, body), e| todo!());

        // suru can target a lambda, variable name, or a noun
        let suru_suffix = choice((
            // TODO map to the form to forbid bad forms
            suru_finite,
            suru_te,
            suru_conn,
        ));
        let suru_verb = choice((lambda, variable_name, noun)).then(suru_suffix);

        // to act on something we can either choose a noun/lambda to suru it with or an already-defined verb
        let base_verb = choice((
            inflected(
                dict,
                forms,
                SurfaceFlags::VERB_FINITE | SurfaceFlags::VERB_TE | SurfaceFlags::VERB_CONNECTIVE,
            ),
            suru_verb,
        ));
        // TODO allow tekureru and teshimau

        // prevent blocks from left-recursing
        let single_expr = choice((
            lambda,
            let_expr,
            if_expr,
            compare_expr,
            apply_expr,
            arith_expr,
            list_expr,
            // prefixed_arg allows XるYでZる to be [like] Z(X(Y))
            prefixed_arg,
        ));

        choice((todo!()))
    });

    let defn_name = choice((base_verb_finite, adj_i_finite, noun))
        .ignored()
        .to_slice();

    /*
     * XとはYのことだ → alias X to Y (noun)
     * XとはYことだ → alias X to Y (verb)
     * Xとは[Y...,Z]ということだ → evaluate block [Y...,Z] and assign to X
     *   so とは is for defns
     * XはYだ → evaluate expr Y and assign to X
     * Xは[Y...,Z]ということだ → evaluate block [Y...,Z] and assign to X
     *   は is for let/ins
     */
    // TODO i don't understand how Expr is something that can be parameterized in the EBNF
    let defn_body = noun;

    let defn = defn_name
        .then_ignore(just("とは"))
        .then_ignore(just("、").or_not())
        .then(
            (var_list
                .then_ignore(just("で"))
                .then_ignore(just("、").or_not()))
            .or_not(),
        )
        .then(defn_body)
        .then_ignore(copula_final)
        .then_ignore(end_of_declaration);

    let program = defn.repeated();

    program
}
