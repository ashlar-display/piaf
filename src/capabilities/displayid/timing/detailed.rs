use crate::model::capabilities::{ModeSink, RefreshRate, StereoMode, SyncDefinition, VideoMode};
use crate::model::diagnostics::EdidWarning;
use crate::model::options::{
    DecodeEnv, DisplayIdInterlacePolicy, DisplayIdInterlaceReading, DisplayIdTypeIBit7, FieldRule,
    InterlaceDecoding, InterlaceReading, InterlacedRateHalfLine, Scan, TypeViiAspectCode8,
};
use display_types::{AspectCode, PictureAspect};

/// The `timing_type` of a Type I descriptor, which `decode_type_1_7_descriptor_body` reads.
const TIMING_TYPE_I: u8 = 1;
/// The `timing_type` of a Type VII descriptor.
const TIMING_TYPE_VII: u8 = 7;

/// An interlaced DisplayID detailed timing's vertical values, as one reading of the stored
/// ones gives them.
struct InterlacedTiming {
    /// The frame's active lines.
    height: u16,
    /// The first field's front porch and sync width.
    v_front_porch: u16,
    v_sync_width: u16,
    /// The first field's blanking.
    v_blank: u16,
    /// Whether `v_blank` holds the front porch and sync width (and, read as halved frame
    /// lines, whether the stored blanking holds them).
    consistent: bool,
    rule: FieldRule,
    /// The frame total in lines.
    frame_total: u64,
    reading: InterlaceReading,
}

/// Reads an interlaced timing's stored vertical active `sa`, blanking `sb`, front porch
/// `sfp` and sync width `ssw` (each as decoded, before any reading) as
/// `env.options.displayid_interlace_policy` says.
///
/// `timing_type` is the DisplayID timing type (1, 2, 6 or 7), for the warnings.
///
/// Returns `None` when a value the reading doubles does not fit `u16`.
fn interlaced_timing(
    timing_type: u8,
    (sa, sb, sfp, ssw): (u16, u16, u16, u16),
    env: DecodeEnv,
    warn: &mut dyn FnMut(EdidWarning),
) -> Option<InterlacedTiming> {
    let (reading, recorded) = match env.options.displayid_interlace_policy {
        DisplayIdInterlacePolicy::Unsettled => {
            warn(EdidWarning::InterlacedDisplayIdTiming { timing_type });
            (
                DisplayIdInterlaceReading::FrameActive,
                InterlaceReading::Assumed(InterlaceDecoding::DisplayId(
                    DisplayIdInterlaceReading::FrameActive,
                )),
            )
        }
        DisplayIdInterlacePolicy::Fixed(reading) => (
            reading,
            InterlaceReading::Chosen(InterlaceDecoding::DisplayId(reading)),
        ),
    };
    // DisplayID 1.3 §4.4.1.1 requires an odd total for Type I and II.
    if matches!(timing_type, 1 | 2) && (u32::from(sa) + u32::from(sb)) % 2 == 0 {
        warn(EdidWarning::InterlacedDisplayIdEvenTotal { timing_type });
    }
    let (sa32, sb32) = (u32::from(sa), u32::from(sb));
    let timing = match reading {
        // Every vertical value in field lines: NVIDIA (open-gpu-kernel-modules `a4b95f6a2db0`,
        // `src/common/modeset/timing/nvt_edidext_displayid.c:519`–`:533`, the rate from
        // `VTotal * 2 + 1`, `nvt_util.c:326`–`:348`) and L4T (OE4T linux-tegra-4.9
        // `ea4853708c52`, `nvidia/drivers/video/tegra/dc/edid_disp_id_ext.c:103`–`:108`).
        DisplayIdInterlaceReading::FieldLines => InterlacedTiming {
            height: sa.checked_mul(2)?,
            v_front_porch: sfp,
            v_sync_width: ssw,
            v_blank: sb,
            consistent: u32::from(sb) >= u32::from(sfp) + u32::from(ssw),
            rule: FieldRule::SecondFieldLonger,
            frame_total: u64::from(2 * (sa32 + sb32) + 1),
            reading: recorded,
        },
        // Active and blanking in frame lines; front porch, sync and back porch each halved
        // (edid-decode, v4l-utils `d2e89246cefc`,
        // `utils/edid-decode/parse-displayid-block.cpp:359`–`:364`).
        DisplayIdInterlaceReading::FrameHalved => {
            // A stored blanking too small for its front porch and sync has no back porch:
            // the reading clamps it to 0 and the timing is reported inconsistent.
            let consistent = u32::from(sb) >= u32::from(sfp) + u32::from(ssw);
            let sbp = sb.saturating_sub(sfp).saturating_sub(ssw);
            if sfp % 2 != 0 || ssw % 2 != 0 || sbp % 2 != 0 {
                warn(EdidWarning::InterlacedHalfLineDropped);
            }
            let v_blank = sfp / 2 + ssw / 2 + sbp / 2;
            InterlacedTiming {
                height: sa,
                v_front_porch: sfp / 2,
                v_sync_width: ssw / 2,
                v_blank,
                consistent,
                rule: FieldRule::SecondFieldLonger,
                frame_total: u64::from(sa32 + 2 * u32::from(v_blank) + 1),
                reading: recorded,
            }
        }
        // Active and blanking in frame lines, front porch and sync per field (the default;
        // `DisplayIdInterlaceReading` is `#[non_exhaustive]`, so a reading added to
        // display-types reads like it until piaf handles it).
        _ => InterlacedTiming {
            height: sa,
            v_front_porch: sfp,
            v_sync_width: ssw,
            v_blank: sb / 2,
            consistent: sb / 2 >= sfp.saturating_add(ssw),
            rule: if sb % 2 == 1 {
                FieldRule::SecondFieldLonger
            } else {
                FieldRule::FieldsEqual
            },
            frame_total: u64::from(sa32 + sb32),
            reading: recorded,
        },
    };
    Some(timing)
}

/// The field rate of an interlaced timing with `frame_total` lines: two fields per frame
/// with the half line counted, or without it (`InterlacedRateHalfLine::Omit`, as L4T
/// computes the rate: OE4T linux-tegra-4.9 `ea4853708c52`,
/// `nvidia/drivers/video/tegra/dc/edid_disp_id_ext.c:80`–`:81`).
fn interlaced_rate(
    env: DecodeEnv,
    clock_hz: u64,
    h_total: u64,
    frame_total: u64,
) -> Option<RefreshRate> {
    match env.options.interlaced_rate_half_line {
        InterlacedRateHalfLine::Omit => {
            RefreshRate::from_ratio(clock_hz, h_total * (frame_total / 2))
        }
        InterlacedRateHalfLine::Include => {
            RefreshRate::from_ratio(2 * clock_hz, h_total * frame_total)
        }
    }
}

/// The vertical half of a decoded detailed timing: the fields the interlace reading
/// settles, and the refresh rate that follows from them.
struct Vertical {
    /// The frame's active lines.
    height: u16,
    v_front_porch: u16,
    v_sync_width: u16,
    /// `None` when the blanking cannot hold the front porch and sync width.
    v_blank: Option<u16>,
    scan: Scan,
    refresh_rate: RefreshRate,
    interlace_reading: Option<InterlaceReading>,
}

impl Vertical {
    /// A mode with the identity fields (the scan and rate are set; porches and sync follow
    /// with `with_detailed_timing`).
    fn mode(&self, width: u16) -> VideoMode {
        VideoMode::new(width, self.height, self.refresh_rate, false).with_scan(self.scan)
    }
}

/// What a decoded vertical timing adds to a [`VideoMode`] after `with_detailed_timing`.
trait WithVerticalTiming {
    fn with_vertical_timing(self, vertical: &Vertical) -> Self;
}

impl WithVerticalTiming for VideoMode {
    fn with_vertical_timing(self, vertical: &Vertical) -> Self {
        let mode = match vertical.v_blank {
            Some(v_blank) => self.with_v_blank(v_blank),
            None => self,
        };
        match vertical.interlace_reading {
            Some(reading) => mode.with_interlace_reading(reading),
            None => mode,
        }
    }
}

