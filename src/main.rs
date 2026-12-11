use crate::jmdict_fst::{CONJUGATIONS_FST, DICTIONARY_FORMS};
use ariadne::{Color, Config, IndexType, Label, Report, ReportKind, Source};
use chumsky::error::Rich;
use chumsky::{ParseResult, Parser};
use fst::{Automaton, IntoStreamer, Streamer};
use sabi_parser::ast::Sabi;
use sabi_parser::sabi_parser;
use std::process::ExitCode;

pub mod interpreter;
pub mod jmdict_fst;

fn main() -> ExitCode {
    let p = sabi_parser(&*CONJUGATIONS_FST, DICTIONARY_FORMS);

    let src = r#"

    指標とは、アとイで、
      アタマ・シッポはアであり、
      もしイが零に等しいなら、
        アタマ、
      そうでなければ、
        シッポをイ引く一で指標する
    と言うことです。

    探索とは、アとイで、
      ●サブルーチンとはウ、エで、
        もしウが空に等しいなら、負一、
        そうでなければ、
          アタマ・シッポはウで、
          もしアタマがイに等しいなら、エ、
          そうでなければ、シッポをエ足す一でサブルーチンする
      と言うことで、
      アを零でサブルーチンする
    と言うことです。

    逆とは、アで、
      ●サブルーチンとはイリ、デで、
        もしイリが空に等しいなら、デ、
        そうでなければ、
          アタマ・シッポはイリで、
          シッポ、アタマ・デをサブルーチンする
      と言うことで、
      ア、空をサブルーチンする
    と言うことです。

    算用数字解析とは、ナンバーで、
      ディジットは或るキャラで「0123456789」をキャラで探索すると言うことで、
      ●サブルーチンとはリスト、アで、
        もしリストが空に等しいなら、ア、
        そうでなければ、
          アタマ・シッポはリストで、
          カズはアタマをディジットして、
          シッポ、十掛けるア足すカズをサブルーチンする
      と言うことで、
      ナンバー、零をサブルーチンする
    と言うことです。

    算用数字総合とは、ナンバーで、
      ディジットは或るキャラで「0123456789」をキャラで指標すると言うことで、
      ●サブルーチンとはナンバー、アで、
        もしナンバーが零に等しいなら、ア、
        そうでなければ、
          イはナンバー割る十で、
          ロはイ掛ける十で、
          ハはナンバー引くロで、
          キャラはハをディジットして、
          イ、キャラ・アをサブルーチンする
      と言うことで、
      もしナンバーが零に等しいなら、「0」、
      そうでなければ、ナンバー、空をサブルーチンする
    と言うことです。

    本とは、
    イは一兆二千で、
    ロはイを算用数字総合して、
    ロを表示する
    と言うことです。

    "#;

    let pr = p.parse(src);

    if let Some(out) = pr.output()
        && pr.errors().len() == 0
    {
        interpreter::run(out).expect("runs to completion");

        ExitCode::SUCCESS
    } else {
        for err in pr.errors() {
            let span = err.span().into_range();

            Report::build(ReportKind::Error, ("src", span.clone()))
                .with_config(Config::default().with_index_type(IndexType::Byte))
                .with_message(err.to_string())
                .with_label(
                    Label::new(("src", span))
                        .with_message(err.reason().to_string())
                        .with_color(Color::Red),
                )
                .with_labels(err.contexts().map(|(label, span)| {
                    Label::new(("src", span.into_range()))
                        .with_message(format!("while parsing this {label}"))
                        .with_color(Color::Yellow)
                }))
                .finish()
                .eprint(("src", Source::from(src)))
                .unwrap();
        }

        ExitCode::FAILURE
    }
}
