//! Native data for Steam Windows build 40464. See hooks.toml for identity.

pub const FIELD: &str = "StreetField::At";

pub const SITE: &str = "StreetField::At/cache found";

/// At +0x99 the tree lookup tests R11, the root from [RCX+8].
/// Giving it the nil sentinel in RCX makes it take the empty-tree
/// branch to +0xe4 where the sentinel falls through to the computation.
pub const SITE_AT: u64 = 0x99;
pub const MISS_AT: u64 = 0xe4;
pub const EXPECTED: [u8; 10] = [0x41, 0x80, 0x7b, 0x19, 0, 0x48, 0x89, 0xc8, 0x75, 0x41];
pub const STEAL: usize = 5;
pub const NIL: u64 = 0x19;