/// Decodes the vertical values of a detailed timing: `stored` is the active lines,
/// blanking, front porch and sync width as decoded from the descriptor.
///
/// `timing_type` (1, 2, 6 or 7) names the type in warnings. An `interlaced` timing's values
/// are settled by the interlace reading; a progressive timing's are the frame's. A blanking
/// that cannot hold the front porch and sync width is reported with
/// [`EdidWarning::DisplayIdVerticalBlankingInconsistent`] and left out of the mode, whose
/// scan then has an unknown field rule, as for a DTD. Returns `None` when the refresh rate
/// does not fit [`RefreshRate`] or a doubled value does not fit `u16`.
fn decode_vertical(
    timing_type: u8,
    interlaced: bool,
    stored: (u16, u16, u16, u16),
    clock_hz: u64,
    h_total: u64,
    env: DecodeEnv,
    warn: &mut dyn FnMut(EdidWarning),
) -> Option<Vertical> {
    let (sa, sb, sfp, ssw) = stored;
    let (height, v_front_porch, v_sync_width, v_blank, consistent, scan, refresh_rate, reading) =
        if interlaced {
            let timing = interlaced_timing(timing_type, stored, env, warn)?;
            (
                timing.height,
                timing.v_front_porch,
                timing.v_sync_width,
                timing.v_blank,
                timing.consistent,
                Scan::Interlaced(timing.rule),
                interlaced_rate(env, clock_hz, h_total, timing.frame_total)?,
                Some(timing.reading),
            )
        } else {
            (
                sa,
                sfp,
                ssw,
                sb,
                u32::from(sb) >= u32::from(sfp) + u32::from(ssw),
                Scan::Progressive,
                RefreshRate::from_ratio(clock_hz, h_total * (u64::from(sa) + u64::from(sb)))?,
                None,
            )
        };
    if !consistent {
        warn(EdidWarning::DisplayIdVerticalBlankingInconsistent {
            timing_type,
            blanking: sb,
            v_front_porch: sfp,
            v_sync_width: ssw,
        });
    }
    Some(Vertical {
        height,
        v_front_porch,
        v_sync_width,
        v_blank: consistent.then_some(v_blank),
        scan: match scan {
            Scan::Interlaced(_) if !consistent => Scan::Interlaced(FieldRule::Unknown),
            scan => scan,
        },
        refresh_rate,
        interlace_reading: reading,
    })
}

/// Decodes one 20-byte Type I Video Timing descriptor and pushes a mode to `sink`.
///
/// Type I (DisplayID 1.3 §4.4.1) shares Type VII's wire layout except for the pixel
/// clock bytes, as DisplayID 2.1a §4.3.1 says of Type VII: Type I uses 10 kHz steps,
/// Type VII 1 kHz. Every multi-byte field stores `value − 1` (the wire
/// encoding can't represent the all-zero descriptor as a valid mode, so DisplayID
/// reserves the all-zero state and shifts everything else down by one).
///
/// Descriptor layout:
/// - Bytes 0–2:   Pixel clock in 10 kHz units, 24-bit LE; stored as `value − 1`
/// - Byte  3:     Options:
///   - bits 3:0 = aspect ratio code (informational; not decoded here)
///   - bit  4   = interlaced
///   - bits 6:5 = stereo (mono / 3D / depends-on-user / reserved; not decoded here)
///   - bit  7   = preferred (not decoded here)
/// - Bytes 4–5:   H Active in pixels, LE; stored as `value − 1`
/// - Bytes 6–7:   H Blank in pixels, LE; stored as `value − 1`
/// - Bytes 8–9:   H Front Porch, bits 14:0 LE (`value − 1`); bit 15 = HSync polarity
///   (`1` = positive)
/// - Bytes 10–11: H Sync Width in pixels, LE; stored as `value − 1`
/// - Bytes 12–13: V Active in lines, LE; stored as `value − 1`
/// - Bytes 14–15: V Blank in lines, LE; stored as `value − 1`
/// - Bytes 16–17: V Front Porch, bits 14:0 LE (`value − 1`); bit 15 = VSync polarity
///   (`1` = positive)
/// - Bytes 18–19: V Sync Width in lines, LE; stored as `value − 1`
///
/// Null descriptors (pixel clock = 0 raw, i.e. encoded value 1) are silently skipped;
/// degenerate total sizes (h_active = 0 after the −1 offset, etc.) are skipped.
/// Stereo and aspect ratio (byte 3) are not yet surfaced. The preferred bit is recorded by
/// the dispatcher, from the descriptor's bytes.
///
/// `revision` is the data block's revision byte: under
/// [`DisplayIdTypeIBit7::Ycbcr420FromRevision2`] a bit 7 set from revision 2 sets `y420`.
pub(super) fn decode_type_i_descriptor(
    d: &[u8; 20],
    revision: u8,
    sink: &mut dyn ModeSink,
    env: DecodeEnv,
) {
    let mode =
        decode_type_1_7_descriptor_body(d, 10, TIMING_TYPE_I, env, &mut |w| sink.push_warning(w));
    if let Some(mode) = mode {
        if type_i_bit_7_is_ycbcr420(revision, env) && type_i_vii_bit_7(d) {
            sink.push_mode(mode.with_y420(true));
        } else {
            sink.push_mode(mode);
        }
    }
}

/// The first Type I block revision DisplayID 1.3 does not define (it defines 0 and 1), from
/// which edid-decode reads bit 7 as YCbCr 4:2:0 support, as in Type VII's revision 2.
const TYPE_I_FIRST_UNDEFINED_REVISION: u8 = 2;

/// Whether a Type I descriptor's byte 3 bit 7 is read as YCbCr 4:2:0 support, not as
/// preferred: under [`DisplayIdTypeIBit7::Ycbcr420FromRevision2`], in a block of revision 2
/// or later.
pub(super) fn type_i_bit_7_is_ycbcr420(revision: u8, env: DecodeEnv) -> bool {
    env.options.displayid_type_i_bit_7 == DisplayIdTypeIBit7::Ycbcr420FromRevision2
        && revision >= TYPE_I_FIRST_UNDEFINED_REVISION
}

/// Shared body decoder for Type I (10 kHz pixel-clock unit) and Type VII (1 kHz).
///
/// `pixel_clock_unit_khz` multiplies the 24-bit raw value (after the `+1` decode) to
/// produce the final `pixel_clock_khz`. Pass `10` for Type I, `1` for Type VII.
/// `timing_type` (1 or 7) names the type in warnings.
///
/// Returns `None` for null descriptors (raw pixel clock = 0, before the +1 decode),
/// for descriptors with zero active dimensions or zero blanking, or when the reduced
/// refresh rate doesn't fit in [`RefreshRate`].
fn decode_type_1_7_descriptor_body(
    d: &[u8; 20],
    pixel_clock_unit_khz: u32,
    timing_type: u8,
    env: DecodeEnv,
    warn: &mut dyn FnMut(EdidWarning),
) -> Option<VideoMode> {
    let pixel_clock_raw = u32::from(d[0]) | (u32::from(d[1]) << 8) | (u32::from(d[2]) << 16);
    if pixel_clock_raw == 0 {
        return None; // null descriptor
    }
    let pixel_clock_khz = (pixel_clock_raw + 1) * pixel_clock_unit_khz;

    let options = d[3];
    let interlaced = (options & 0x10) != 0;

    let h_active = u16::from_le_bytes([d[4], d[5]]).checked_add(1)?;
    let h_blank = u16::from_le_bytes([d[6], d[7]]).checked_add(1)?;
    let h_fp_word = u16::from_le_bytes([d[8], d[9]]);
    let h_front_porch = (h_fp_word & 0x7FFF) + 1;
    let h_sync_positive = (h_fp_word >> 15) != 0;
    let h_sync_width = u16::from_le_bytes([d[10], d[11]]).checked_add(1)?;

    let v_active = u16::from_le_bytes([d[12], d[13]]).checked_add(1)?;
    let v_blank = u16::from_le_bytes([d[14], d[15]]).checked_add(1)?;
    let v_fp_word = u16::from_le_bytes([d[16], d[17]]);
    let v_front_porch = (v_fp_word & 0x7FFF) + 1;
    let v_sync_positive = (v_fp_word >> 15) != 0;
    let v_sync_width = u16::from_le_bytes([d[18], d[19]]).checked_add(1)?;

    let h_total = u64::from(h_active) + u64::from(h_blank);
    let v_total = u64::from(v_active) + u64::from(v_blank);
    let total_pixels = h_total * v_total;
    if total_pixels == 0 {
        return None;
    }

    let pixel_clock_hz = u64::from(pixel_clock_khz) * 1000;
    let vertical = decode_vertical(
        timing_type,
        interlaced,
        (v_active, v_blank, v_front_porch, v_sync_width),
        pixel_clock_hz,
        h_total,
        env,
        warn,
    )?;

    let aspect = type_i_vii_aspect(
        d[TYPE_I_VII_OPTIONS_BYTE],
        timing_type,
        h_active,
        v_active,
        env,
        warn,
    );
    let mode = vertical
        .mode(h_active)
        .with_detailed_timing(
            pixel_clock_khz,
            h_front_porch,
            h_sync_width,
            vertical.v_front_porch,
            vertical.v_sync_width,
            0,
            0,
            StereoMode::None,
            Some(SyncDefinition::DigitalSeparate {
                v_sync_positive,
                h_sync_positive,
            }),
        )
        .with_h_blank(h_blank)
        .with_vertical_timing(&vertical);
    Some(match aspect {
        Some(aspect) => mode.with_picture_aspect(aspect),
        None => mode,
    })
}

