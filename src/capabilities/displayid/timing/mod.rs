mod coded;
mod detailed;
mod short;

use super::{
    DISPLAYID_V2, TAG_CTA_VIDEO_TIMING, TAG_TYPE_I_TIMING, TAG_TYPE_II_TIMING, TAG_TYPE_III_TIMING,
    TAG_TYPE_IV_TIMING, TAG_TYPE_V_TIMING, TAG_TYPE_VI_TIMING, TAG_V2_CTA_DISPLAYID,
    TAG_V2_TYPE_IX_TIMING, TAG_V2_TYPE_VII_TIMING, TAG_V2_TYPE_VIII_TIMING, TAG_VESA_VIDEO_TIMING,
    for_each_data_block,
};
use crate::model::capabilities::{
    DisplayIdContainer, DisplayIdTiming, ModeSink, ModeSource, TimingCode, VideoMode,
};
use crate::model::diagnostics::EdidWarning;
use crate::model::options::{DecodeEnv, DisplayIdShortPreferred, DisplayIdTypeViiBit7};
use coded::{
    decode_cta_video_timing_block, decode_type_iv_block, decode_type_viii_block,
    decode_vesa_video_timing_block,
};
use detailed::{
    decode_type_i_descriptor, decode_type_ii_descriptor, decode_type_vi_descriptor,
    decode_type_vii_descriptor, type_i_bit_7_is_ycbcr420,
};
use short::{decode_type_iii_descriptor, decode_type_ix_descriptor, decode_type_v_descriptor};

pub(crate) use detailed::{
    TYPE_VII_YCC420_FIRST_REVISION, decode_type_vii_descriptor_to_mode, type_vii_bit_7,
};

/// The block revision's bits in a DisplayID data block's second byte, "Block Revision and
/// Other Data": bits 2:0 (VESA DisplayID 1.3 for Type I, its Type I 'Detailed' Timing Data
/// Block, Table 4-17 as the document's body numbers it; DisplayID 2.1a Table 4-17 for Type
/// VII, whose bit 3 is the DSC pass-through flag from revision 1). The
/// bits above belong to other fields, so a revision is compared only after masking.
const BLOCK_REVISION_MASK: u8 = 0x07;

/// The block revision in a DisplayID data block's second byte, without the other fields
/// that byte carries ([`BLOCK_REVISION_MASK`]).
pub(crate) const fn block_revision(byte: u8) -> u8 {
    byte & BLOCK_REVISION_MASK
}

/// Where the next declaration of each DisplayID timing type sits in one EDID block: the
/// `index` of its source, counted across the block's data blocks of that type (two Type I
/// blocks in one section continue the count). Every descriptor counts, whether or not it
/// decodes to a mode, so the index locates the descriptor's bytes.
#[derive(Default)]
struct Positions {
    type_i: usize,
    type_ii: usize,
    type_iii: usize,
    type_iv: usize,
    type_v: usize,
    type_vi: usize,
    type_vii: usize,
    type_viii: usize,
    type_ix: usize,
    vesa_timings: usize,
    cta_timings: usize,
}

/// The source of the declaration of `timing` at `*position` in `container` in EDID block
/// `block`, with its `code` for the coded types; advances `*position`. `None` without a
/// block number, or past position 255 (`index` is a `u8`).
pub(crate) fn displayid_source(
    block: Option<u8>,
    container: DisplayIdContainer,
    timing: DisplayIdTiming,
    position: &mut usize,
    code: Option<TimingCode>,
) -> Option<ModeSource> {
    let index = u8::try_from(*position).ok();
    *position += 1;
    Some(ModeSource::DisplayId {
        block: block?,
        container,
        timing,
        index: index?,
        code,
    })
}

/// The preferred bit of a DisplayID timing: bit 7 of the byte that holds it (below).
const PREFERRED_BIT: u8 = 0x80;
/// Type I and Type II descriptors: byte 3 bit 7, "Preferred 'Detailed' Timing" (DisplayID 1.3
/// §4.4.1, §4.4.2).
const TYPE_I_II_PREFERRED_BYTE: usize = 3;
/// Type III and Type V descriptors: byte 0 bit 7, "Preferred Timing Flag" (DisplayID 1.3
/// §4.4.3, §4.4.5).
const SHORT_PREFERRED_BYTE: usize = 0;
/// Type VI descriptors: byte 2 bit 7, above the 22-bit pixel clock (DisplayID 1.3 §4.4.6,
/// Table 4-28).
const TYPE_VI_PREFERRED_BYTE: usize = 2;
/// DisplayID 2 Type VII descriptors: byte 3 bit 7 (DisplayID 2.1a §4.3.1, Table 4-18).
const TYPE_VII_PREFERRED_BYTE: usize = 3;
/// The last Type VII block revision whose byte 3 bit 7 is "Preferred Detailed Timing"; from
/// revision 2 it is "YCC 420 Support" (DisplayID 2.1a §4.3.1, Table 4-18).
const TYPE_VII_PREFERRED_MAX_REVISION: u8 = 1;
/// The bytes of a Type I or Type VII descriptor's pixel clock: all zero is padding, which
/// the decoder skips.
const TYPE_I_VII_CLOCK_BYTES: usize = 3;

