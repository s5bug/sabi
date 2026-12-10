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

    サブルーチンとは、ホゲとフガで、ホゲを出力して、フガを表示すると言うことです。

    本とは、
    イ、ロをサブルーチンし、但し
    イは「こんにちは」であり、
    ロは一万二千三百四十五である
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
