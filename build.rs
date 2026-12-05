#[path = "sabi-parser/src/jmdict_flags.rs"]
mod jmdict_flags;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use unicode_script::{Script, UnicodeScript};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
enum Conjugation {
    Adjective,
    YoiAdjective,

    IchidanVerb,
    IchidanKureruVerb,

    GodanAruVerb,
    GodanBuVerb,
    GodanGuVerb,
    GodanKuVerb,
    GodanIkuVerb,
    GodanMuVerb,
    GodanNuVerb,
    GodanRuVerb,
    IrregularGodanRuVerb,
    GodanSuVerb,
    GodanTsuVerb,
    GodanUVerb,
    IrregularGodanUVerb,

    KuruVerb,

    IchidanZuruVerb,
}

impl Conjugation {
    fn from(pos: jmdict::PartOfSpeech) -> Option<Conjugation> {
        match pos {
            jmdict::PartOfSpeech::NounOrVerbActingPrenominally => None,
            jmdict::PartOfSpeech::Adjective => Some(Self::Adjective),
            jmdict::PartOfSpeech::YoiAdjective => Some(Self::YoiAdjective),
            jmdict::PartOfSpeech::AdjectivalNoun => None,
            jmdict::PartOfSpeech::NoAdjective => None,
            jmdict::PartOfSpeech::PreNounAdjectival => None,
            jmdict::PartOfSpeech::TaruAdjective => None,
            jmdict::PartOfSpeech::Adverb => None,
            jmdict::PartOfSpeech::AdverbTakingToParticle => None,
            jmdict::PartOfSpeech::Auxiliary => None,
            jmdict::PartOfSpeech::AuxiliaryAdjective => None,
            jmdict::PartOfSpeech::AuxiliaryVerb => None,
            jmdict::PartOfSpeech::Conjunction => None,
            jmdict::PartOfSpeech::Copula => None,
            jmdict::PartOfSpeech::Counter => None,
            jmdict::PartOfSpeech::Expression => None,
            jmdict::PartOfSpeech::Interjection => None,
            jmdict::PartOfSpeech::CommonNoun => None,
            jmdict::PartOfSpeech::AdverbialNoun => None,
            jmdict::PartOfSpeech::ProperNoun => None,
            jmdict::PartOfSpeech::NounPrefix => None,
            jmdict::PartOfSpeech::NounSuffix => None,
            jmdict::PartOfSpeech::TemporalNoun => None,
            jmdict::PartOfSpeech::Numeric => None,
            jmdict::PartOfSpeech::Pronoun => None,
            jmdict::PartOfSpeech::Prefix => None,
            jmdict::PartOfSpeech::Particle => None,
            jmdict::PartOfSpeech::Suffix => None,
            jmdict::PartOfSpeech::Unclassified => None,
            jmdict::PartOfSpeech::UnspecifiedVerb => None,
            jmdict::PartOfSpeech::IchidanVerb => Some(Self::IchidanVerb),
            jmdict::PartOfSpeech::IchidanKureruVerb => Some(Self::IchidanKureruVerb),
            jmdict::PartOfSpeech::GodanAruVerb => Some(Self::GodanAruVerb),
            jmdict::PartOfSpeech::GodanBuVerb => Some(Self::GodanBuVerb),
            jmdict::PartOfSpeech::GodanGuVerb => Some(Self::GodanGuVerb),
            jmdict::PartOfSpeech::GodanKuVerb => Some(Self::GodanKuVerb),
            jmdict::PartOfSpeech::GodanIkuVerb => Some(Self::GodanIkuVerb),
            jmdict::PartOfSpeech::GodanMuVerb => Some(Self::GodanMuVerb),
            jmdict::PartOfSpeech::GodanNuVerb => Some(Self::GodanNuVerb),
            jmdict::PartOfSpeech::GodanRuVerb => Some(Self::GodanRuVerb),
            jmdict::PartOfSpeech::IrregularGodanRuVerb => Some(Self::IrregularGodanRuVerb),
            jmdict::PartOfSpeech::GodanSuVerb => Some(Self::GodanSuVerb),
            jmdict::PartOfSpeech::GodanTsuVerb => Some(Self::GodanTsuVerb),
            jmdict::PartOfSpeech::GodanUVerb => Some(Self::GodanUVerb),
            jmdict::PartOfSpeech::IrregularGodanUVerb => Some(Self::IrregularGodanUVerb),
            jmdict::PartOfSpeech::IntransitiveVerb => None,
            jmdict::PartOfSpeech::KuruVerb => Some(Self::KuruVerb),
            jmdict::PartOfSpeech::IrregularGodanNuVerb => None,
            jmdict::PartOfSpeech::IrregularGodanRuVerbWithPlainRiForm => None,
            jmdict::PartOfSpeech::SuruVerb => None,
            jmdict::PartOfSpeech::SuruPrecursorVerb => None,
            jmdict::PartOfSpeech::IncludedSuruVerb => None,
            jmdict::PartOfSpeech::SpecialSuruVerb => None,
            jmdict::PartOfSpeech::TransitiveVerb => None,
            jmdict::PartOfSpeech::IchidanZuruVerb => Some(Self::IchidanZuruVerb),
        }
    }

