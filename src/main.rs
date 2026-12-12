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

fn main() -> std::io::Result<ExitCode> {
    let args: Vec<_> = std::env::args().collect();
    let file_name = &args[1];
    let file_contents = std::fs::read_to_string(file_name)?;

    let p = sabi_parser(&*CONJUGATIONS_FST, DICTIONARY_FORMS);
    let pr = p.parse(file_contents.as_str());

    if let Some(out) = pr.output()
        && pr.errors().len() == 0
    {
        interpreter::run(out).expect("runs to completion");

        Ok(ExitCode::SUCCESS)
    } else {
        for err in pr.errors() {
            let span = err.span().into_range();

            Report::build(ReportKind::Error, (file_name, span.clone()))
                .with_config(Config::default().with_index_type(IndexType::Byte))
                .with_message(err.to_string())
                .with_label(
                    Label::new((file_name, span))
                        .with_message(err.reason().to_string())
                        .with_color(Color::Red),
                )
                .with_labels(err.contexts().map(|(label, span)| {
                    Label::new((file_name, span.into_range()))
                        .with_message(format!("while parsing this {label}"))
                        .with_color(Color::Yellow)
                }))
                .finish()
                .eprint((file_name, Source::from(file_contents.as_str())))?;
        }

        Ok(ExitCode::FAILURE)
    }
}