/// The aspect a Type I or Type VII descriptor declares, from the code in bits 3:0 of its
/// options byte.
///
/// Codes 0 to 7 are the eight ratios. Code 8 is undefined in DisplayID 1.x, so on a Type I
/// timing it is no aspect; in 2.x it is "calculated from the active size", so on a Type VII
/// timing `type_vii_aspect_code_8` says: `Calculate` reduces the active size to one of the
/// eight, if it is one. A reserved code (9 to 15) is no aspect, and a warning.
fn type_i_vii_aspect(
    options_byte: u8,
    timing_type: u8,
    h_active: u16,
    v_active: u16,
    env: DecodeEnv,
    warn: &mut dyn FnMut(EdidWarning),
) -> Option<PictureAspect> {
    match AspectCode::from_byte(options_byte) {
        AspectCode::Ratio(aspect) => Some(aspect),
        AspectCode::Undefined => {
            let calculated = timing_type == TIMING_TYPE_VII
                && env.options.type_vii_aspect_code_8 == TypeViiAspectCode8::Calculate;
            if calculated {
                PictureAspect::from_size(h_active, v_active)
            } else {
                None
            }
        }
        AspectCode::Reserved(code) => {
            warn(EdidWarning::DisplayIdAspectCodeUnusable { code });
            None
        }
        // A code added to `AspectCode` later: no aspect, and nothing to report.
        _ => None,
    }
}

/// Decodes one 11-byte Type II Video Timing descriptor and pushes a mode to `sink`.
///
/// Descriptor layout (DisplayID 1.3 §4.4.2):
/// - Bytes 0–2: Pixel clock in 10 kHz units (little-endian 24-bit; `actual = (raw + 1) × 10 000 Hz`)
/// - Byte 3:    Flags: [7]=preferred, [6:5]=stereo, [4]=interlaced, [3]=HS polarity (+), [2]=VS polarity (+)
/// - Byte 4:    H-active bits 7:0  (9-bit mantissa, 8-pixel granule; `h = 8 + 8 × mantissa`)
/// - Byte 5:    Bit 0 = H-active bit 8; bits 7:1 = H-blank mantissa (7-bit, same granule)
/// - Byte 6:    Bits 7:4 = H-offset mantissa (4-bit); bits 3:0 = H-sync-width mantissa (4-bit)
/// - Byte 7:    V-active bits 7:0  (12-bit mantissa; `v = 1 + mantissa`)
/// - Byte 8:    Bits 3:0 = V-active bits 11:8; bits 7:4 = reserved
/// - Byte 9:    V-blank mantissa (`v_blank = 1 + byte`)
/// - Byte 10:   Bits 7:4 = V-front-porch mantissa (`v_fp = 1 + nibble`, range 1–16);
///   bits 3:0 = V-sync-width mantissa (`v_sw = 1 + nibble`, range 1–16).
///
/// The vertical blanking, front porch and sync width follow DisplayID 1.3 §4.4.2 (Type II
/// descriptor, bytes 9 and 10), as edid-decode (v4l-utils `d2e89246cefc`,
/// `utils/edid-decode/parse-displayid-block.cpp:426`–`:428`) and NVIDIA's open kernel modules
/// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edidext_displayid.c:648`–`:650`) read them.
pub(super) fn decode_type_ii_descriptor(d: &[u8; 11], sink: &mut dyn ModeSink, env: DecodeEnv) {
    let raw_pixel_clock = (d[0] as u32) | ((d[1] as u32) << 8) | ((d[2] as u32) << 16);
    let pixel_clock_10khz = 1u64 + raw_pixel_clock as u64;

    let flags = d[3];
    let interlaced = (flags & 0x10) != 0;
    let h_sync_positive = (flags & 0x08) != 0;
    let v_sync_positive = (flags & 0x04) != 0;

    // Horizontal: 8-pixel granule, each value = 8 + 8 × mantissa.
    let ha_raw = (d[4] as u16) | (((d[5] & 0x01) as u16) << 8);
    let h_active = 8u16 + 8 * ha_raw;

    let hb_raw = ((d[5] >> 1) & 0x7F) as u16;
    let h_blank = 8u16 + 8 * hb_raw;

    let h_front_porch = 8u16 + 8 * ((d[6] >> 4) as u16);
    let h_sync_width = 8u16 + 8 * ((d[6] & 0x0F) as u16);

    // Vertical: 1-line granule, each value = 1 + mantissa.
    let va_raw = (d[7] as u16) | (((d[8] & 0x0F) as u16) << 8);
    let v_active = 1u16 + va_raw;

    // Byte 9 = v_blank − 1. Byte 10: upper nibble = v_fp − 1, lower nibble = v_sw − 1
    // (each 1–16 lines).
    let v_blank = 1u16 + d[9] as u16;
    let v_front_porch = 1u16 + ((d[10] >> 4) as u16);
    let v_sync_width = 1u16 + ((d[10] & 0x0F) as u16);

    let h_total = h_active as u64 + h_blank as u64;
    let v_total = v_active as u64 + v_blank as u64;
    if h_total == 0 || v_total == 0 {
        return;
    }

    let pixel_clock_hz = pixel_clock_10khz * 10_000;
    let Some(vertical) = decode_vertical(
        2,
        interlaced,
        (v_active, v_blank, v_front_porch, v_sync_width),
        pixel_clock_hz,
        h_total,
        env,
        &mut |w| sink.push_warning(w),
    ) else {
        return;
    };

    sink.push_mode(
        vertical
            .mode(h_active)
            .with_detailed_timing(
                (pixel_clock_10khz * 10) as u32,
                h_front_porch,
                h_sync_width,
                vertical.v_front_porch,
                vertical.v_sync_width,
                0,
                0,
                StereoMode::None,
                Some(SyncDefinition::DigitalSeparate {
                    v_sync_positive,
                    h_sync_positive,
                }),
            )
            .with_h_blank(h_blank)
            .with_vertical_timing(&vertical),
    );
}

/// Decodes one 20-byte Type VII Detailed Timing descriptor body and returns the mode.
///
/// `d` is the bare descriptor: a T7VTDB's revision byte is **not** included; callers
/// operating on a CTA T7VTDB pass the 20 bytes after it (`&block_data[1..=20]`, the
/// extended tag stripped).
///
/// Type VII shares its byte layout with Type I (DisplayID 1.x `0x03`); the only
/// difference is the pixel-clock unit (Type VII = 1 kHz, Type I = 10 kHz). Decoding
/// is delegated to [`decode_type_1_7_descriptor_body`]. See that function's
/// documentation for the wire-format details (every multi-byte field is `value − 1`,
/// polarity bits live in bit 15 of the H/V Front Porch words).
///
/// Returns `None` for null descriptors (raw pixel clock = 0), zero-sized active/blank
/// fields, or geometry whose reduced refresh rate doesn't fit in [`RefreshRate`].
///
/// `revision` is the block revision, bits 2:0 of the block's second byte. When
/// `revision >= 2`, byte 3 bit 7 is decoded as `y420`: explicit YCbCr 4:2:0 support for the
/// timing, in addition to its other encodings, not 4:2:0 only. Below that, the bit is the
/// preferred bit and the caller reads it. A T7VTDB's own revision does not pick the reading,
/// so it passes the revision its `t7vtdb_bit_7` setting names.
pub(crate) fn decode_type_vii_descriptor_to_mode(
    d: &[u8; 20],
    revision: u8,
    env: DecodeEnv,
    warn: &mut dyn FnMut(EdidWarning),
) -> Option<VideoMode> {
    let mode = decode_type_1_7_descriptor_body(d, 1, TIMING_TYPE_VII, env, warn)?;
    if type_vii_bit_7_is_ycbcr420(revision) && type_i_vii_bit_7(d) {
        Some(mode.with_y420(true))
    } else {
        Some(mode)
    }
}

// The layout both descriptors share, and the one decoder reads (DisplayID 1.3 §4.4.1, the
// Type I Detailed Timing Descriptor, Table 4-18 as the document's body numbers it; DisplayID
// 2.1a §4.3.1, Table 4-18).

