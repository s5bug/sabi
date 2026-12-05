use bitflags::bitflags;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct SurfaceFlags: u64 {
        const VERB_FINITE = 1 << 0; // 書く、書きます
        const VERB_TE = 1 << 1; // 書いて
        const VERB_CONNECTIVE = 1 << 2; // 書き

        const ADJ_I_FINITE = 1 << 3; // 等しい
        const ADJ_I_TE = 1 << 4; // 等しくて
        const ADJ_I_CONNECTIVE = 1 << 5; // 等しく

        const VERBS = Self::VERB_FINITE.bits() | Self::VERB_TE.bits() | Self::VERB_CONNECTIVE.bits();
        const ADJS = Self::ADJ_I_FINITE.bits() | Self::ADJ_I_TE.bits() | Self::ADJ_I_CONNECTIVE.bits();

        const FINITES = Self::VERB_FINITE.bits() | Self::ADJ_I_FINITE.bits();
        const TES = Self::VERB_TE.bits() | Self::ADJ_I_TE.bits();
        const CONNECTIVES = Self::VERB_CONNECTIVE.bits() | Self::ADJ_I_CONNECTIVE.bits();
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FstEntry(u64);

impl FstEntry {
    pub fn from_raw(raw: u64) -> FstEntry {
        FstEntry(raw)
    }

    pub fn from(idx: usize, len: usize, flags: SurfaceFlags) -> FstEntry {
        // idx: u32
        // len: u24
        // flags: u8

        assert!(idx < (1 << 32), "idx does not fit in u32");
        let idx = idx as u64;
        assert!(len < (1 << 24), "len does not fit in u24");
        let len = len as u64;
        assert!(flags.bits() < (1 << 8), "flags does not fit in u8");
        let flags = flags.bits();

        FstEntry((idx << 32) | (len << 8) | (flags << 0))
    }

    pub fn idx(&self) -> usize {
        (self.0 >> 32) as usize
    }

    pub fn len(&self) -> usize {
        ((self.0 & 0xFFFFFF00) >> 8) as usize
    }

    pub fn flags(&self) -> SurfaceFlags {
        SurfaceFlags::from_bits_retain(self.0 & 0xFF)
    }

    pub fn dictionary_forms<'a>(&self, dictionary: &'a str) -> Vec<&'a str> {
        dictionary[self.idx()..(self.idx() + self.len())]
            .split('\0')
            .collect()
    }
}

impl From<FstEntry> for u64 {
    fn from(value: FstEntry) -> Self {
        value.0
    }
}
