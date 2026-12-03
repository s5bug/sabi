use crate::jmdict_flags::FstEntry;
use crate::jmdict_fst::{CONJUGATIONS_FST, DICTIONARY_FORMS};
use crate::parser::sabi_parser;
use chumsky::Parser;
use fst::{Automaton, IntoStreamer, Streamer};

pub mod ast;
pub mod jmdict_flags;
pub mod jmdict_fst;
pub mod parser;

fn main() -> Result<(), std::str::Utf8Error> {
    let p = sabi_parser(&*CONJUGATIONS_FST, DICTIONARY_FORMS);

    let pr = p.parse("本とは「こんにちは」を見せてくれるということです。");

    Ok(())
}