    fn handle_simple_verb(
        dictionary: &'static str,
        details: &mut ConjugatedDetails,
        u: &str,
        i: &str,
        te: &str,
    ) {
        if let Some(stem) = dictionary.strip_suffix(u) {
            details.add(
                dictionary,
                format!("{stem}{u}"),
                jmdict_flags::SurfaceFlags::VERB_FINITE,
            );
            details.add(
                dictionary,
                format!("{stem}{i}ます"),
                jmdict_flags::SurfaceFlags::VERB_FINITE,
            );

            details.add(
                dictionary,
                format!("{stem}{te}"),
                jmdict_flags::SurfaceFlags::VERB_TE,
            );
            details.add(
                dictionary,
                format!("{stem}{i}"),
                jmdict_flags::SurfaceFlags::VERB_CONNECTIVE,
            );
        }
    }

    fn forms(self, dictionary: &'static str, details: &mut ConjugatedDetails) {
        match self {
            Conjugation::Adjective => {
                if let Some(stem) = dictionary.strip_suffix("い") {
                    details.add(
                        dictionary,
                        format!("{stem}い"),
                        jmdict_flags::SurfaceFlags::ADJ_I_FINITE,
                    );
                    details.add(
                        dictionary,
                        format!("{stem}くて"),
                        jmdict_flags::SurfaceFlags::ADJ_I_TE,
                    );
                    details.add(
                        dictionary,
                        format!("{stem}く"),
                        jmdict_flags::SurfaceFlags::ADJ_I_CONNECTIVE,
                    );
                }
            }
            Conjugation::YoiAdjective => {
                if let Some(to_yoku) = dictionary.strip_suffix("いい") {
                    details.add(
                        dictionary,
                        format!("{to_yoku}いい"),
                        jmdict_flags::SurfaceFlags::ADJ_I_FINITE,
                    );
                    details.add(
                        dictionary,
                        format!("{to_yoku}よくて"),
                        jmdict_flags::SurfaceFlags::ADJ_I_TE,
                    );
                    details.add(
                        dictionary,
                        format!("{to_yoku}よく"),
                        jmdict_flags::SurfaceFlags::ADJ_I_CONNECTIVE,
                    );
                } else if let Some(stem) = dictionary.strip_suffix("い") {
                    // we see this when we see 良い or よい instead of いい
                    details.add(
                        dictionary,
                        format!("{stem}い"),
                        jmdict_flags::SurfaceFlags::ADJ_I_FINITE,
                    );
                    details.add(
                        dictionary,
                        format!("{stem}くて"),
                        jmdict_flags::SurfaceFlags::ADJ_I_TE,
                    );
                    details.add(
                        dictionary,
                        format!("{stem}く"),
                        jmdict_flags::SurfaceFlags::ADJ_I_CONNECTIVE,
                    );
                }
            }
            Conjugation::IchidanVerb => {
                Self::handle_simple_verb(dictionary, details, "る", "", "て")
            }
            Conjugation::IchidanKureruVerb => {
                Self::handle_simple_verb(dictionary, details, "る", "", "て")
            }
            Conjugation::GodanAruVerb => {
                Self::handle_simple_verb(dictionary, details, "る", "い", "って")
            }
            Conjugation::GodanBuVerb => {
                Self::handle_simple_verb(dictionary, details, "ぶ", "び", "んで")
            }
            Conjugation::GodanGuVerb => {
                Self::handle_simple_verb(dictionary, details, "ぐ", "ぎ", "いで")
            }
            Conjugation::GodanKuVerb => {
                Self::handle_simple_verb(dictionary, details, "く", "き", "いて")
            }
            Conjugation::GodanIkuVerb => {
                Self::handle_simple_verb(dictionary, details, "く", "き", "って")
            }
            Conjugation::GodanMuVerb => {
                Self::handle_simple_verb(dictionary, details, "む", "み", "んで")
            }
            Conjugation::GodanNuVerb => {
                Self::handle_simple_verb(dictionary, details, "ぬ", "に", "んで")
            }
            Conjugation::GodanRuVerb => {
                Self::handle_simple_verb(dictionary, details, "る", "り", "って")
            }
            Conjugation::IrregularGodanRuVerb => {
                Self::handle_simple_verb(dictionary, details, "る", "り", "って")
            }
            Conjugation::GodanSuVerb => {
                Self::handle_simple_verb(dictionary, details, "す", "し", "して")
            }
            Conjugation::GodanTsuVerb => {
                Self::handle_simple_verb(dictionary, details, "つ", "ち", "って")
            }
            Conjugation::GodanUVerb => {
                Self::handle_simple_verb(dictionary, details, "う", "い", "って")
            }
            Conjugation::IrregularGodanUVerb => {
                Self::handle_simple_verb(dictionary, details, "う", "い", "うて")
            }
            Conjugation::KuruVerb => {
                if let Some(stem) = dictionary.strip_suffix("くる") {
                    details.add(
                        dictionary,
                        format!("{stem}くる"),
                        jmdict_flags::SurfaceFlags::VERB_FINITE,
                    );
                    details.add(
                        dictionary,
                        format!("{stem}きます"),
                        jmdict_flags::SurfaceFlags::VERB_FINITE,
                    );

                    details.add(
                        dictionary,
                        format!("{stem}きて"),
                        jmdict_flags::SurfaceFlags::VERB_TE,
                    );
                    details.add(
                        dictionary,
                        format!("{stem}き"),
                        jmdict_flags::SurfaceFlags::VERB_CONNECTIVE,
                    );
                } else {
                    Self::handle_simple_verb(dictionary, details, "る", "", "て")
                }
            }
            Conjugation::IchidanZuruVerb => {
                Self::handle_simple_verb(dictionary, details, "ずる", "じ", "じて")
            }
        }
    }
}

