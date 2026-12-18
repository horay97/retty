pub const MAX_PARAMS: usize = 32;
pub const MAX_SUBPARAMS: usize = 16;
pub const MAX_VALUE: u16 = 40960;
const WIDE_LIMIT: u64 = 1 << 32;

/// Numeric parameters of a CSI or DCS sequence.
///
/// Each parameter is a group: its value followed by any `:`-separated
/// subparameters. A sequence without parameters still has one group holding 0.
#[derive(Clone)]
pub struct Params {
    groups: [[u16; MAX_SUBPARAMS]; MAX_PARAMS],
    lens: [u8; MAX_PARAMS],
    count: usize,
    given: bool,
    has_subparams: bool,
    overflow: bool,
    first_wide: u64,
}

impl Params {
    pub(crate) fn new() -> Self {
        Self {
            groups: [[0; MAX_SUBPARAMS]; MAX_PARAMS],
            lens: [1; MAX_PARAMS],
            count: 1,
            given: false,
            has_subparams: false,
            overflow: false,
            first_wide: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.groups[0][0] = 0;
        self.lens[0] = 1;
        self.count = 1;
        self.given = false;
        self.has_subparams = false;
        self.overflow = false;
        self.first_wide = 0;
    }

    #[inline]
    pub(crate) fn push_digit(&mut self, digit: u8) {
        self.given = true;
        let index = self.count - 1;
        let sub = usize::from(self.lens[index]) - 1;
        let slot = &mut self.groups[index][sub];
        *slot = (u32::from(*slot) * 10 + u32::from(digit)).min(u32::from(MAX_VALUE)) as u16;
        if index == 0 && sub == 0 {
            self.first_wide = (self.first_wide * 10 + u64::from(digit)).min(WIDE_LIMIT);
        }
    }

    pub(crate) fn next_param(&mut self) {
        self.given = true;
        if self.count == MAX_PARAMS {
            self.overflow = true;
            return;
        }
        self.groups[self.count][0] = 0;
        self.lens[self.count] = 1;
        self.count += 1;
    }

    pub(crate) fn next_subparam(&mut self) {
        self.given = true;
        let index = self.count - 1;
        let len = usize::from(self.lens[index]);
        if len == MAX_SUBPARAMS {
            self.overflow = true;
            return;
        }
        self.groups[index][len] = 0;
        self.lens[index] += 1;
        self.has_subparams = true;
    }

    pub(crate) fn overflowed(&self) -> bool {
        self.overflow
    }

    /// Number of parameter groups; at least 1.
    pub fn len(&self) -> usize {
        self.count
    }

    /// True when the sequence carried no parameter bytes at all.
    pub fn is_empty(&self) -> bool {
        !self.given
    }

    pub fn has_subparams(&self) -> bool {
        self.has_subparams
    }

    /// The value of parameter `index`, or 0 when it is absent.
    pub fn get(&self, index: usize) -> u16 {
        if index < self.count { self.groups[index][0] } else { 0 }
    }

    /// The value of parameter `index`, with 0 and absence both meaning `default`.
    pub fn get_or(&self, index: usize, default: u16) -> u16 {
        match self.get(index) {
            0 => default,
            value => value,
        }
    }

    /// The first parameter without the usual saturation, capped at 2^32.
    pub fn first_wide(&self) -> u64 {
        self.first_wide
    }

    /// The group at `index`: its value followed by its subparameters.
    pub fn group(&self, index: usize) -> &[u16] {
        if index < self.count { &self.groups[index][..usize::from(self.lens[index])] } else { &[] }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &[u16]> + '_ {
        (0..self.count).map(|index| self.group(index))
    }
}

impl std::fmt::Debug for Params {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
