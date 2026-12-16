//! The parts of a DisplayID Type VII Video Timing Data Block (extended tag 0x22) that need no
//! allocation: its tag, its layout and its preferred bit. The timing is decoded by
//! `extended_blocks::parse_t7vtdb`, in `alloc` and `std` builds.

use crate::capabilities::displayid::{type_i_vii_bit_7, type_i_vii_is_padding};
use crate::model::options::{DecodeEnv, T7vtdbBit7};

/// The extended tag of the Type VII Video Timing Data Block (DisplayID 2.1a §4.3.1's block).
pub(super) const EXT_TAG_T7VTDB: u8 = 0x22;

/// The Type VII descriptor's length before any extra bytes (DisplayID 2.1a §4.3.1).
pub(super) const T7_DESCRIPTOR_LEN: usize = 20;

/// The revision byte and the descriptor of a T7VTDB payload (`block_data` starts after the
/// extended tag byte, at the revision byte), or `None` for a payload that is not 21 + M bytes
/// long, M being bits 6:4 of the revision byte.
pub(super) fn t7vtdb_descriptor(block_data: &[u8]) -> Option<(u8, &[u8; T7_DESCRIPTOR_LEN])> {
    let revision = *block_data.first()?;
    let extra = usize::from((revision >> 4) & 0x07);
    if block_data.len() != 1 + T7_DESCRIPTOR_LEN + extra {
        return None;
    }
    let descriptor = block_data[1..=T7_DESCRIPTOR_LEN]
        .try_into()
        .expect("slice length checked above");
    Some((revision, descriptor))
}

/// Whether the T7VTDB payload `block_data` marks its timing preferred: under
/// [`T7vtdbBit7::Preferred`], the payload has the length [`t7vtdb_descriptor`] requires, the
/// descriptor is not padding (a zero pixel clock) and its byte 3 bit 7 is set. It does not
/// depend on the descriptor decoding to a mode: a timing the decoder rejects is still the one
/// the sink marked, as in a DisplayID section.
pub(super) fn t7vtdb_is_preferred(block_data: &[u8], env: DecodeEnv) -> bool {
    env.options.t7vtdb_bit_7 == T7vtdbBit7::Preferred
        && t7vtdb_descriptor(block_data)
            .is_some_and(|(_, d)| !type_i_vii_is_padding(d) && type_i_vii_bit_7(d))
}
