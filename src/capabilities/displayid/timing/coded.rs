use super::section_source;
use crate::capabilities::cea861::vic_to_mode;
use crate::model::capabilities::{
    DisplayIdTiming, DmtId, HdmiVic, ModeSink, TimingCode, Vic, VideoMode,
};
use crate::model::diagnostics::EdidWarning;
use display_types::cea861::hdmi_vic_to_mode;
use display_types::dmt::dmt_to_mode;

/// The code types of a Type IV block (VESA DisplayID 1.3 §4.4.4) and a Type VIII block
/// (DisplayID 2.1a §4.3.2), bits 7:6 of the block's revision byte; 3 is reserved.
const CODE_TYPE_DMT: u8 = 0;
const CODE_TYPE_VIC: u8 = 1;
const CODE_TYPE_HDMI_VIC: u8 = 2;

/// The code `code` is in a block of code type `code_type`, or `None` for the reserved type.
fn timing_code(code_type: u8, code: u16) -> Option<TimingCode> {
    match code_type {
        CODE_TYPE_DMT => Some(TimingCode::Dmt(DmtId::new(code))),
        CODE_TYPE_VIC => Some(TimingCode::Vic(Vic::new(code))),
        CODE_TYPE_HDMI_VIC => Some(TimingCode::HdmiVic(HdmiVic::new(code))),
        _ => None,
    }
}

/// The mode `code` names in its table: DMT, VIC or HDMI VIC. A VIC or HDMI VIC above 255
/// names none.
fn coded_mode(code: TimingCode) -> Option<VideoMode> {
    match code {
        TimingCode::Dmt(id) => dmt_to_mode(id),
        TimingCode::Vic(vic) => u8::try_from(vic.get()).ok().and_then(vic_to_mode),
        TimingCode::HdmiVic(vic) => u8::try_from(vic.get()).ok().and_then(hdmi_vic_to_mode),
        _ => None,
    }
}

/// Decodes the code at `*position` among the EDID block's `timing` codes: pushes the mode
/// it names, sourced by the code and its position, or, when its table does not list it,
/// [`EdidWarning::UnknownTimingCode`]. A code of the reserved code type (`None`) gives
/// neither, and still takes its position.
fn decode_code(
    code: Option<TimingCode>,
    timing: DisplayIdTiming,
    block: Option<u8>,
    position: &mut usize,
    sink: &mut dyn ModeSink,
) {
    let source = section_source(block, timing, position, code);
    let Some(code) = code else { return };
    match coded_mode(code) {
        Some(mode) => {
            let mut mode = mode;
            mode.source = source;
            sink.push_mode(mode);
        }
        None => sink.push_warning(EdidWarning::UnknownTimingCode {
            code,
            mode_source: source,
        }),
    }
}

/// Decodes a Type IV DMT/VIC Code Block payload and pushes resolved modes to `sink`.
///
/// The code space is determined by the revision byte's upper 2 bits, passed in as `code_type`:
/// - `0` — VESA DMT IDs (1-byte each); resolved via the DMT table
/// - `1` — CTA-861 VIC codes (1-byte each); resolved via the VIC table
/// - `2` — HDMI VIC codes (1-byte each); 4 codes defined: 1–4
/// - `3` — reserved; descriptors silently skipped
///
/// A code its table does not list gives [`EdidWarning::UnknownTimingCode`]. `block` and
/// `position` source each code, as [`section_source`] does.
pub(super) fn decode_type_iv_block(
    payload: &[u8],
    code_type: u8,
    block: Option<u8>,
    position: &mut usize,
    sink: &mut dyn ModeSink,
) {
    for &code in payload {
        let code = timing_code(code_type, u16::from(code));
        decode_code(code, DisplayIdTiming::TypeIV, block, position, sink);
    }
}