/// Whether a Type I or Type VII descriptor is padding: its pixel clock is all zero. The
/// decoder skips it, and its preferred bit is not read.
pub(crate) fn type_i_vii_is_padding(descriptor: &[u8; 20]) -> bool {
    descriptor[..TYPE_I_VII_CLOCK_BYTES] == [0; TYPE_I_VII_CLOCK_BYTES]
}
/// The mask of a Type VI descriptor's pixel clock in its byte 2 (bits 21:16 of the clock):
/// bit 6 is "aspect ratio and size present" and bit 7 the preferred bit.
const TYPE_VI_CLOCK_BYTE2_MASK: u8 = 0x3F;

/// Records `source` as preferred when `descriptor[byte]` has the preferred bit set. Nothing
/// without a source (no EDID block number).
fn record_preferred(
    sink: &mut dyn ModeSink,
    source: Option<ModeSource>,
    descriptor: &[u8],
    byte: usize,
) {
    if let Some(source) = source
        && descriptor[byte] & PREFERRED_BIT != 0
    {
        sink.push_displayid_preferred(source);
    }
}

/// [`displayid_source`] for a declaration in a DisplayID section.
fn section_source(
    block: Option<u8>,
    timing: DisplayIdTiming,
    position: &mut usize,
    code: Option<TimingCode>,
) -> Option<ModeSource> {
    displayid_source(block, DisplayIdContainer::Section, timing, position, code)
}

/// A sink that gives the mode a descriptor decoder pushes (at most one per descriptor) the
/// descriptor's source.
struct Sourced<'a> {
    sink: &'a mut dyn ModeSink,
    source: Option<ModeSource>,
}

impl ModeSink for Sourced<'_> {
    fn push_mode(&mut self, mut mode: VideoMode) {
        mode.source = self.source;
        self.sink.push_mode(mode);
    }

    fn push_displayid_preferred(&mut self, source: ModeSource) {
        self.sink.push_displayid_preferred(source);
    }

    fn push_warning(&mut self, w: EdidWarning) {
        self.sink.push_warning(w);
    }
}

/// Where [`process_data_blocks`] writes: modes and warnings, and the CTA DisplayID blocks
/// (`0x81`), which each pipeline decodes its own way. Each is decoded once, at its place
/// among the section's data blocks, so its modes and warnings come in the order found.
pub(super) trait DataBlockSink: ModeSink {
    /// Decodes the CTA-861 data block collection `collection` of a CTA DisplayID block
    /// whose block revision is `revision`, in EDID block `block`.
    fn cta_collection(
        &mut self,
        collection: &[u8],
        revision: u8,
        block: Option<u8>,
        env: DecodeEnv,
    );
}

