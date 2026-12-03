use std::sync::LazyLock;

static FST_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/jmdict.fst"));

pub static CONJUGATIONS_FST: LazyLock<fst::Map<&'static [u8]>> =
    LazyLock::new(|| fst::Map::new(FST_BYTES).expect("fst bytes form a valid fst::Map"));

pub const DICTIONARY_FORMS: &str = include_str!(concat!(env!("OUT_DIR"), "/jmdict.bin"));
