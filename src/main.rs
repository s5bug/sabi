use crate::jmdict_fst::{CONJUGATIONS_FST, DICTIONARY_FORMS};
use chumsky::Parser;
use fst::{Automaton, IntoStreamer, Streamer};
use sabi_parser::sabi_parser;

pub mod jmdict_fst;

fn main() -> Result<(), std::str::Utf8Error> {
    let p = sabi_parser(&*CONJUGATIONS_FST, DICTIONARY_FORMS);

    // LLM-generated tests, will be removed
    let valid_cases = [
        // 1. Arithmetic precedence & left-associativity: 引く(足す(ア, 掛ける(イ, ウ)), 甲)
        (
            "arith_prec",
            "計算とは、ア、イとウで、ア足すイ掛けるウ引く甲のことだ。",
        ),
        // 2. Han-boundary guard (出力する ≠ 出 + 力する), 足する guard (不足する ≠ 不 + 足す + る), and block actions
        (
            "han_boundary",
            "出力するとは、アで、アを出力して、アを不足するということだ。",
        ),
        // 3. `空` vs compound noun `空間`, `compare_expr`, and `かどうか` nominalization
        (
            "nil_vs_noun",
            "空判別とは、アで、アが空間に等しいかどうかのことだ。",
        ),
        // 4. Plain `場合は` if-expr + right-associative `Cons` (`Cons(イ, Cons(ア, Nil))`)
        (
            "plain_if_cons",
            "比較とは、アとイで、アがイに等しい場合は、ア・空、そうでない場合は、イ・ア・空のことだ。",
        ),
        // 5. `もし...なら` if-expr with `けれども` + cons-pattern parameter
        (
            "moshi_if_pat",
            "先頭とは、ア・イで、もしアがイより多いなら、アだけれども、そうでなければ、イのことだ。",
        ),
        // 6. Broadcast `の皆` (`Map`) + 2-slot verb call
        (
            "map_broadcast",
            "変換とは、リストとフーで、リストの皆をフーで変換することだ。",
        ),
        // 7. Prefixed i-adjective (`長い`) + 2-slot noun call (`の...での`)
        (
            "adj_noun_call",
            "全長とは、リストで、長いリストの甲での計算のことだ。",
        ),
        // 8. Lambda as `する` target
        (
            "lambda_suru",
            "適用とは、アとイで、アを或ウでウ足すイすることだ。",
        ),
        // 9. `●...では` let, string interpolation + escapes, `から...まで` range, `に...がある`, single-binding `ただし`
        (
            "let_str_has",
            "挨拶とは、アで、●イは「こんにちは《ア》※行※※」で、●ウはアからイまで。ではウにアがある、ただし甲は乙であることだ。",
        ),
        // 10. Multi-binding postfix `ただし` (`where_tail`)
        (
            "multi_where",
            "座標とは、アで、ア足すイ、ただしイは甲で、甲は乙であることだ。",
        ),
        // 11. Block with cons-pattern `bind_ha`, TE + FINITE `action_stmt`s, and a `list_expr` of ranges
        (
            "block_ranges",
            "処理とは、リストで、ア・イはリストで、アを表示して、イを表示する。ア〜イ、ア以上イ未満ということだ。",
        ),
        // 12. `ListTo` guard (`アと言うこと` must not parse `アと言` as a 2-element list)
        ("list_to_guard", "確認とは、アと言うことだ。"),
        // 13. Inflected verb `defn_name` + auxiliary followup (`見てしまう`)
        ("verb_def_aux", "読むとは、アで、アを見てしまうことだ。"),
        // 14. Multi-def program with `註...。` and `※...\n` comments
        (
            "comments",
            "甲とは、乙のことだ。註これはコメントです。乙とは、丙のことだ。※行コメント\n丙とは、無のことだ。",
        ),
    ];

    for (name, contents) in valid_cases {
        let pr = p.parse(contents);
        println!("{:?}: {:?}", name, pr);
    }

    let error_cases = [
        // Soft: nominal body missing `の` before `こと`
        ("missing_no", "失敗とは、アことだ。"),
        // Soft: finite verbal body with stray `の` before `こと`
        ("extra_no", "失敗とは、アを表示するのことだ。"),
        // Soft: auxiliary followup `しまう` attached to FINITE `見る` instead of TE `見て`
        ("aux_non_te", "失敗とは、アを見るしまうことだ。"),
        // Soft: FINITE verb before `、` in block action_stmt
        (
            "finite_comma",
            "失敗とは、アを表示する、イを返すということだ。",
        ),
        // Soft: TE verb before `。` in block action_stmt
        (
            "te_period",
            "失敗とは、アを表示して。イを返すということだ。",
        ),
        // Soft: TE-form inflected verb as defn_name
        ("te_defn_name", "書いてとは、アで、アを書くことだ。"),
        // Soft: TE-form suru verb as defn_name
        ("suru_te_defn", "計算してとは、アで、アのことだ。"),
        // Hard: `場合は` cannot follow `かどうか`
        (
            "kadouka_baai",
            "失敗とは、アがイより多いかどうか場合は、ア、そうでない場合は、イのことだ。",
        ),
        // Hard: unclosed parenthesis
        ("unclosed_paren", "失敗とは、（ア足すイのことだ。"),
    ];

    for (name, contents) in error_cases {
        let pr = p.parse(contents);
        println!("{:?}: {:?}", name, pr);
    }

    Ok(())
}