/// Iterates DisplayID data blocks within a fragment's payload region and pushes
/// decoded modes to `sink`.
///
/// `payload` must be the data-block region: bytes `block[5..5+section_byte_count]`,
/// clamped to `block[5..127]` to exclude the checksum byte.
///
/// `version` is the DisplayID version byte from the section header: a version 2 section
/// is decoded with the DisplayID 2 tags (Type VII, VIII, IX and the CTA DisplayID block),
/// any other with the 1.x tags.
///
/// `block` is the number of the EDID block holding the fragment; each mode's source names
/// it, and without it the modes have no source.
pub(super) fn process_data_blocks<S: DataBlockSink>(
    payload: &[u8],
    version: u8,
    block: Option<u8>,
    sink: &mut S,
    env: DecodeEnv,
) {
    let is_v2 = version == DISPLAYID_V2;
    let short_preferred_read =
        env.options.displayid_short_preferred == DisplayIdShortPreferred::Read;
    let mut positions = Positions::default();
    for_each_data_block(payload, |tag, revision, block_payload| {
        if is_v2 {
            match tag {
                TAG_V2_TYPE_VII_TIMING => {
                    let revision = block_revision(revision);
                    let mut i = 0;
                    while i + 20 <= block_payload.len() {
                        let descriptor: &[u8; 20] = block_payload[i..i + 20]
                            .try_into()
                            .expect("slice length guaranteed by loop condition");
                        let source = section_source(
                            block,
                            DisplayIdTiming::TypeVII,
                            &mut positions.type_vii,
                            None,
                        );
                        let padding = type_i_vii_is_padding(descriptor);
                        // Under `AlwaysPreferred` the bit is preferred in every revision, and
                        // the decoder reads no 4:2:0 from it (revision 0).
                        let by_revision = env.options.displayid_type_vii_bit_7
                            == DisplayIdTypeViiBit7::ByRevision;
                        if (!by_revision || revision <= TYPE_VII_PREFERRED_MAX_REVISION) && !padding
                        {
                            record_preferred(sink, source, descriptor, TYPE_VII_PREFERRED_BYTE);
                        }
                        let decoded_revision = if by_revision { revision } else { 0 };
                        let sink = &mut Sourced { sink, source };
                        decode_type_vii_descriptor(descriptor, decoded_revision, sink, env);
                        i += 20;
                    }
                }
                TAG_V2_TYPE_VIII_TIMING => {
                    let position = &mut positions.type_viii;
                    decode_type_viii_block(block_payload, revision, block, position, sink);
                }
                TAG_V2_TYPE_IX_TIMING => {
                    let mut i = 0;
                    while i + 6 <= block_payload.len() {
                        let descriptor: &[u8; 6] = block_payload[i..i + 6]
                            .try_into()
                            .expect("slice length guaranteed by loop condition");
                        let source = section_source(
                            block,
                            DisplayIdTiming::TypeIX,
                            &mut positions.type_ix,
                            None,
                        );
                        decode_type_ix_descriptor(descriptor, &mut Sourced { sink, source });
                        i += 6;
                    }
                }
                TAG_V2_CTA_DISPLAYID => {
                    // CTA DisplayID Block — payload is a CTA-861 data block collection.
                    sink.cta_collection(block_payload, revision, block, env);
                }
                _ => {}
            }
            return;
        }
        if tag == TAG_TYPE_I_TIMING {
            let revision = block_revision(revision);
            let mut i = 0;
            while i + 20 <= block_payload.len() {
                let descriptor: &[u8; 20] = block_payload[i..i + 20]
                    .try_into()
                    .expect("slice length guaranteed by loop condition");
                let source =
                    section_source(block, DisplayIdTiming::TypeI, &mut positions.type_i, None);
                if !type_i_vii_is_padding(descriptor) && !type_i_bit_7_is_ycbcr420(revision, env) {
                    record_preferred(sink, source, descriptor, TYPE_I_II_PREFERRED_BYTE);
                }
                decode_type_i_descriptor(descriptor, revision, &mut Sourced { sink, source }, env);
                i += 20;
            }
        } else if tag == TAG_TYPE_II_TIMING {
            let mut i = 0;
            while i + 11 <= block_payload.len() {
                let descriptor: &[u8; 11] = block_payload[i..i + 11]
                    .try_into()
                    .expect("slice length guaranteed by loop condition");
                let source =
                    section_source(block, DisplayIdTiming::TypeII, &mut positions.type_ii, None);
                record_preferred(sink, source, descriptor, TYPE_I_II_PREFERRED_BYTE);
                decode_type_ii_descriptor(descriptor, &mut Sourced { sink, source }, env);
                i += 11;
            }
        } else if tag == TAG_TYPE_III_TIMING {
            let mut i = 0;
            while i + 3 <= block_payload.len() {
                let descriptor: &[u8; 3] = block_payload[i..i + 3]
                    .try_into()
                    .expect("slice length guaranteed by loop condition");
                let source = section_source(
                    block,
                    DisplayIdTiming::TypeIII,
                    &mut positions.type_iii,
                    None,
                );
                if short_preferred_read {
                    record_preferred(sink, source, descriptor, SHORT_PREFERRED_BYTE);
                }
                decode_type_iii_descriptor(descriptor, &mut Sourced { sink, source }, env);
                i += 3;
            }
        } else if tag == TAG_TYPE_IV_TIMING {
            // Revision byte bits 7:6 select the code space (0=DMT, 1=VIC, 2=HDMI VIC).
            let code_type = (revision >> 6) & 0x03;
            let position = &mut positions.type_iv;
            decode_type_iv_block(block_payload, code_type, block, position, sink);
        } else if tag == TAG_VESA_VIDEO_TIMING {
            let position = &mut positions.vesa_timings;
            decode_vesa_video_timing_block(block_payload, block, position, sink);
        } else if tag == TAG_CTA_VIDEO_TIMING {
            let position = &mut positions.cta_timings;
            decode_cta_video_timing_block(block_payload, block, position, sink);
        } else if tag == TAG_TYPE_V_TIMING {
            let mut i = 0;
            while i + 7 <= block_payload.len() {
                let descriptor: &[u8; 7] = block_payload[i..i + 7]
                    .try_into()
                    .expect("slice length guaranteed by loop condition");
                let source =
                    section_source(block, DisplayIdTiming::TypeV, &mut positions.type_v, None);
                if short_preferred_read {
                    record_preferred(sink, source, descriptor, SHORT_PREFERRED_BYTE);
                }
                decode_type_v_descriptor(descriptor, &mut Sourced { sink, source });
                i += 7;
            }
        } else if tag == TAG_TYPE_VI_TIMING {
            let mut i = 0;
            while i + 14 <= block_payload.len() {
                let source =
                    section_source(block, DisplayIdTiming::TypeVI, &mut positions.type_vi, None);
                let descriptor = &block_payload[i..];
                let clock = u32::from_le_bytes([
                    descriptor[0],
                    descriptor[1],
                    descriptor[TYPE_VI_PREFERRED_BYTE] & TYPE_VI_CLOCK_BYTE2_MASK,
                    0,
                ]);
                if clock != 0 {
                    record_preferred(sink, source, descriptor, TYPE_VI_PREFERRED_BYTE);
                }
                let sink = &mut Sourced { sink, source };
                let consumed = decode_type_vi_descriptor(descriptor, sink, env);
                if consumed == 0 {
                    break;
                }
                i += consumed;
            }
        }
        // Unknown block tags are silently skipped.
    });
}

#[cfg(test)]
#[cfg(any(feature = "alloc", feature = "std"))]
mod tests {
    use super::*;
    use crate::model::capabilities::{
        DisplayCapabilities, RefreshRate, StaticContext, StaticDisplayCapabilities,
    };
    use crate::model::prelude::Vec;
    // Without `std`, `vec!` is not in the prelude.
    #[cfg(feature = "alloc")]
    use alloc::vec;