/// The bytes of a Type I or Type VII descriptor's pixel clock: all zero is padding, which
/// the decoder skips.
const TYPE_I_VII_CLOCK_BYTES: usize = 3;
/// The options byte of a Type I or Type VII descriptor.
const TYPE_I_VII_OPTIONS_BYTE: usize = 3;
/// Bit 7 of the options byte: "Preferred 'Detailed' Timing" in Type I and in Type VII block
/// revisions 0 and 1, "YCC 420 Support" from Type VII revision 2.
const TYPE_I_VII_BIT_7: u8 = 0x80;
/// The block revision from which Type VII's bit 7 is "YCC 420 Support", where before it is
/// "Preferred Detailed Timing" (DisplayID 2.1a §4.3.1, Table 4-18).
pub(crate) const TYPE_VII_YCC420_FIRST_REVISION: u8 = 2;

/// Whether a Type I or Type VII descriptor is padding: its pixel clock is all zero. The
/// decoder skips it, and its bit 7 is not read.
pub(crate) fn type_i_vii_is_padding(d: &[u8; 20]) -> bool {
    d[..TYPE_I_VII_CLOCK_BYTES] == [0; TYPE_I_VII_CLOCK_BYTES]
}

/// Whether bit 7 of a Type I or Type VII descriptor's options byte is set, whatever it means
/// in the block's revision.
pub(crate) fn type_i_vii_bit_7(d: &[u8; 20]) -> bool {
    d[TYPE_I_VII_OPTIONS_BYTE] & TYPE_I_VII_BIT_7 != 0
}

/// Whether a Type VII block of `revision` reads bit 7 as YCbCr 4:2:0 support and not as
/// preferred.
pub(crate) const fn type_vii_bit_7_is_ycbcr420(revision: u8) -> bool {
    revision >= TYPE_VII_YCC420_FIRST_REVISION
}

/// Decodes one Type VII descriptor and pushes the resulting mode to `sink`.
///
/// `revision` is the DisplayID 2.x block revision byte (from the block header).
/// Thin wrapper around [`decode_type_vii_descriptor_to_mode`]; null/degenerate
/// descriptors are silently dropped.
pub(super) fn decode_type_vii_descriptor(
    d: &[u8; 20],
    revision: u8,
    sink: &mut dyn ModeSink,
    env: DecodeEnv,
) {
    if let Some(mode) =
        decode_type_vii_descriptor_to_mode(d, revision, env, &mut |w| sink.push_warning(w))
    {
        sink.push_mode(mode);
    }
}

/// A Type VI descriptor's first three bytes, little-endian: its pixel clock and two flags
/// (DisplayID 1.3 §4.4.6, the Type VI Detailed Timing Descriptor, Table 4-28).
fn type_vi_first_three_bytes(d: &[u8]) -> u32 {
    (d[0] as u32) | ((d[1] as u32) << 8) | ((d[2] as u32) << 16)
}

/// The pixel clock of a Type VI descriptor, in kHz: bits 21:0 of its first three bytes.
const TYPE_VI_CLOCK_MASK: u32 = 0x003F_FFFF;
/// Bit 22 of a Type VI descriptor's first three bytes: "aspect ratio and size present", three
/// more bytes (17 in all, not 14). Bit 23 is the preferred bit.
const TYPE_VI_ASPECT_PRESENT_BIT: u32 = 1 << 22;

/// The aspect multiplier of a Type VI descriptor: byte 14, the first of the three bytes
/// present when bit 22 is set (DisplayID 1.3, Table 4-28). The bytes end at 17.
const TYPE_VI_ASPECT_MULTIPLIER: usize = 14;
const TYPE_VI_ASPECT_END: usize = 17;

/// Whether a Type VI descriptor (at least 14 bytes) is padding: its pixel clock, the 22 bits
/// of its first three bytes without the two flags above them, is zero. The decoder skips it,
/// and its preferred bit is not read.
pub(super) fn type_vi_is_padding(d: &[u8]) -> bool {
    type_vi_first_three_bytes(d) & TYPE_VI_CLOCK_MASK == 0
}

/// Decodes one Type VI Video Timing descriptor from `d` and pushes a mode to `sink`.
///
/// Descriptor layout (DisplayID 1.3 §4.4.6):
/// - Bytes 0–2:  Pixel clock in 1 kHz steps (22-bit LE, bits 21:0); bit 22 = aspect/size
///   present (bytes 14–16 included); bit 23 = preferred timing
/// - Bytes 3–4:  H-active pixels: bits 14:0 (15-bit); bit 15 = H-sync polarity (1=positive)
/// - Bytes 5–6:  V-active lines:  bits 14:0 (15-bit); bit 15 = V-sync polarity (1=positive)
/// - Bytes 7–9:  H-blank and H-front-porch, each 12-bit:
///   byte7 = H-blank LSB, byte8 = H-fp LSB, byte9[3:0] = H-blank MSB, byte9[7:4] = H-fp MSB
/// - Byte  10:   H-sync width (8-bit)
/// - Byte  11:   V-blank lines (8-bit)
/// - Byte  12:   V-front-porch lines (8-bit)
/// - Byte  13:   bits 3:0 = V-sync width; bit 7 = interlaced
/// - Bytes 14–16 (optional, present iff bit 22): aspect and size. Byte 14, the aspect
///   multiplier, sets the mode's `picture_aspect` when it names one of the eight
///   ([`PictureAspect::from_aspect_multiplier`]); the size (bytes 15–16) is not decoded.
///
/// Returns the number of bytes consumed (14 or 17).
/// Returns 0 if `d` is too short for a minimal descriptor.
/// Null descriptors (pixel clock = 0) advance the cursor without emitting a mode.
pub(super) fn decode_type_vi_descriptor(
    d: &[u8],
    sink: &mut dyn ModeSink,
    env: DecodeEnv,
) -> usize {
    if d.len() < 14 {
        return 0;
    }

    let raw = type_vi_first_three_bytes(d);
    let pixel_clock_khz = raw & TYPE_VI_CLOCK_MASK;
    let has_aspect = raw & TYPE_VI_ASPECT_PRESENT_BIT != 0;
    let descriptor_size = if has_aspect { 17 } else { 14 };

    if pixel_clock_khz == 0 {
        return descriptor_size;
    }

    let h_word = u16::from_le_bytes([d[3], d[4]]);
    let h_active = h_word & 0x7FFF;
    let h_sync_positive = (h_word >> 15) != 0;

    let v_word = u16::from_le_bytes([d[5], d[6]]);
    let v_active = v_word & 0x7FFF;
    let v_sync_positive = (v_word >> 15) != 0;

    // H-blank and H-fp packed as two 12-bit values across bytes 7–9.
    let h_blank = (d[7] as u16) | (((d[9] & 0x0F) as u16) << 8);
    let h_fp = (d[8] as u16) | (((d[9] >> 4) as u16) << 8);

    let h_sync_width = d[10] as u16;
    let v_blank = d[11] as u16;
    let v_fp = d[12] as u16;
    let v_sync_width = (d[13] & 0x0F) as u16;
    let interlaced = (d[13] >> 7) != 0;

    let h_total = h_active as u64 + h_blank as u64;
    let v_total = v_active as u64 + v_blank as u64;
    if h_total == 0 || v_total == 0 {
        return descriptor_size;
    }

    let pixel_clock_hz = pixel_clock_khz as u64 * 1000;
    let Some(vertical) = decode_vertical(
        6,
        interlaced,
        (v_active, v_blank, v_fp, v_sync_width),
        pixel_clock_hz,
        h_total,
        env,
        &mut |w| sink.push_warning(w),
    ) else {
        return descriptor_size;
    };

    let mode = vertical
        .mode(h_active)
        .with_detailed_timing(
            pixel_clock_khz,
            h_fp,
            h_sync_width,
            vertical.v_front_porch,
            vertical.v_sync_width,
            0,
            0,
            StereoMode::None,
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive,
                v_sync_positive,
            }),
        )
        .with_h_blank(h_blank)
        .with_vertical_timing(&vertical);
    // The aspect multiplier is byte 14, present when the flag says 17 bytes and the slice has
    // them.
    let aspect = (has_aspect && d.len() >= TYPE_VI_ASPECT_END)
        .then(|| PictureAspect::from_aspect_multiplier(d[TYPE_VI_ASPECT_MULTIPLIER]))
        .flatten();
    sink.push_mode(match aspect {
        Some(aspect) => mode.with_picture_aspect(aspect),
        None => mode,
    });

    descriptor_size
}

#[cfg(test)]
#[cfg(any(feature = "alloc", feature = "std"))]
mod tests {
    use super::*;
    use crate::model::capabilities::{DisplayCapabilities, RefreshRate, SyncDefinition};