struct StrByLen<'a>(&'a str);
impl<'a> PartialEq for StrByLen<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl<'a> Eq for StrByLen<'a> {}
impl<'a> PartialOrd for StrByLen<'a> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<'a> Ord for StrByLen<'a> {
    fn cmp(&self, other: &Self) -> Ordering {
        // reverse() gives us longest-first!
        self.0
            .len()
            .cmp(&other.0.len())
            .reverse()
            .then_with(|| self.0.cmp(&other.0))
    }
}

#[derive(Default)]
struct ConjugatedDetails {
    conj_to_dict_map: BTreeMap<String, (jmdict_flags::SurfaceFlags, BTreeSet<&'static str>)>,
}

impl ConjugatedDetails {
    fn add(
        &mut self,
        dictionary: &'static str,
        conjugation: String,
        flags: jmdict_flags::SurfaceFlags,
    ) {
        let (ent_flags, ent_dictionaries) = self
            .conj_to_dict_map
            .entry(conjugation)
            .or_insert_with(|| (jmdict_flags::SurfaceFlags::empty(), BTreeSet::new()));
        *ent_flags |= flags;
        _ = ent_dictionaries.insert(dictionary);
    }

    fn into_buff_dict(self) -> (String, BTreeMap<String, jmdict_flags::FstEntry>) {
        // each entry in the large string buffer is a null-separated list of strings
        // here we grab each (conjugation, flags, entry) to then sort by entry.len()
        // then we can "deduplicate" by i.e. making 行う point to [行く, 行う, 行る]
        let rows = self
            .conj_to_dict_map
            .into_iter()
            .map(|(conjugation, (flags, dicts))| {
                let entry = dicts.into_iter().collect::<Vec<_>>().join("\0");
                (conjugation, flags, entry)
            })
            .collect::<Vec<_>>();

        // longest entries first
        let unique_entries_by_len: Vec<&str> = rows
            .iter()
            .map(|(_, _, entry)| StrByLen(entry))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|bl| bl.0)
            .collect();