    #[allow(clippy::too_many_arguments)] // mirrors the wire-format field list
    fn make_type_i_descriptor(
        pixel_clock_10khz: u32,
        h_active: u16,
        h_blank: u16,
        h_fp: u16,
        h_sw: u16,
        v_active: u16,
        v_blank: u16,
        v_fp: u16,
        v_sw: u16,
        options_byte3: u8,
    ) -> [u8; 20] {
        let mut d = [0u8; 20];
        let raw_pclk = pixel_clock_10khz - 1;
        d[0] = (raw_pclk & 0xFF) as u8;
        d[1] = ((raw_pclk >> 8) & 0xFF) as u8;
        d[2] = ((raw_pclk >> 16) & 0xFF) as u8;
        d[3] = options_byte3;
        d[4..6].copy_from_slice(&(h_active - 1).to_le_bytes());
        d[6..8].copy_from_slice(&(h_blank - 1).to_le_bytes());
        d[8..10].copy_from_slice(&(h_fp - 1).to_le_bytes());
        d[10..12].copy_from_slice(&(h_sw - 1).to_le_bytes());
        d[12..14].copy_from_slice(&(v_active - 1).to_le_bytes());
        d[14..16].copy_from_slice(&(v_blank - 1).to_le_bytes());
        d[16..18].copy_from_slice(&(v_fp - 1).to_le_bytes());
        d[18..20].copy_from_slice(&(v_sw - 1).to_le_bytes());
        d
    }

    // -----------------------------------------------------------------------
    // Dispatcher behaviour
    // -----------------------------------------------------------------------