    /// Builds a Type I descriptor with human-readable field values; the helper
    /// applies the wire-format `value − 1` encoding internally so call sites can
    /// pass true active/blanking dimensions.
    ///
    /// `options_byte3` is written verbatim to byte 3 — set bit 4 (`0x10`) for
    /// interlaced, bits 6:5 for stereo, bit 7 for preferred (rev < 2) or Y420
    /// (rev ≥ 2). Polarity bits (bit 15 of bytes 8–9 / 16–17) are not currently
    /// settable through this helper.
    #[allow(clippy::too_many_arguments)]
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

    #[allow(clippy::too_many_arguments)]
    fn make_type_ii_descriptor(
        pixel_clock_10khz: u32,
        ha_raw: u16,
        hb_raw: u8,
        hfp_raw: u8,
        hsw_raw: u8,
        va_raw: u16,
        v_blank_byte: u8,
        porch_sync_byte: u8,
        flags: u8,
    ) -> [u8; 11] {
        let mut d = [0u8; 11];
        d[0] = (pixel_clock_10khz & 0xFF) as u8;
        d[1] = ((pixel_clock_10khz >> 8) & 0xFF) as u8;
        d[2] = ((pixel_clock_10khz >> 16) & 0xFF) as u8;
        d[3] = flags;
        d[4] = (ha_raw & 0xFF) as u8;
        d[5] = (((ha_raw >> 8) & 0x01) as u8) | ((hb_raw & 0x7F) << 1);
        d[6] = ((hfp_raw & 0x0F) << 4) | (hsw_raw & 0x0F);
        d[7] = (va_raw & 0xFF) as u8;
        d[8] = ((va_raw >> 8) & 0x0F) as u8;
        d[9] = v_blank_byte;
        d[10] = porch_sync_byte;
        d
    }

    // -----------------------------------------------------------------------
    // Type I Video Timing (tag 0x03)
    // -----------------------------------------------------------------------

    #[test]
    fn test_type_i_timing_decoded() {
        // 1920×1080@60 Hz: pixel clock ≈ 148.5 MHz = 14850 × 10 kHz
        // h_total = 2200, v_total = 1125 → 148500000 / (2200 * 1125) ≈ 60 Hz
        let d = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00);
        let mut caps = DisplayCapabilities::default();
        decode_type_i_descriptor(&d, 0, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert!(!mode.is_interlaced());
        assert_eq!(mode.h_blank, Some(280));
    }