        let mut buf = String::new();
        // since we sort longest→shortest and we have no suffix-prefix overlap,
        // shorter (later) entries will exist in our substring cache
        let mut substr_indices = HashMap::new();

        // reused buffer
        let mut current_substr_byte_offsets = Vec::new();

        for entry in unique_entries_by_len {
            if substr_indices.contains_key(entry) {
                // if the current entry already exists as a substring,
                // - we don't need to add it to the buffer, meaning
                // - we don't need to add it to the index map
                continue;
            }

            // otherwise, we're adding to the end of the buffer
            let base = buf.len();
            buf.push_str(entry);

            current_substr_byte_offsets.clear();
            current_substr_byte_offsets
                .extend(entry.char_indices().map(|(byte_offset, _)| byte_offset));
            current_substr_byte_offsets.push(entry.len());

            // for every starting character...
            for (i, &start) in current_substr_byte_offsets.iter().enumerate() {
                // iterate over the length-1 substring, length-2 substring, etc
                for &end in &current_substr_byte_offsets[(i + 1)..] {
                    // if the substring is already in the map, do nothing
                    // otherwise, put it in the map pointing to the byte offset in `buf`
                    substr_indices
                        .entry(&entry[start..end])
                        .or_insert(base + start);
                }
            }
        }

        // now we can use our efficient substring map (guaranteed to have all our entries)
        let mut new_dict_map = BTreeMap::new();
        for (conjugated, flags, entry) in &rows {
            let idx = substr_indices[entry.as_str()];
            let fst_ent = jmdict_flags::FstEntry::from(idx, entry.len(), *flags);

            let prev = new_dict_map.insert(conjugated.clone(), fst_ent);
            assert!(prev.is_none(), "duplicate conjugation {conjugated}");
        }

        (buf, new_dict_map)
    }
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/jmdict_flags.rs");

    let mut details = ConjugatedDetails::default();

    for entry in jmdict::entries() {
        for sense in entry.senses() {
            let pos = sense.parts_of_speech();

            let pos: Option<Vec<_>> = pos
                .filter_map(|pos| {
                    if pos == jmdict::PartOfSpeech::Expression {
                        // if we have an expression, don't check the conjugations at all
                        Some(None)
                    } else {
                        // if we have a conjugation, keep it in the vec
                        Conjugation::from(pos).map(Some)
                    }
                })
                .collect();

            let Some(pos) = pos else { continue };
            if pos.is_empty() {
                continue;
            };

            let all: Vec<_> = entry
                .kanji_elements()
                .filter_map(|ke| {
                    let starts_with_han = ke
                        .text
                        .chars()
                        .next()
                        .is_some_and(|c| c.script() == Script::Han);
                    let is_grammatical = !ke.infos().any(|ki| {
                        matches!(
                            ki,
                            jmdict::KanjiInfo::IrregularKanaUsage
                                | jmdict::KanjiInfo::IrregularKanjiUsage
                                | jmdict::KanjiInfo::IrregularOkuriganaUsage
                        )
                    });
                    if starts_with_han && is_grammatical {
                        Some(ke.text)
                    } else {
                        None
                    }
                })
                .collect();

            let mut raw_applicable = sense.applicable_kanji_elements().peekable();
            let targets: Vec<_> = if raw_applicable.peek().is_none() {
                all
            } else {
                raw_applicable.filter(|t| all.contains(t)).collect()
            };

            for kan in targets {
                for conj in &pos {
                    conj.forms(kan, &mut details);
                }
            }
        }
    }

    let (strbuf, map) = details.into_buff_dict();

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let dest_fst = Path::new(&out_dir).join("jmdict.fst");
    let writer_fst = BufWriter::new(File::create(dest_fst).unwrap());

    let mut map_builder = fst::MapBuilder::new(writer_fst).unwrap();
    for (kan, ent) in map {
        map_builder.insert(kan, ent.into()).unwrap();
    }
    map_builder.finish().unwrap();

    let dest_bin = Path::new(&out_dir).join("jmdict.bin");
    std::fs::write(dest_bin, strbuf).unwrap();
}