/// Decodes a Type VIII Enumerated Timing Code block payload and pushes resolved modes to `sink`.
///
/// The block's revision byte selects the code space and the per-code byte width:
/// - bits 7:6 = code type (`0` DMT, `1` VIC, `2` HDMI VIC, `3` reserved)
/// - bit 3    = `TCS` (Two-byte Code Support): `0` = 1-byte codes, `1` = 2-byte little-endian codes
///
/// A code its table does not list, or a VIC or HDMI VIC above 255, gives
/// [`EdidWarning::UnknownTimingCode`]. A trailing odd byte in 2-byte mode is ignored.
/// `block` and `position` source each code, as [`section_source`] does.
pub(super) fn decode_type_viii_block(
    payload: &[u8],
    revision: u8,
    block: Option<u8>,
    position: &mut usize,
    sink: &mut dyn ModeSink,
) {
    let code_type = (revision >> 6) & 0x03;
    let two_byte = (revision >> 3) & 1 != 0;
    let stride = if two_byte { 2 } else { 1 };

    let mut i = 0;
    while i + stride <= payload.len() {
        let code = if two_byte {
            u16::from_le_bytes([payload[i], payload[i + 1]])
        } else {
            payload[i] as u16
        };
        let code = timing_code(code_type, code);
        decode_code(code, DisplayIdTiming::TypeVIII, block, position, sink);
        i += stride;
    }
}

/// Iterates the VESA Video Timing Block presence bitmap and pushes supported modes to `sink`.
///
/// The payload is a bitmap of up to 10 bytes (80 bits). Bit `i` (0-indexed, LSB-first within
/// each byte) corresponds to DMT ID `i + 1`. A set bit means the display supports that mode.
/// Bytes beyond the first 10 are ignored; unset bits produce no output, and a set bit DMT
/// does not list gives [`EdidWarning::UnknownTimingCode`].
///
/// Source: edid-decode (timvideos/edid-decode); confirmed against `DATA_BLOCK_VESA_TIMING`
/// in the Linux kernel `drivers/gpu/drm/drm_displayid_internal.h`.
///
/// Each bit read takes a position among the EDID block's VESA timing bits, set or not, so a
/// mode's source `index` is its bit's (counted on across blocks of the type).
pub(super) fn decode_vesa_video_timing_block(
    payload: &[u8],
    block: Option<u8>,
    position: &mut usize,
    sink: &mut dyn ModeSink,
) {
    for (byte_idx, &byte) in payload.iter().take(10).enumerate() {
        for bit in 0u16..8 {
            if byte & (1 << bit) != 0 {
                let dmt_id = (byte_idx as u16) * 8 + bit + 1;
                let code = Some(TimingCode::Dmt(DmtId::new(dmt_id)));
                decode_code(code, DisplayIdTiming::VesaTimings, block, position, sink);
            } else {
                *position += 1;
            }
        }
    }
}

/// Iterates the CTA-861 Video Timing Block presence bitmap and pushes supported modes to `sink`.
///
/// The payload is a bitmap of up to 8 bytes (64 bits). Bit `i` (0-indexed, LSB-first within
/// each byte) corresponds to VIC `i + 1`. A set bit means the display supports that mode.
/// Bytes beyond the first 8 are ignored; unset bits produce no output, and a set bit the VIC
/// table does not list gives [`EdidWarning::UnknownTimingCode`].
///
/// Source: edid-decode (swick/edid-decode), `parse-displayid-block.cpp`.
///
/// Each bit read takes a position among the EDID block's CTA timing bits, set or not, so a
/// mode's source `index` is its bit's (counted on across blocks of the type).
pub(super) fn decode_cta_video_timing_block(
    payload: &[u8],
    block: Option<u8>,
    position: &mut usize,
    sink: &mut dyn ModeSink,
) {
    for (byte_idx, &byte) in payload.iter().take(8).enumerate() {
        for bit in 0u16..8 {
            if byte & (1 << bit) != 0 {
                let vic = (byte_idx as u16) * 8 + bit + 1;
                let code = Some(TimingCode::Vic(Vic::new(vic)));
                decode_code(code, DisplayIdTiming::CtaTimings, block, position, sink);
            } else {
                *position += 1;
            }
        }
    }
}

#[cfg(test)]
#[cfg(any(feature = "alloc", feature = "std"))]
mod tests {
    use super::*;
    use crate::model::capabilities::{DisplayCapabilities, RefreshRate, SyncDefinition};
    // Without `std`, `vec!` is not in the prelude.
    #[cfg(feature = "alloc")]
    use alloc::vec;

    // -----------------------------------------------------------------------
    // Type IV DMT/VIC Code Block (tag 0x06)
    // -----------------------------------------------------------------------