    #[test]
    fn test_type_i_null_descriptor_skipped() {
        let null_descriptor = [0u8; 20];
        let mut caps = DisplayCapabilities::default();
        decode_type_i_descriptor(&null_descriptor, 0, &mut caps, DecodeEnv::default());
        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_type_i_sync_polarity_decoded_from_fp_high_bit() {
        // Build a 1080p60 descriptor and set HSP/VSP polarity bits (bit 15 of bytes
        // 8–9 / 16–17, the H/V Front Porch fields).
        let mut d = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00);
        d[9] |= 0x80; // HSP = positive (H FP word bit 15)
        d[17] |= 0x80; // VSP = positive (V FP word bit 15)
        let mut caps = DisplayCapabilities::default();
        decode_type_i_descriptor(&d, 0, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(
            caps.supported_modes()[0].sync,
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive: true,
                v_sync_positive: true,
            })
        );
        // Front porch decode must mask bit 15 — the polarity bit must not bleed in.
        assert_eq!(caps.supported_modes()[0].h_front_porch, 88);
        assert_eq!(caps.supported_modes()[0].v_front_porch, 4);
    }

    #[test]
    fn test_type_i_negative_polarities_default() {
        // Polarity bits clear → both negative.
        let d = make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00);
        let mut caps = DisplayCapabilities::default();
        decode_type_i_descriptor(&d, 0, &mut caps, DecodeEnv::default());
        assert_eq!(
            caps.supported_modes()[0].sync,
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive: false,
                v_sync_positive: false,
            })
        );
    }

    // -----------------------------------------------------------------------
    // Type II Video Timing (tag 0x04)
    // -----------------------------------------------------------------------

    #[test]
    fn test_type_ii_timing_decoded() {
        // 1920×1080@60 Hz via Type II encoding. Byte 9 = 0x2C → v_blank=45, v_total=1125;
        // byte 10 = 0x14 → v_fp=2, v_sw=5; pc=14850×10kHz → exact 60 Hz.
        let d = make_type_ii_descriptor(14849, 239, 34, 10, 5, 1079, 0x2C, 0x14, 0x0C);
        let mut caps = DisplayCapabilities::default();
        decode_type_ii_descriptor(&d, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert_eq!(mode.h_front_porch, 88);
        assert_eq!(mode.h_sync_width, 48);
        assert_eq!(mode.h_blank, Some(280)); // 8 + 8 × 34
        assert_eq!(mode.v_front_porch, 2);
        assert_eq!(mode.v_sync_width, 5);
        assert!(!mode.is_interlaced());
        assert_eq!(
            mode.sync,
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive: true,
                v_sync_positive: true,
            })
        );
    }

    #[test]
    fn test_type_ii_1080p60_from_wire_bytes() {
        // 148.50 MHz, 2200 × 1125 total, front porch 2, sync 5, both syncs positive.
        let d = [
            0x01u8, 0x3A, 0x00, 0x0C, 0xEF, 0x44, 0xA4, 0x37, 0x04, 0x2C, 0x14,
        ];
        let mut caps = DisplayCapabilities::default();
        decode_type_ii_descriptor(&d, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.v_front_porch, 2);
        assert_eq!(mode.v_sync_width, 5);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
    }

    #[test]
    fn test_type_ii_multiple_descriptors() {
        // Two descriptors decoded in sequence.
        // 2560×1440@60: ha_raw=(2560-8)/8=319, hb_raw=(440-8)/8=54 → h_total=3000
        // va_raw=1440-1=1439=0x59F, v_blank_byte=0x31→v_blank=50 → v_total=1490
        let desc1 = make_type_ii_descriptor(14849, 239, 34, 10, 5, 1079, 0x2C, 0x14, 0x0C);
        let desc2 = make_type_ii_descriptor(26819, 319, 54, 10, 4, 1439, 0x31, 0x14, 0x0C);
        let mut caps = DisplayCapabilities::default();
        decode_type_ii_descriptor(&desc1, &mut caps, DecodeEnv::default());
        decode_type_ii_descriptor(&desc2, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes().len(), 2);
        assert!(
            caps.supported_modes()
                .iter()
                .any(|m| m.width == 1920 && m.height == 1080)
        );
        assert!(
            caps.supported_modes()
                .iter()
                .any(|m| m.width == 2560 && m.height == 1440)
        );
    }

    // -----------------------------------------------------------------------
    // Type VI Video Timing (tag 0x13)
    // -----------------------------------------------------------------------

    /// Build a 14-byte Type VI descriptor (no aspect/size bytes).
    ///
    /// pixel_clock_khz: pixel clock in kHz (max ~4 194 303 kHz)
    #[allow(clippy::too_many_arguments)]
    fn make_type_vi_descriptor(
        pixel_clock_khz: u32,
        h_active: u16,
        h_sync_positive: bool,
        v_active: u16,
        v_sync_positive: bool,
        h_blank: u16,
        h_fp: u16,
        h_sync_width: u8,
        v_blank: u8,
        v_fp: u8,
        v_sync_width: u8,
        interlaced: bool,
    ) -> [u8; 14] {
        let mut d = [0u8; 14];
        // Bytes 0–2: pixel clock (22 bits) + flags; bit 22 = 0 (no aspect bytes).
        let pc = pixel_clock_khz & 0x3F_FFFF;
        d[0] = (pc & 0xFF) as u8;
        d[1] = ((pc >> 8) & 0xFF) as u8;
        d[2] = ((pc >> 16) & 0x3F) as u8; // bit 22=0, bit 23=0
        // Bytes 3–4: H active (15 bits) + H sync polarity (bit 15).
        let h_word = (h_active & 0x7FFF) | ((h_sync_positive as u16) << 15);
        d[3..5].copy_from_slice(&h_word.to_le_bytes());
        // Bytes 5–6: V active (15 bits) + V sync polarity (bit 15).
        let v_word = (v_active & 0x7FFF) | ((v_sync_positive as u16) << 15);
        d[5..7].copy_from_slice(&v_word.to_le_bytes());
        // Bytes 7–9: H blank (12-bit) and H fp (12-bit) packed.
        d[7] = (h_blank & 0xFF) as u8;
        d[8] = (h_fp & 0xFF) as u8;
        d[9] = ((h_blank >> 8) & 0x0F) as u8 | (((h_fp >> 8) & 0x0F) << 4) as u8;
        d[10] = h_sync_width;
        d[11] = v_blank;
        d[12] = v_fp;
        d[13] = (v_sync_width & 0x0F) | ((interlaced as u8) << 7);
        d
    }

    #[test]
    fn test_type_vi_1920x1080_decoded() {
        // 1920×1080@60 Hz: pixel clock 148 500 kHz, h_total=2200, v_total=1125
        // 148_500_000 Hz / (2200 × 1125) ≈ 60 Hz
        let d = make_type_vi_descriptor(
            148_500, 1920, true, 1080, true, 280, 88, 44, 45, 4, 5, false,
        );
        let mut caps = DisplayCapabilities::default();
        let consumed = decode_type_vi_descriptor(&d, &mut caps, DecodeEnv::default());
        assert_eq!(consumed, 14);
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert!(!mode.is_interlaced());
        assert_eq!(mode.h_blank, Some(280));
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
    fn test_type_vi_null_descriptor_skipped() {
        // pixel_clock_khz = 0 → null; returns descriptor_size without pushing a mode.
        let d = [0u8; 14];
        let mut caps = DisplayCapabilities::default();
        let consumed = decode_type_vi_descriptor(&d, &mut caps, DecodeEnv::default());
        assert_eq!(consumed, 14);
        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_type_vi_with_aspect_bytes_returns_17() {
        let mut d = [0u8; 17];
        // Set pixel clock = 148_500 kHz and bit 22 = 1 (aspect bytes present).
        let pc = 148_500u32;
        d[0] = (pc & 0xFF) as u8;
        d[1] = ((pc >> 8) & 0xFF) as u8;
        d[2] = (((pc >> 16) & 0x3F) | 0x40) as u8; // bit 22 set
        // H active = 1920, V active = 1080, h_total = 2200, v_total = 1125.
        let h_word: u16 = 1920;
        d[3..5].copy_from_slice(&h_word.to_le_bytes());
        let v_word: u16 = 1080;
        d[5..7].copy_from_slice(&v_word.to_le_bytes());
        d[7] = 280u16 as u8;
        d[9] = ((280u16 >> 8) & 0x0F) as u8;
        d[11] = 45; // v_blank
        let mut caps = DisplayCapabilities::default();
        let consumed = decode_type_vi_descriptor(&d, &mut caps, DecodeEnv::default());
        assert_eq!(consumed, 17);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 1920);
    }

    #[test]
    fn test_type_vi_too_short_returns_zero() {
        let d = [0u8; 13]; // one byte short
        let mut caps = DisplayCapabilities::default();
        let consumed = decode_type_vi_descriptor(&d, &mut caps, DecodeEnv::default());
        assert_eq!(consumed, 0);
        assert!(caps.supported_modes().is_empty());
    }

    // -----------------------------------------------------------------------
    // Type VII Detailed Timing (DisplayID 2.x tag 0x22)
    // -----------------------------------------------------------------------

    /// Build a 20-byte Type VII descriptor body (no CTA wrapper bytes). Field
    /// arguments take human-readable values; the helper applies the wire-format
    /// `value − 1` encoding internally.
    #[allow(clippy::too_many_arguments)]
    fn make_type_vii_descriptor(
        pixel_clock_khz: u32,
        h_active: u16,
        h_blank: u16,
        h_fp: u16,
        h_sync_positive: bool,
        h_sw: u16,
        v_active: u16,
        v_blank: u16,
        v_fp: u16,
        v_sync_positive: bool,
        v_sw: u16,
        interlaced: bool,
    ) -> [u8; 20] {
        let mut d = [0u8; 20];
        let raw_pclk = pixel_clock_khz - 1;
        d[0] = (raw_pclk & 0xFF) as u8;
        d[1] = ((raw_pclk >> 8) & 0xFF) as u8;
        d[2] = ((raw_pclk >> 16) & 0xFF) as u8;
        d[3] = (interlaced as u8) << 4;
        d[4..6].copy_from_slice(&(h_active - 1).to_le_bytes());
        d[6..8].copy_from_slice(&(h_blank - 1).to_le_bytes());
        let h_fp_word = ((h_fp - 1) & 0x7FFF) | ((h_sync_positive as u16) << 15);
        d[8..10].copy_from_slice(&h_fp_word.to_le_bytes());
        d[10..12].copy_from_slice(&(h_sw - 1).to_le_bytes());
        d[12..14].copy_from_slice(&(v_active - 1).to_le_bytes());
        d[14..16].copy_from_slice(&(v_blank - 1).to_le_bytes());
        let v_fp_word = ((v_fp - 1) & 0x7FFF) | ((v_sync_positive as u16) << 15);
        d[16..18].copy_from_slice(&v_fp_word.to_le_bytes());
        d[18..20].copy_from_slice(&(v_sw - 1).to_le_bytes());
        d
    }

    #[test]
    fn test_type_vii_1080p60_decoded() {
        // 1920×1080@60: pc=148_500 kHz, h_total=2200, v_total=1125 → exact 60 Hz.
        let d = make_type_vii_descriptor(
            148_500, 1920, 280, 88, true, 44, 1080, 45, 4, true, 5, false,
        );
        let mut caps = DisplayCapabilities::default();
        decode_type_vii_descriptor(&d, 0, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.width, 1920);
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert!(!mode.is_interlaced());
        assert_eq!(mode.h_blank, Some(280));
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
    fn test_type_vii_rational_rate_preserved() {
        // The kHz-precision pixel clock can't represent 60_000/1001 exactly, but the
        // decoder must preserve whatever rational ratio falls out of the inputs.
        // Synthesize an exact case: pc = 120_120 kHz, h_total = 1001, v_total = 2
        // → 120_120_000 / 2002 = 60_000 Hz exact. Porch/sync values are irrelevant
        // to the refresh derivation; pass `1` (the minimum representable on the wire).
        let d = make_type_vii_descriptor(120_120, 1000, 1, 1, false, 1, 1, 1, 1, false, 1, false);
        let mut caps = DisplayCapabilities::default();
        decode_type_vii_descriptor(&d, 0, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(
            caps.supported_modes()[0].refresh_rate,
            Some(RefreshRate::integral(60_000))
        );
    }

    #[test]
    fn test_type_vii_polarity_negative() {
        let d = make_type_vii_descriptor(
            148_500, 1920, 280, 88, false, 44, 1080, 45, 4, false, 5, false,
        );
        let mut caps = DisplayCapabilities::default();
        decode_type_vii_descriptor(&d, 0, &mut caps, DecodeEnv::default());
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(
            caps.supported_modes()[0].sync,
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive: false,
                v_sync_positive: false,
            })
        );
    }

    #[test]
    fn test_type_vii_null_descriptor_skipped() {
        let d = [0u8; 20];
        let mut caps = DisplayCapabilities::default();
        decode_type_vii_descriptor(&d, 0, &mut caps, DecodeEnv::default());
        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_type_vii_h_active_overflow_skipped() {
        // Pixel clock non-zero but raw h_active = 0xFFFF would decode to 0x10000
        // (overflow on +1) → descriptor must be skipped. (The wire encoding cannot
        // represent value 0; the previous "zero active" semantics no longer apply.)
        let mut d = make_type_vii_descriptor(
            148_500, 1920, 280, 88, true, 44, 1080, 45, 4, true, 5, false,
        );
        d[4] = 0xFF;
        d[5] = 0xFF;
        let mut caps = DisplayCapabilities::default();
        decode_type_vii_descriptor(&d, 0, &mut caps, DecodeEnv::default());
        assert!(caps.supported_modes().is_empty());
    }

    // -----------------------------------------------------------------------
    // Interlaced detailed timings (Types I, II, VI and VII)
    // -----------------------------------------------------------------------

    use crate::model::capabilities::ModeSink;
    use crate::model::options::{
        DecodeOptions, DisplayIdInterlacePolicy, DisplayIdInterlaceReading, InterlacedRateHalfLine,
    };
    use crate::model::prelude::Vec;
    use crate::{FieldRule, InterlaceDecoding, InterlaceReading, Scan};

    #[derive(Default)]
    struct Collect {
        modes: Vec<VideoMode>,
        warnings: Vec<EdidWarning>,
    }

    impl ModeSink for Collect {
        fn push_mode(&mut self, mode: VideoMode) {
            self.modes.push(mode);
        }
        fn push_displayid_preferred(&mut self, _: crate::model::capabilities::ModeSource) {}
        fn push_warning(&mut self, w: EdidWarning) {
            self.warnings.push(w);
        }
    }

    fn env_with(policy: DisplayIdInterlacePolicy) -> DecodeEnv {
        DecodeEnv::new(
            DecodeOptions::new().with_displayid_interlace_policy(policy),
            Default::default(),
        )
    }

    fn fixed(reading: DisplayIdInterlaceReading) -> DecodeEnv {
        env_with(DisplayIdInterlacePolicy::Fixed(reading))
    }

    fn assumed() -> InterlaceReading {
        InterlaceReading::Assumed(InterlaceDecoding::DisplayId(
            DisplayIdInterlaceReading::FrameActive,
        ))
    }

    /// 1080i60: 74.25 MHz, 2200 × 1125 total in frame lines, front porch 2, sync 5.
    const TYPE_I_1080I: [u8; 20] = [
        0x00, 0x1D, 0x00, 0x10, 0x7F, 0x07, 0x17, 0x01, 0x57, 0x80, 0x2B, 0x00, 0x37, 0x04, 0x2C,
        0x00, 0x01, 0x80, 0x04, 0x00,
    ];
    const TYPE_II_1080I: [u8; 11] = [
        0x00, 0x1D, 0x00, 0x1C, 0xEF, 0x44, 0xA4, 0x37, 0x04, 0x2C, 0x14,
    ];

    fn type_i(d: &[u8; 20], env: DecodeEnv) -> (VideoMode, Vec<EdidWarning>) {
        let mut sink = Collect::default();
        decode_type_i_descriptor(d, 0, &mut sink, env);
        (sink.modes.remove(0), sink.warnings)
    }

    #[test]
    fn type_i_interlaced_is_read_as_frame_active_by_default() {
        let (mode, warnings) = type_i(&TYPE_I_1080I, DecodeEnv::default());
        assert_eq!((mode.width, mode.height), (1920, 1080));
        assert_eq!(mode.v_blank, Some(22));
        assert_eq!((mode.v_front_porch, mode.v_sync_width), (2, 5));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::SecondFieldLonger));
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert_eq!(mode.frame_total_lines(), Some(1125));
        assert_eq!(
            warnings,
            [EdidWarning::InterlacedDisplayIdTiming { timing_type: 1 }]
        );
        assert_eq!(mode.interlace_reading, Some(assumed()));
    }

    #[test]
    fn type_i_interlaced_in_field_lines_doubles_the_height() {
        let env = fixed(DisplayIdInterlaceReading::FieldLines);
        let (mode, warnings) = type_i(&TYPE_I_1080I, env);
        assert_eq!(mode.height, 2160);
        assert_eq!(mode.v_blank, Some(45));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::SecondFieldLonger));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(148_500_000, 2200 * 2251)
        );
        assert!(warnings.is_empty());
        assert_eq!(
            mode.interlace_reading,
            Some(InterlaceReading::Chosen(InterlaceDecoding::DisplayId(
                DisplayIdInterlaceReading::FieldLines
            )))
        );
    }

    #[test]
    fn type_i_interlaced_frame_halved_halves_porches_and_drops_an_odd_line() {
        let env = fixed(DisplayIdInterlaceReading::FrameHalved);
        let (mode, warnings) = type_i(&TYPE_I_1080I, env);
        assert_eq!(mode.height, 1080);
        assert_eq!((mode.v_front_porch, mode.v_sync_width), (1, 2));
        // The back porch is 38 / 2 = 19.
        assert_eq!(mode.v_blank, Some(22));
        assert_eq!(warnings, [EdidWarning::InterlacedHalfLineDropped]);
    }

    #[test]
    fn type_i_interlaced_with_an_even_total_has_equal_fields_and_warns() {
        let mut d = TYPE_I_1080I;
        d[14] = 0x2D; // blanking 46
        let (mode, warnings) = type_i(&d, DecodeEnv::default());
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::FieldsEqual));
        assert_eq!(mode.v_blank, Some(23));
        assert_eq!(
            warnings,
            [
                EdidWarning::InterlacedDisplayIdTiming { timing_type: 1 },
                EdidWarning::InterlacedDisplayIdEvenTotal { timing_type: 1 }
            ]
        );
    }

    #[test]
    fn type_i_interlaced_omitting_the_half_line_gives_l4ts_rate() {
        let options = DecodeOptions::new()
            .with_interlaced_rate_half_line(InterlacedRateHalfLine::Omit)
            .with_displayid_interlace_policy(DisplayIdInterlacePolicy::Fixed(
                DisplayIdInterlaceReading::FieldLines,
            ));
        let (mode, _) = type_i(&TYPE_I_1080I, DecodeEnv::new(options, Default::default()));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(74_250_000, 2200 * 1125)
        );
    }

    #[test]
    fn type_ii_interlaced_reads_like_type_i() {
        let mut sink = Collect::default();
        decode_type_ii_descriptor(&TYPE_II_1080I, &mut sink, DecodeEnv::default());
        let mode = &sink.modes[0];
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.v_blank, Some(22));
        assert_eq!((mode.v_front_porch, mode.v_sync_width), (2, 5));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::SecondFieldLonger));
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert_eq!(
            sink.warnings,
            [EdidWarning::InterlacedDisplayIdTiming { timing_type: 2 }]
        );
    }

    #[test]
    fn type_vi_interlaced_reads_like_type_i() {
        let d =
            make_type_vi_descriptor(74_250, 1920, true, 1080, true, 280, 88, 44, 45, 2, 5, true);
        let mut sink = Collect::default();
        decode_type_vi_descriptor(&d, &mut sink, DecodeEnv::default());
        let mode = &sink.modes[0];
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.v_blank, Some(22));
        assert_eq!((mode.v_front_porch, mode.v_sync_width), (2, 5));
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert_eq!(
            sink.warnings,
            [EdidWarning::InterlacedDisplayIdTiming { timing_type: 6 }]
        );
    }

    #[test]
    fn type_vii_interlaced_reads_like_type_i() {
        let d =
            make_type_vii_descriptor(74_250, 1920, 280, 88, true, 44, 1080, 45, 2, true, 5, true);
        let mut sink = Collect::default();
        decode_type_vii_descriptor(&d, 0, &mut sink, DecodeEnv::default());
        let mode = &sink.modes[0];
        assert_eq!(mode.height, 1080);
        assert_eq!(mode.v_blank, Some(22));
        assert_eq!((mode.v_front_porch, mode.v_sync_width), (2, 5));
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert_eq!(
            sink.warnings,
            [EdidWarning::InterlacedDisplayIdTiming { timing_type: 7 }]
        );
    }

    #[test]
    fn a_progressive_detailed_timing_has_its_v_blank_and_no_reading() {
        let (mode, warnings) = type_i(
            &make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 45, 4, 5, 0x00),
            DecodeEnv::default(),
        );
        assert_eq!(mode.scan, Scan::Progressive);
        assert_eq!(mode.v_blank, Some(45));
        assert_eq!(mode.interlace_reading, None);
        assert!(warnings.is_empty());
    }

    // A 1920 × 1080 timing whose blanking (10 lines) cannot hold its front porch (8) and
    // sync (5).
    fn impossible_blanking(options: u8) -> [u8; 20] {
        make_type_i_descriptor(14850, 1920, 280, 88, 44, 1080, 10, 8, 5, options)
    }

    fn inconsistent(blanking: u16) -> EdidWarning {
        EdidWarning::DisplayIdVerticalBlankingInconsistent {
            timing_type: 1,
            blanking,
            v_front_porch: 8,
            v_sync_width: 5,
        }
    }

    #[test]
    fn a_progressive_blanking_that_cannot_hold_porch_and_sync_is_reported() {
        let (mode, warnings) = type_i(&impossible_blanking(0x00), DecodeEnv::default());
        assert_eq!(mode.v_blank, None);
        assert_eq!(mode.scan, Scan::Progressive);
        assert_eq!(warnings, [inconsistent(10)]);
    }

    #[test]
    fn an_interlaced_blanking_that_cannot_hold_porch_and_sync_has_no_field_rule() {
        let (mode, warnings) = type_i(&impossible_blanking(0x10), DecodeEnv::default());
        assert_eq!(mode.v_blank, None);
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::Unknown));
        assert_eq!(mode.frame_total_lines(), None);
        // The even total (1080 + 10) is reported too.
        assert!(warnings.contains(&inconsistent(10)));
        assert!(warnings.contains(&EdidWarning::InterlacedDisplayIdEvenTotal { timing_type: 1 }));

        let (mode, warnings) = type_i(
            &impossible_blanking(0x10),
            fixed(DisplayIdInterlaceReading::FrameHalved),
        );
        assert_eq!(mode.v_blank, None);
        assert!(warnings.contains(&inconsistent(10)));
    }

    #[test]
    fn omitting_the_half_line_applies_to_the_halved_frame_reading() {
        let options = DecodeOptions::new()
            .with_interlaced_rate_half_line(InterlacedRateHalfLine::Omit)
            .with_displayid_interlace_policy(DisplayIdInterlacePolicy::Fixed(
                DisplayIdInterlaceReading::FrameHalved,
            ));
        let (mode, _) = type_i(&TYPE_I_1080I, DecodeEnv::new(options, Default::default()));
        // 1125 lines, 562 per field without the half line.
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(74_250_000, 2200 * 562)
        );
    }

    // -----------------------------------------------------------------------
    // The aspect code of Type I and Type VII timings
    // -----------------------------------------------------------------------

    use crate::model::options::TypeViiAspectCode8;
    use display_types::PictureAspect;

    /// A progressive Type I descriptor of `width` by `height` whose options byte is `code`.
    fn type_i_with_code(code: u8, width: u16, height: u16) -> [u8; 20] {
        make_type_i_descriptor(14_850, width, 280, 88, 44, height, 45, 4, 5, code)
    }

    /// The same for Type VII (clock in 1 kHz units).
    fn type_vii_with_code(code: u8, width: u16, height: u16) -> [u8; 20] {
        let mut d = make_type_vii_descriptor(
            148_500, width, 280, 88, true, 44, height, 45, 4, true, 5, false,
        );
        d[3] |= code;
        d
    }

    /// Decodes one Type VII descriptor.
    fn type_vii(d: &[u8; 20], options: DecodeOptions) -> (Option<VideoMode>, Vec<EdidWarning>) {
        let mut warnings = Vec::new();
        let env = DecodeEnv::new(options, Default::default());
        let mode = decode_type_vii_descriptor_to_mode(d, 0, env, &mut |w| warnings.push(w));
        (mode, warnings)
    }

    #[test]
    fn type_i_and_type_vii_declare_the_aspect_their_code_names() {
        for (code, aspect) in [
            (0, PictureAspect::R1_1),
            (1, PictureAspect::R5_4),
            (2, PictureAspect::R4_3),
            (3, PictureAspect::R15_9),
            (4, PictureAspect::R16_9),
            (5, PictureAspect::R16_10),
            (6, PictureAspect::R64_27),
            (7, PictureAspect::R256_135),
        ] {
            // The size is irrelevant to a declared code: 1920x1080 under every code.
            let (mode, warnings) =
                type_i(&type_i_with_code(code, 1920, 1080), DecodeEnv::default());
            assert_eq!(mode.picture_aspect, Some(aspect), "Type I code {code}");
            assert!(warnings.is_empty(), "Type I code {code}");
            let (mode, warnings) =
                type_vii(&type_vii_with_code(code, 1920, 1080), DecodeOptions::new());
            assert_eq!(
                mode.unwrap().picture_aspect,
                Some(aspect),
                "Type VII code {code}"
            );
            assert!(warnings.is_empty(), "Type VII code {code}");
        }
    }

    #[test]
    fn code_8_is_no_aspect_on_type_i_and_calculated_on_type_vii() {
        // Type I (DisplayID 1.x): undefined, whatever the size, and not reported.
        let (mode, warnings) = type_i(&type_i_with_code(8, 1920, 1080), DecodeEnv::default());
        assert_eq!(mode.picture_aspect, None);
        assert!(warnings.is_empty());
        // Type VII (2.x): calculated from the active size, kept when it is one of the eight.
        let calculate = DecodeOptions::new();
        for (width, height, aspect) in [
            (1920, 1080, Some(PictureAspect::R16_9)),
            (1280, 1024, Some(PictureAspect::R5_4)),
            (4096, 2160, Some(PictureAspect::R256_135)),
            // 720x480 is 3:2, which is none of the eight.
            (720, 480, None),
        ] {
            let (mode, warnings) = type_vii(&type_vii_with_code(8, width, height), calculate);
            assert_eq!(mode.unwrap().picture_aspect, aspect, "{width}x{height}");
            assert!(warnings.is_empty(), "{width}x{height}");
        }
        // The setting reads 8 as undefined, as edid-decode and libdisplay-info do.
        let undefined =
            DecodeOptions::new().with_type_vii_aspect_code_8(TypeViiAspectCode8::Undefined);
        let (mode, warnings) = type_vii(&type_vii_with_code(8, 1920, 1080), undefined);
        assert_eq!(mode.unwrap().picture_aspect, None);
        assert!(warnings.is_empty());
    }

    #[test]
    fn a_reserved_aspect_code_is_no_aspect_and_a_warning() {
        for code in 9..=15 {
            let expected = [EdidWarning::DisplayIdAspectCodeUnusable { code }];
            let (mode, warnings) =
                type_i(&type_i_with_code(code, 1920, 1080), DecodeEnv::default());
            assert_eq!(mode.picture_aspect, None, "Type I code {code}");
            assert_eq!(warnings, expected, "Type I code {code}");
            let (mode, warnings) =
                type_vii(&type_vii_with_code(code, 1920, 1080), DecodeOptions::new());
            assert_eq!(mode.unwrap().picture_aspect, None, "Type VII code {code}");
            assert_eq!(warnings, expected, "Type VII code {code}");
        }
    }

    #[test]
    fn the_aspect_code_does_not_disturb_the_other_options_bits() {
        // Interlaced (bit 4) with code 4 (16:9): both are read.
        let mut d = type_i_with_code(4, 1920, 1080);
        d[3] |= 0x10;
        let (mode, _) = type_i(&d, DecodeEnv::default());
        assert!(mode.is_interlaced());
        assert_eq!(mode.picture_aspect, Some(PictureAspect::R16_9));
    }

    /// A Type VI descriptor of 1920 x 1080 @ 148.5 MHz: 17 bytes with `multiplier` in byte 14,
    /// the flag in bit 22 of the first three bytes set when `with_aspect`. Without the flag
    /// the descriptor is the first 14 bytes, and byte 14 is whatever follows it.
    fn type_vi_1080p(with_aspect: bool, multiplier: u8) -> [u8; 17] {
        let mut d = [0u8; 17];
        d[..3].copy_from_slice(&148_500u32.to_le_bytes()[..3]);
        if with_aspect {
            d[2] |= 0x40; // bit 22: aspect and size present
        }
        d[3..5].copy_from_slice(&1920u16.to_le_bytes());
        d[5..7].copy_from_slice(&1080u16.to_le_bytes());
        d[7] = (280 & 0xFF) as u8; // H blank, low
        d[8] = 88; // H front porch, low
        d[9] = ((280 >> 8) & 0x0F) as u8; // H blank high, front porch high 0
        d[10] = 44; // H sync width
        d[11] = 45; // V blank
        d[12] = 4; // V front porch
        d[13] = 5; // V sync width, progressive
        d[14] = multiplier;
        d[15] = 0x38; // a vertical size, not decoded
        d
    }

    fn decode_type_vi(d: &[u8]) -> (usize, DisplayCapabilities) {
        let mut caps = DisplayCapabilities::default();
        let used = decode_type_vi_descriptor(d, &mut caps, DecodeEnv::default());
        (used, caps)
    }

    #[test]
    fn a_type_vi_aspect_multiplier_sets_the_aspect_when_it_names_one() {
        // 16:9 is 151.7 steps of 3/256: 151 and 152 name it.
        for m in [151, 152] {
            let (used, caps) = decode_type_vi(&type_vi_1080p(true, m));
            assert_eq!(used, 17);
            assert_eq!(caps.supported_modes().len(), 1);
            assert_eq!(
                caps.supported_modes()[0].picture_aspect,
                Some(PictureAspect::R16_9)
            );
        }
        // 1.5 (128 steps) is none of the eight, and 0 is no ratio.
        for m in [128, 0] {
            let (_, caps) = decode_type_vi(&type_vi_1080p(true, m));
            assert_eq!(caps.supported_modes().len(), 1);
            assert_eq!(caps.supported_modes()[0].picture_aspect, None, "{m}");
        }
    }

    #[test]
    fn a_type_vi_descriptor_without_the_aspect_flag_states_no_aspect() {
        // Byte 14 of a 14-byte descriptor is the next descriptor's, and is not read.
        let d = type_vi_1080p(false, 152);
        let (used, caps) = decode_type_vi(&d);
        assert_eq!(used, 14);
        assert_eq!(caps.supported_modes()[0].picture_aspect, None);
    }

    #[test]
    fn a_type_vi_descriptor_cut_short_of_its_aspect_bytes_states_no_aspect() {
        // The flag promises 17 bytes and 14 are there: the timing decodes, no byte is read
        // past the slice.
        let d = type_vi_1080p(true, 152);
        let (used, caps) = decode_type_vi(&d[..14]);
        assert_eq!(used, 17);
        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].picture_aspect, None);
    }
}