    #[test]
    fn test_multiple_descriptors_in_block() {
        let desc1 = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00);
        let desc2 = make_type_i_descriptor(22118, 2560, 440, 80, 32, 1440, 41, 4, 5, 0x00);
        let mut payload = vec![TAG_TYPE_I_TIMING, 0x00, 40];
        payload.extend_from_slice(&desc1);
        payload.extend_from_slice(&desc2);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(&payload, 0x10, None, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes.len(), 2);
        assert!(
            caps.supported_modes
                .iter()
                .any(|m| m.width == 1920 && m.height == 1080)
        );
        assert!(
            caps.supported_modes
                .iter()
                .any(|m| m.width == 2560 && m.height == 1440)
        );
    }

    #[test]
    fn test_malformed_data_block_stops_iteration() {
        // A data block that claims a length extending past the payload boundary.
        let payload = [TAG_TYPE_I_TIMING, 0x00, 50]; // claims 50 bytes; 0 remain
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(&payload, 0x10, None, &mut caps, DecodeEnv::default());
        assert!(caps.supported_modes.is_empty());
    }

    #[test]
    fn test_eos_sentinel_stops_iteration() {
        // A valid Type I descriptor followed by an EOS sentinel; a second descriptor must not decode.
        let desc = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00);
        let desc2 = make_type_i_descriptor(22118, 2560, 440, 80, 32, 1440, 41, 4, 5, 0x00);
        let mut payload = vec![TAG_TYPE_I_TIMING, 0x00, 20];
        payload.extend_from_slice(&desc);
        payload.extend_from_slice(&[0x00, 0x00, 0x00]); // EOS sentinel
        payload.extend_from_slice(&[TAG_TYPE_I_TIMING, 0x00, 20]);
        payload.extend_from_slice(&desc2);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(&payload, 0x10, None, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes.len(), 1);
        assert_eq!(caps.supported_modes[0].width, 1920);
    }

    #[test]
    fn test_unknown_data_block_tag_skipped() {
        // An unknown data block (tag 0xFF, 10-byte payload) followed by a valid Type I block.
        let desc = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00);
        let mut payload = vec![0xFFu8, 0x00, 10];
        payload.extend_from_slice(&[0u8; 10]);
        payload.extend_from_slice(&[TAG_TYPE_I_TIMING, 0x00, 20]);
        payload.extend_from_slice(&desc);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(&payload, 0x10, None, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes.len(), 1);
        assert_eq!(caps.supported_modes[0].width, 1920);
    }

    #[test]
    fn test_partial_descriptor_ignored() {
        // A Type II block with only 10 bytes of payload — one short of a full descriptor.
        let mut payload = vec![TAG_TYPE_II_TIMING, 0x00, 10];
        payload.extend_from_slice(&[0u8; 10]);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(&payload, 0x10, None, &mut caps, DecodeEnv::default());
        assert!(caps.supported_modes.is_empty());
    }

    // -----------------------------------------------------------------------
    // Static pipeline (process_data_blocks with StaticContext)
    // -----------------------------------------------------------------------

    #[test]
    fn test_type_i_static_pipeline() {
        let d = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00);
        let mut payload = vec![TAG_TYPE_I_TIMING, 0x00, 20];
        payload.extend_from_slice(&d);
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, 0x10, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_type_ii_static_pipeline() {
        // ha_raw=239→h=1920, va_raw=1079→v=1080, pixel_clock raw=14849→actual=14850×10kHz
        // byte 9 = 0x2C → v_blank=45, v_total=1125 → 148_500_000 / (2200 × 1125) = 60 Hz exact.
        let pixel_clock_10khz: u32 = 14849;
        let ha_raw: u16 = 239;
        let hb_raw: u8 = 34;
        let hfp_raw: u8 = 10;
        let hsw_raw: u8 = 5;
        let va_raw: u16 = 1079;
        let mut payload = vec![TAG_TYPE_II_TIMING, 0x00, 11];
        let mut d = [0u8; 11];
        d[0] = pixel_clock_10khz as u8;
        d[1] = (pixel_clock_10khz >> 8) as u8;
        d[3] = 0x0C; // H+, V+ sync
        d[4] = (ha_raw & 0xFF) as u8;
        d[5] = (((ha_raw >> 8) & 0x01) as u8) | ((hb_raw & 0x7F) << 1);
        d[6] = ((hfp_raw & 0x0F) << 4) | (hsw_raw & 0x0F);
        d[7] = (va_raw & 0xFF) as u8;
        d[8] = ((va_raw >> 8) & 0x0F) as u8;
        d[9] = 0x2C;
        payload.extend_from_slice(&d);
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, 0x10, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_type_iii_static_pipeline() {
        // 1920×1080@60: aspect=16:9(0x04), h_raw=239→h=1920, refresh_raw=59→60 Hz
        let byte0 = 0x04u8; // aspect 16:9
        let payload = vec![TAG_TYPE_III_TIMING, 0x00, 3, byte0, 239, 59];
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, 0x10, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_type_iv_static_pipeline() {
        // DMT 0x09 = 800×600@60 Hz; code_type=0 (DMT) → revision bits 7:6 = 0b00
        let payload = vec![TAG_TYPE_IV_TIMING, 0x00, 1, 0x09];
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, 0x10, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 800);
        assert_eq!(mode.height, 600);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_vesa_timing_static_pipeline() {
        // Byte 1 bit 0 = DMT 0x09 = 800×600@60 Hz.
        let payload = vec![TAG_VESA_VIDEO_TIMING, 0x00, 2, 0x00, 0x01];
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, 0x10, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 800);
        assert_eq!(mode.height, 600);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_cta_timing_static_pipeline() {
        // Byte 0 bit 0 = VIC 1 = 640×480@60 Hz.
        let payload = vec![TAG_CTA_VIDEO_TIMING, 0x00, 1, 0x01];
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, 0x10, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        assert_eq!(caps.supported_modes[0].as_ref().unwrap().width, 640);
    }

    #[test]
    fn test_type_v_static_pipeline() {
        // 1920×1080@60 Hz. H/V active fields use the wire encoding `value − 1`:
        // 1920 → raw 1919, 1080 → raw 1079. refresh_raw = 59 → decoded 60 Hz.
        let mut payload = vec![TAG_TYPE_V_TIMING, 0x00, 7];
        payload.extend_from_slice(&[0x00]); // options
        payload.extend_from_slice(&(1920u16 - 1).to_le_bytes()); // h_active raw
        payload.extend_from_slice(&(1080u16 - 1).to_le_bytes()); // v_active raw
        payload.push(59); // refresh_raw
        payload.push(0x00); // reserved
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, 0x10, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    fn make_type_vii_descriptor_1080p60() -> [u8; 20] {
        // 1920×1080@60: pc=148_500 kHz, h_total=2200, v_total=1125 → exact 60 Hz.
        // Type VII wire encoding stores every multi-byte field as `value − 1`.
        let mut d = [0u8; 20];
        let raw_pc: u32 = 148_500 - 1;
        d[0] = (raw_pc & 0xFF) as u8;
        d[1] = ((raw_pc >> 8) & 0xFF) as u8;
        d[2] = ((raw_pc >> 16) & 0xFF) as u8;
        d[3] = 0x00;
        d[4..6].copy_from_slice(&(1920u16 - 1).to_le_bytes());
        d[6..8].copy_from_slice(&(280u16 - 1).to_le_bytes());
        d[8..10].copy_from_slice(&(88u16 - 1).to_le_bytes());
        d[10..12].copy_from_slice(&(44u16 - 1).to_le_bytes());
        d[12..14].copy_from_slice(&(1080u16 - 1).to_le_bytes());
        d[14..16].copy_from_slice(&(45u16 - 1).to_le_bytes());
        d[16..18].copy_from_slice(&(4u16 - 1).to_le_bytes());
        d[18..20].copy_from_slice(&(5u16 - 1).to_le_bytes());
        d
    }

    #[test]
    fn test_type_vii_v2_dispatch() {
        let descriptor = make_type_vii_descriptor_1080p60();
        let mut payload = vec![TAG_V2_TYPE_VII_TIMING, 0x00, 20];
        payload.extend_from_slice(&descriptor);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            None,
            &mut caps,
            DecodeEnv::default(),
        );
        assert_eq!(caps.supported_modes.len(), 1);
        let mode = &caps.supported_modes[0];
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_type_vii_v2_block_with_two_descriptors() {
        let desc_1080p60 = make_type_vii_descriptor_1080p60();
        // Second descriptor: 1280×720@60, pc=74_250 kHz, h_total=1650, v_total=750.
        // All multi-byte fields stored as `value − 1`.
        let mut desc_720p60 = [0u8; 20];
        let raw_pc: u32 = 74_250 - 1;
        desc_720p60[0] = (raw_pc & 0xFF) as u8;
        desc_720p60[1] = ((raw_pc >> 8) & 0xFF) as u8;
        desc_720p60[2] = ((raw_pc >> 16) & 0xFF) as u8;
        desc_720p60[4..6].copy_from_slice(&(1280u16 - 1).to_le_bytes());
        desc_720p60[6..8].copy_from_slice(&(370u16 - 1).to_le_bytes());
        desc_720p60[12..14].copy_from_slice(&(720u16 - 1).to_le_bytes());
        desc_720p60[14..16].copy_from_slice(&(30u16 - 1).to_le_bytes());
        let mut payload = vec![TAG_V2_TYPE_VII_TIMING, 0x00, 40];
        payload.extend_from_slice(&desc_1080p60);
        payload.extend_from_slice(&desc_720p60);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            None,
            &mut caps,
            DecodeEnv::default(),
        );
        assert_eq!(caps.supported_modes.len(), 2);
        assert!(
            caps.supported_modes
                .iter()
                .any(|m| m.width == 1920 && m.height == 1080)
        );
        assert!(
            caps.supported_modes
                .iter()
                .any(|m| m.width == 1280 && m.height == 720)
        );
    }

    #[test]
    fn test_type_vii_not_decoded_on_v1_section() {
        // Same payload, V1 version byte → tag 0x22 isn't in the V1 dispatch arm and is dropped.
        let descriptor = make_type_vii_descriptor_1080p60();
        let mut payload = vec![TAG_V2_TYPE_VII_TIMING, 0x00, 20];
        payload.extend_from_slice(&descriptor);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(&payload, 0x10, None, &mut caps, DecodeEnv::default());
        assert!(caps.supported_modes.is_empty());
    }

    #[test]
    fn test_v2_section_does_not_decode_v1_timing() {
        // Type I block tag with version 0x20 → V2 dispatch ignores V1 tags.
        let desc = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00);
        let mut payload = vec![TAG_TYPE_I_TIMING, 0x00, 20];
        payload.extend_from_slice(&desc);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            None,
            &mut caps,
            DecodeEnv::default(),
        );
        assert!(caps.supported_modes.is_empty());
    }

    #[test]
    fn test_type_viii_v2_dispatch_dmt() {
        // revision: code_type=DMT(0), TCS=0; payload [0x52] → 1920×1080@60.
        let payload = vec![TAG_V2_TYPE_VIII_TIMING, 0x00, 1, 0x52];
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            None,
            &mut caps,
            DecodeEnv::default(),
        );
        assert_eq!(caps.supported_modes.len(), 1);
        assert_eq!(caps.supported_modes[0].width, 1920);
        assert_eq!(caps.supported_modes[0].height, 1080);
    }

    #[test]
    fn test_type_viii_v2_dispatch_two_byte_dmt() {
        // revision: code_type=DMT(0), TCS=1 (bit 3); payload [0x52, 0x00].
        let payload = vec![TAG_V2_TYPE_VIII_TIMING, 0x08, 2, 0x52, 0x00];
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            None,
            &mut caps,
            DecodeEnv::default(),
        );
        assert_eq!(caps.supported_modes.len(), 1);
        assert_eq!(caps.supported_modes[0].width, 1920);
    }

    #[test]
    fn test_type_viii_not_decoded_on_v1_section() {
        let payload = vec![TAG_V2_TYPE_VIII_TIMING, 0x00, 1, 0x52];
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(&payload, 0x10, None, &mut caps, DecodeEnv::default());
        assert!(caps.supported_modes.is_empty());
    }

    #[test]
    fn test_type_viii_v2_static_pipeline() {
        let payload = vec![TAG_V2_TYPE_VIII_TIMING, 0x40, 1, 0x01]; // VIC 1 = 640×480@60
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, DISPLAYID_V2, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 640);
        assert_eq!(mode.height, 480);
    }

    #[test]
    fn test_type_ix_v2_dispatch() {
        // 1920×1080@60: refresh_raw = 59 → 60 Hz.
        let mut payload = vec![TAG_V2_TYPE_IX_TIMING, 0x00, 6];
        let mut d = [0u8; 6];
        // Type IX wire encoding stores h_active and v_active as `value − 1`.
        d[1..3].copy_from_slice(&(1920u16 - 1).to_le_bytes());
        d[3..5].copy_from_slice(&(1080u16 - 1).to_le_bytes());
        d[5] = 59;
        payload.extend_from_slice(&d);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            None,
            &mut caps,
            DecodeEnv::default(),
        );
        assert_eq!(caps.supported_modes.len(), 1);
        let mode = &caps.supported_modes[0];
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_type_ix_not_decoded_on_v1_section() {
        let mut payload = vec![TAG_V2_TYPE_IX_TIMING, 0x00, 6];
        let mut d = [0u8; 6];
        // Type IX wire encoding stores h_active and v_active as `value − 1`.
        d[1..3].copy_from_slice(&(1920u16 - 1).to_le_bytes());
        d[3..5].copy_from_slice(&(1080u16 - 1).to_le_bytes());
        d[5] = 59;
        payload.extend_from_slice(&d);
        let mut caps = DisplayCapabilities::default();
        process_data_blocks(&payload, 0x10, None, &mut caps, DecodeEnv::default());
        assert!(caps.supported_modes.is_empty());
    }

    #[test]
    fn test_type_ix_v2_static_pipeline() {
        let mut payload = vec![TAG_V2_TYPE_IX_TIMING, 0x00, 6];
        let mut d = [0u8; 6];
        // Type IX wire encoding stores h_active and v_active as `value − 1`.
        d[1..3].copy_from_slice(&(1920u16 - 1).to_le_bytes());
        d[3..5].copy_from_slice(&(1080u16 - 1).to_le_bytes());
        d[5] = 59;
        payload.extend_from_slice(&d);
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, DISPLAYID_V2, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_type_vii_v2_static_pipeline() {
        let descriptor = make_type_vii_descriptor_1080p60();
        let mut payload = vec![TAG_V2_TYPE_VII_TIMING, 0x00, 20];
        payload.extend_from_slice(&descriptor);
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, DISPLAYID_V2, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_type_vi_static_pipeline() {
        // 1920×1080@60 Hz: pixel clock 148_500 kHz, h_total=2200, v_total=1125
        let pc: u32 = 148_500;
        let h_word: u16 = 1920 | (1 << 15); // H sync +
        let v_word: u16 = 1080 | (1 << 15); // V sync +
        let h_blank: u16 = 280;
        let v_blank: u8 = 45;
        let mut descriptor = [0u8; 14];
        descriptor[0] = (pc & 0xFF) as u8;
        descriptor[1] = ((pc >> 8) & 0xFF) as u8;
        descriptor[2] = ((pc >> 16) & 0x3F) as u8;
        descriptor[3..5].copy_from_slice(&h_word.to_le_bytes());
        descriptor[5..7].copy_from_slice(&v_word.to_le_bytes());
        descriptor[7] = (h_blank & 0xFF) as u8;
        descriptor[9] = ((h_blank >> 8) & 0x0F) as u8;
        descriptor[11] = v_blank;
        let mut payload = vec![TAG_TYPE_VI_TIMING, 0x00, 14];
        payload.extend_from_slice(&descriptor);
        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, 0x10, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_v2_cta_displayid_static_path_emits_modes() {
        // V2 section with a 0x81 block carrying VIC 1 (640x480@60).
        // Static path should extract the mode through cea861_collection_into_sink.
        let collection: [u8; 2] = [
            (0x02 << 5) | 0x01, // CTA Video Data Block: tag=2, length=1
            1,                  // VIC 1
        ];
        let mut payload = vec![TAG_V2_CTA_DISPLAYID, 0x00, collection.len() as u8];
        payload.extend_from_slice(&collection);

        let mut caps = StaticDisplayCapabilities::<16>::default();
        let mut sink = caps.sink(&display_types::ListOrder).unwrap();
        let mut ctx = StaticContext::new(&mut sink);
        process_data_blocks(&payload, DISPLAYID_V2, None, &mut ctx, DecodeEnv::default());
        assert_eq!(caps.num_modes, 1);
        let mode = caps.supported_modes[0].as_ref().unwrap();
        assert_eq!(mode.width, 640);
        assert_eq!(mode.height, 480);
    }

    // -----------------------------------------------------------------------
    // Sources
    // -----------------------------------------------------------------------

    /// Collects every mode pushed, without merging equal ones.
    #[derive(Default)]
    struct Collect(Vec<VideoMode>);

    impl ModeSink for Collect {
        fn push_mode(&mut self, mode: VideoMode) {
            self.0.push(mode);
        }
        fn push_displayid_preferred(&mut self, _: ModeSource) {}
        fn push_warning(&mut self, _: EdidWarning) {}
    }

    impl DataBlockSink for Collect {
        fn cta_collection(&mut self, _: &[u8], _: u8, _: Option<u8>, _: DecodeEnv) {}
    }

    fn section(timing: DisplayIdTiming, block: u8, index: u8) -> Option<ModeSource> {
        Some(ModeSource::DisplayId {
            block,
            container: DisplayIdContainer::Section,
            timing,
            index,
            code: None,
        })
    }

    /// Each detailed timing is sourced by its type and its position among the EDID block's
    /// descriptors of that type, counted on across data blocks; a descriptor that decodes
    /// to no mode (a null one) still takes its position.
    #[test]
    fn detailed_timings_are_sourced_by_type_and_position() {
        let type_i_1080 = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0);
        let type_i_1440 = make_type_i_descriptor(22118, 2560, 440, 80, 32, 1440, 41, 4, 5, 0);
        // 1920×1080 @ 60 Hz, as `detailed.rs`' wire-byte tests decode them.
        let type_ii = [
            0x01, 0x3A, 0x00, 0x0C, 0xEF, 0x44, 0xA4, 0x37, 0x04, 0x2C, 0x14,
        ];
        let type_vi = [
            0x14, 0x44, 0x02, 0x80, 0x87, 0x38, 0x84, 0x18, 0x58, 0x01, 0x2C, 0x2D, 0x04, 0x05,
        ];
        let mut payload = vec![TAG_TYPE_I_TIMING, 0, 40];
        payload.extend_from_slice(&[0; 20]); // null: no mode
        payload.extend_from_slice(&type_i_1080);
        payload.extend_from_slice(&[TAG_TYPE_II_TIMING, 0, 11]);
        payload.extend_from_slice(&type_ii);
        payload.extend_from_slice(&[TAG_TYPE_I_TIMING, 0, 20]);
        payload.extend_from_slice(&type_i_1440);
        payload.extend_from_slice(&[TAG_TYPE_VI_TIMING, 0, 28]);
        payload.extend_from_slice(&[0; 14]); // null: no mode
        payload.extend_from_slice(&type_vi);

        let mut sink = Collect::default();
        process_data_blocks(&payload, 0x13, Some(2), &mut sink, DecodeEnv::default());
        let sources: Vec<_> = sink.0.iter().map(|m| m.source).collect();
        assert_eq!(
            sources,
            [
                section(DisplayIdTiming::TypeI, 2, 1),
                section(DisplayIdTiming::TypeII, 2, 0),
                section(DisplayIdTiming::TypeI, 2, 2),
                section(DisplayIdTiming::TypeVI, 2, 1),
            ]
        );
    }

    #[test]
    fn type_vii_timings_are_sourced_by_position() {
        let d = make_type_vii_descriptor_1080p60();
        let mut payload = vec![TAG_V2_TYPE_VII_TIMING, 0, 40];
        payload.extend_from_slice(&d);
        payload.extend_from_slice(&d);
        let mut sink = Collect::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            Some(1),
            &mut sink,
            DecodeEnv::default(),
        );
        let sources: Vec<_> = sink.0.iter().map(|m| m.source).collect();
        assert_eq!(
            sources,
            [
                section(DisplayIdTiming::TypeVII, 1, 0),
                section(DisplayIdTiming::TypeVII, 1, 1),
            ]
        );

        // Without a block number, no source.
        let mut sink = Collect::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            None,
            &mut sink,
            DecodeEnv::default(),
        );
        assert!(sink.0.iter().all(|m| m.source.is_none()));
    }

    /// Short timings likewise: Type III and V in a version 1 section, Type IX in a version 2
    /// one; a Type III descriptor with an undefined aspect ratio decodes to no mode and still
    /// takes its position.
    #[test]
    fn short_timings_are_sourced_by_type_and_position() {
        // 1920×1080 @ 60 Hz in each type; Type III 16:9 at 1280 wide is 1280×720.
        let type_iii_1080 = [0x04, 239, 59];
        let type_iii_undefined_aspect = [0x08, 239, 59];
        let type_iii_720 = [0x04, 159, 59];
        let type_v = [0x00, 0x7F, 0x07, 0x37, 0x04, 59, 0x00];
        let mut payload = vec![TAG_TYPE_III_TIMING, 0, 6];
        payload.extend_from_slice(&type_iii_undefined_aspect);
        payload.extend_from_slice(&type_iii_1080);
        payload.extend_from_slice(&[TAG_TYPE_V_TIMING, 0, 7]);
        payload.extend_from_slice(&type_v);
        payload.extend_from_slice(&[TAG_TYPE_III_TIMING, 0, 3]);
        payload.extend_from_slice(&type_iii_720);
        let mut sink = Collect::default();
        process_data_blocks(&payload, 0x13, Some(3), &mut sink, DecodeEnv::default());
        let sources: Vec<_> = sink.0.iter().map(|m| m.source).collect();
        assert_eq!(
            sources,
            [
                section(DisplayIdTiming::TypeIII, 3, 1),
                section(DisplayIdTiming::TypeV, 3, 0),
                section(DisplayIdTiming::TypeIII, 3, 2),
            ]
        );

        let type_ix = [0x00, 0x7F, 0x07, 0x37, 0x04, 59];
        let mut payload = vec![TAG_V2_TYPE_IX_TIMING, 0, 12];
        payload.extend_from_slice(&type_ix);
        payload.extend_from_slice(&type_ix);
        let mut sink = Collect::default();
        process_data_blocks(
            &payload,
            DISPLAYID_V2,
            Some(1),
            &mut sink,
            DecodeEnv::default(),
        );
        let sources: Vec<_> = sink.0.iter().map(|m| m.source).collect();
        assert_eq!(
            sources,
            [
                section(DisplayIdTiming::TypeIX, 1, 0),
                section(DisplayIdTiming::TypeIX, 1, 1),
            ]
        );
    }

    /// Coded timings count per type across data blocks too: the second Type IV block goes
    /// on from the first, and the VESA bitmap between them counts its own bits.
    #[test]
    fn coded_timings_are_counted_per_type_across_data_blocks() {
        let dmt = |id| Some(TimingCode::Dmt(crate::model::capabilities::DmtId::new(id)));
        let coded = |timing, index, id| {
            Some(ModeSource::DisplayId {
                block: 2,
                container: DisplayIdContainer::Section,
                timing,
                index,
                code: dmt(id),
            })
        };
        // Type IV (DMT codes): 0x52; VESA bitmap: bit 3, DMT 4; Type IV: 0x23.
        let payload = [
            TAG_TYPE_IV_TIMING,
            0,
            1,
            0x52, //
            TAG_VESA_VIDEO_TIMING,
            0,
            1,
            0x08, //
            TAG_TYPE_IV_TIMING,
            0,
            1,
            0x23,
        ];
        let mut sink = Collect::default();
        process_data_blocks(&payload, 0x13, Some(2), &mut sink, DecodeEnv::default());
        let sources: Vec<_> = sink.0.iter().map(|m| m.source).collect();
        assert_eq!(
            sources,
            [
                coded(DisplayIdTiming::TypeIV, 0, 0x52),
                coded(DisplayIdTiming::VesaTimings, 3, 4),
                coded(DisplayIdTiming::TypeIV, 1, 0x23),
            ]
        );
    }

    #[test]
    fn a_section_source_past_position_255_is_none() {
        let mut position = 255;
        let source = section_source(Some(1), DisplayIdTiming::TypeI, &mut position, None);
        assert_eq!(source, section(DisplayIdTiming::TypeI, 1, 255));
        assert_eq!(
            section_source(Some(1), DisplayIdTiming::TypeI, &mut position, None),
            None
        );
        assert_eq!(position, 257);
    }
}