    #[test]
    fn test_type_iv_dmt_decoded() {
        // DMT 0x52 = 1920×1080@60 Hz; verify full timing detail from the DMT table.
        let mut caps = DisplayCapabilities::default();
        decode_type_iv_block(&[0x52], 0, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert!(!mode.is_interlaced());
        assert_eq!(mode.h_front_porch, 88);
        assert_eq!(mode.h_sync_width, 44);
        assert_eq!(mode.v_front_porch, 4);
        assert_eq!(mode.v_sync_width, 5);
        assert_eq!(
            mode.sync,
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive: true,
                v_sync_positive: true,
            })
        );
    }

    #[test]
    fn test_type_iv_dmt_interlaced() {
        // DMT 0x0F = 1024×768i@87 Hz (interlaced)
        let mut caps = DisplayCapabilities::default();
        decode_type_iv_block(&[0x0F], 0, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.width, 1024);
        assert_eq!(mode.height, 768);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(87)));
        assert!(mode.is_interlaced());
    }

    #[test]
    fn test_type_iv_vic_decoded() {
        // VIC 1 = 640×480@60 Hz
        let mut caps = DisplayCapabilities::default();
        decode_type_iv_block(&[1], 1, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 640);
        assert_eq!(caps.supported_modes()[0].height, 480);
        assert_eq!(
            caps.supported_modes()[0].refresh_rate,
            Some(RefreshRate::integral(60))
        );
    }

    #[test]
    fn test_type_iv_hdmi_vic_decoded() {
        // HDMI VIC 1 = 3840×2160@30 Hz
        let mut caps = DisplayCapabilities::default();
        decode_type_iv_block(&[1], 2, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 3840);
        assert_eq!(caps.supported_modes()[0].height, 2160);
        assert_eq!(
            caps.supported_modes()[0].refresh_rate,
            Some(RefreshRate::integral(30))
        );
        // The full timing of CTA VIC 95, without claiming to be it.
        assert_eq!(caps.supported_modes()[0].pixel_clock_khz, Some(297_000));
        assert_eq!(caps.supported_modes()[0].h_blank, Some(560));
        assert_eq!(caps.supported_modes()[0].source, None);
    }

    #[test]
    fn test_hdmi_vic_modes_state_their_picture_aspect() {
        // Written by hand: the three 3840 x 2160 HDMI VICs are 16:9, 4096 x 2160 is 256:135.
        for (hdmi_vic, aspect) in [
            (1_u8, display_types::PictureAspect::R16_9),
            (2, display_types::PictureAspect::R16_9),
            (3, display_types::PictureAspect::R16_9),
            (4, display_types::PictureAspect::R256_135),
        ] {
            let mut caps = DisplayCapabilities::default();
            decode_type_iv_block(&[hdmi_vic], 2, None, &mut 0, &mut caps);
            assert_eq!(
                caps.supported_modes()[0].picture_aspect,
                Some(aspect),
                "HDMI VIC {hdmi_vic}"
            );
        }
    }

    #[test]
    fn test_hdmi_vics_take_their_cta_timing() {
        // Through the decoder, one HDMI VIC at a time: its mode is the CTA VIC's timing.
        for (hdmi_vic, cta_vic) in [(1_u8, 95_u8), (2, 94), (3, 93), (4, 98)] {
            let mut caps = DisplayCapabilities::default();
            decode_type_iv_block(&[hdmi_vic], 2, None, &mut 0, &mut caps);
            let mode = &caps.supported_modes()[0];
            let cta = vic_to_mode(cta_vic).unwrap();
            assert_eq!(
                (
                    mode.width,
                    mode.height,
                    mode.refresh_rate,
                    mode.pixel_clock_khz,
                    mode.h_blank
                ),
                (
                    cta.width,
                    cta.height,
                    cta.refresh_rate,
                    cta.pixel_clock_khz,
                    cta.h_blank
                ),
                "HDMI VIC {hdmi_vic}"
            );
        }
        // 0 and 5 are no HDMI VIC: a warning, and no mode.
        for code in [0_u8, 5] {
            let mut caps = DisplayCapabilities::default();
            decode_type_iv_block(&[code], 2, None, &mut 0, &mut caps);
            assert!(caps.supported_modes().is_empty(), "HDMI VIC {code}");
        }
    }

    #[test]
    fn test_type_iv_unknown_dmt_skipped() {
        let mut caps = DisplayCapabilities::default();
        decode_type_iv_block(&[0xFF], 0, None, &mut 0, &mut caps);
        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_type_iv_multiple_codes() {
        let mut caps = DisplayCapabilities::default();
        decode_type_iv_block(&[0x10, 0x23, 0x52], 0, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 3);
        assert!(
            caps.supported_modes()
                .iter()
                .any(|m| m.width == 1024 && m.height == 768)
        );
        assert!(
            caps.supported_modes()
                .iter()
                .any(|m| m.width == 1280 && m.height == 1024)
        );
        assert!(
            caps.supported_modes()
                .iter()
                .any(|m| m.width == 1920 && m.height == 1080)
        );
    }

    #[test]
    fn test_type_iv_mixed_known_unknown_dmt_codes() {
        // Unknown codes sandwiched around a known one — only the known one yields a mode.
        let mut caps = DisplayCapabilities::default();
        decode_type_iv_block(&[0xFE, 0x23, 0xFF], 0, None, &mut 0, &mut caps); // 0x23 = 1280×1024@60
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 1280);
        assert_eq!(caps.supported_modes()[0].height, 1024);
        assert_eq!(
            caps.supported_modes()[0].refresh_rate,
            Some(RefreshRate::integral(60))
        );
    }

    #[test]
    fn test_type_iv_reserved_code_type_skipped() {
        // Code type 3 is reserved; no mode should be produced.
        let mut caps = DisplayCapabilities::default();
        decode_type_iv_block(&[0x52], 3, None, &mut 0, &mut caps);
        assert!(caps.supported_modes().is_empty());
    }

    // -----------------------------------------------------------------------
    // VESA Video Timing Block (tag 0x07)
    // -----------------------------------------------------------------------

    #[test]
    fn test_vesa_timing_single_bit_set() {
        // Bitmap byte 0, bit 3 (0-indexed) = DMT ID 0x04 = 640×480@60 Hz.
        let mut caps = DisplayCapabilities::default();
        decode_vesa_video_timing_block(&[0b0000_1000], None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.width, 640);
        assert_eq!(mode.height, 480);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert_eq!(mode.h_front_porch, 16);
        assert_eq!(mode.h_sync_width, 96);
        assert_eq!(mode.v_front_porch, 10);
        assert_eq!(mode.v_sync_width, 2);
        assert_eq!(
            mode.sync,
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive: false,
                v_sync_positive: false,
            })
        );
    }

    #[test]
    fn test_vesa_timing_multiple_modes() {
        // Byte 0 bit 0 = DMT 0x01 (640×350@85), byte 1 bit 0 = DMT 0x09 (800×600@60).
        let mut caps = DisplayCapabilities::default();
        decode_vesa_video_timing_block(&[0x01, 0x01], None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 2);
        assert!(
            caps.supported_modes()
                .iter()
                .any(|m| m.width == 640 && m.height == 350)
        );
        assert!(
            caps.supported_modes()
                .iter()
                .any(|m| m.width == 800 && m.height == 600)
        );
    }

    #[test]
    fn test_vesa_timing_empty_payload() {
        let mut caps = DisplayCapabilities::default();
        decode_vesa_video_timing_block(&[], None, &mut 0, &mut caps);
        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_vesa_timing_payload_truncated_at_10_bytes() {
        // 11-byte payload; the 11th byte has bits set but must be ignored.
        let mut bitmap = vec![0u8; 11];
        bitmap[10] = 0xFF; // outside the 10-byte window
        bitmap[0] = 0x01; // DMT 0x01 = 640×350@85 — should be decoded
        let mut caps = DisplayCapabilities::default();
        decode_vesa_video_timing_block(&bitmap, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 640);
        assert_eq!(caps.supported_modes()[0].height, 350);
    }

    // -----------------------------------------------------------------------
    // CTA-861 Video Timing Block (tag 0x08)
    // -----------------------------------------------------------------------

    #[test]
    fn test_cta_timing_single_bit_set() {
        // Byte 0 bit 0 = VIC 1 = 640×480@60 Hz.
        let mut caps = DisplayCapabilities::default();
        decode_cta_video_timing_block(&[0x01], None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.width, 640);
        assert_eq!(mode.height, 480);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert!(mode.h_front_porch != 0 || mode.h_sync_width != 0);
    }

    #[test]
    fn test_cta_timing_multiple_modes() {
        // Byte 0 = 0x03 → bits 0 and 1 set → VIC 1 (640×480@60) and VIC 2 (480p@60).
        let mut caps = DisplayCapabilities::default();
        decode_cta_video_timing_block(&[0x03], None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 2);
    }

    #[test]
    fn test_cta_timing_empty_payload() {
        let mut caps = DisplayCapabilities::default();
        decode_cta_video_timing_block(&[], None, &mut 0, &mut caps);
        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_cta_timing_payload_truncated_at_8_bytes() {
        // 9-byte payload; the 9th byte is outside the 8-byte window and must be ignored.
        let mut bitmap = vec![0u8; 9];
        bitmap[8] = 0xFF; // outside the limit
        bitmap[0] = 0x01; // VIC 1 — should be decoded
        let mut caps = DisplayCapabilities::default();
        decode_cta_video_timing_block(&bitmap, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 640);
    }

    // -----------------------------------------------------------------------
    // Type VIII Enumerated Timing Code (DisplayID 2.x tag 0x23)
    // -----------------------------------------------------------------------

    #[test]
    fn test_type_viii_dmt_one_byte() {
        // revision: code_type=DMT(0), TCS=0 (1-byte codes); payload [0x52] → 1920×1080@60.
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0x52], 0x00, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 1920);
        assert_eq!(caps.supported_modes()[0].height, 1080);
    }

    #[test]
    fn test_type_viii_dmt_two_byte() {
        // revision bit 3 = TCS=1; same DMT code expressed as little-endian u16.
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0x52, 0x00], 0x08, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 1920);
        assert_eq!(caps.supported_modes()[0].height, 1080);
    }

    #[test]
    fn test_type_viii_vic_one_byte() {
        // code_type=VIC(1); VIC 1 = 640×480@60.
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0x01], 0x40, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 640);
        assert_eq!(caps.supported_modes()[0].height, 480);
    }

    #[test]
    fn test_type_viii_hdmi_vic() {
        // code_type=HDMI VIC(2); HDMI VIC 1 = 3840×2160@30.
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0x01], 0x80, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 3840);
        assert_eq!(
            caps.supported_modes()[0].refresh_rate,
            Some(RefreshRate::integral(30))
        );
    }

    #[test]
    fn test_type_viii_reserved_code_type_skipped() {
        // code_type=3 reserved; produces no mode.
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0x52], 0xC0, None, &mut 0, &mut caps);
        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_type_viii_two_byte_vic_high_byte_nonzero_skipped() {
        // VIC space is u8 — a 2-byte code with high byte set is unaddressable; skip it.
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0x01, 0x01], 0x48, None, &mut 0, &mut caps); // code=0x0101=257
        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_type_viii_two_byte_trailing_odd_byte_ignored() {
        // 3-byte payload in 2-byte mode: only the first pair decodes.
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0x52, 0x00, 0x01], 0x08, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 1920);
    }

    #[test]
    fn test_type_viii_multiple_one_byte_codes() {
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0x10, 0x23, 0x52], 0x00, None, &mut 0, &mut caps);
        assert_eq!(caps.supported_modes().len(), 3);
    }

    #[test]
    fn test_type_viii_unknown_dmt_skipped() {
        let mut caps = DisplayCapabilities::default();
        decode_type_viii_block(&[0xFF, 0x00], 0x08, None, &mut 0, &mut caps); // unknown DMT 0xFF
        assert!(caps.supported_modes().is_empty());
    }

    // -----------------------------------------------------------------------
    // Sources and unknown codes
    // -----------------------------------------------------------------------

    use crate::model::capabilities::{DisplayIdContainer, ModeSource};
    use crate::model::prelude::Vec;

    /// Collects every mode's source and every warning, in order.
    #[derive(Default)]
    struct Collect {
        sources: Vec<Option<ModeSource>>,
        warnings: Vec<EdidWarning>,
    }

    impl ModeSink for Collect {
        fn push_mode(&mut self, mode: VideoMode) {
            self.sources.push(mode.source);
        }
        fn push_displayid_preferred(&mut self, _: ModeSource) {}
        fn push_warning(&mut self, w: EdidWarning) {
            self.warnings.push(w);
        }
    }

    fn coded(timing: DisplayIdTiming, index: u8, code: TimingCode) -> Option<ModeSource> {
        Some(ModeSource::DisplayId {
            block: 2,
            container: DisplayIdContainer::Section,
            timing,
            index,
            code: Some(code),
        })
    }

    fn unknown(timing: DisplayIdTiming, index: u8, code: TimingCode) -> EdidWarning {
        EdidWarning::UnknownTimingCode {
            code,
            mode_source: coded(timing, index, code),
        }
    }

    fn dmt(id: u16) -> TimingCode {
        TimingCode::Dmt(DmtId::new(id))
    }

    /// Each code is sourced by its position, unknown codes counted, and an unknown code gives
    /// the warning with the source it would have had.
    #[test]
    fn type_iv_codes_are_sourced_and_unknown_ones_reported() {
        use DisplayIdTiming::TypeIV;
        let mut sink = Collect::default();
        let mut position = 0;
        decode_type_iv_block(
            &[0x52, 0xFF, 0x23],
            CODE_TYPE_DMT,
            Some(2),
            &mut position,
            &mut sink,
        );
        assert_eq!(
            sink.sources,
            [coded(TypeIV, 0, dmt(0x52)), coded(TypeIV, 2, dmt(0x23))]
        );
        assert_eq!(sink.warnings, [unknown(TypeIV, 1, dmt(0xFF))]);
        assert_eq!(position, 3);

        // HDMI VIC 1 has a mode; HDMI VIC 5 is not defined.
        let hdmi = |code| TimingCode::HdmiVic(HdmiVic::new(code));
        let mut sink = Collect::default();
        let mut position = 0;
        decode_type_iv_block(
            &[1, 5],
            CODE_TYPE_HDMI_VIC,
            Some(2),
            &mut position,
            &mut sink,
        );
        assert_eq!(sink.sources, [coded(TypeIV, 0, hdmi(1))]);
        assert_eq!(sink.warnings, [unknown(TypeIV, 1, hdmi(5))]);
    }

    /// A reserved code type gives no mode and no warning, and its codes take their positions.
    #[test]
    fn reserved_code_type_codes_take_their_positions_silently() {
        let mut sink = Collect::default();
        let mut position = 0;
        decode_type_iv_block(&[0x52, 0x23], 3, Some(2), &mut position, &mut sink);
        assert!(sink.sources.is_empty() && sink.warnings.is_empty());
        assert_eq!(position, 2);
    }

    /// A two-byte Type VIII VIC above 255 names no mode, and is reported with its code.
    #[test]
    fn type_viii_codes_are_sourced_and_unknown_ones_reported() {
        use DisplayIdTiming::TypeVIII;
        let vic = |code| TimingCode::Vic(Vic::new(code));
        let mut sink = Collect::default();
        let mut position = 0;
        // Revision 48h: VIC codes (bits 7:6 = 01), two-byte codes (bit 3).
        decode_type_viii_block(
            &[16, 0, 0x01, 0x01],
            0x48,
            Some(2),
            &mut position,
            &mut sink,
        );
        assert_eq!(sink.sources, [coded(TypeVIII, 0, vic(16))]);
        assert_eq!(sink.warnings, [unknown(TypeVIII, 1, vic(257))]);
        assert_eq!(position, 2);
    }

    /// A bitmap's every bit takes a position, so a mode's index is its bit's.
    #[test]
    fn bitmap_timings_are_sourced_by_their_bit() {
        use DisplayIdTiming::{CtaTimings, VesaTimings};
        let mut sink = Collect::default();
        let mut position = 0;
        // Bit 3 (DMT 4) and bit 16 (DMT 17).
        decode_vesa_video_timing_block(&[0x08, 0x00, 0x01], Some(2), &mut position, &mut sink);
        assert_eq!(
            sink.sources,
            [
                coded(VesaTimings, 3, dmt(4)),
                coded(VesaTimings, 16, dmt(17))
            ]
        );
        assert_eq!(position, 24);

        let mut sink = Collect::default();
        let mut position = 0;
        // Bit 15: VIC 16.
        decode_cta_video_timing_block(&[0x00, 0x80], Some(2), &mut position, &mut sink);
        let vic16 = TimingCode::Vic(Vic::new(16));
        assert_eq!(sink.sources, [coded(CtaTimings, 15, vic16)]);
        assert_eq!(position, 16);
        assert!(sink.warnings.is_empty());
    }
}
