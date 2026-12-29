use crate::model::capabilities::DisplayCapabilities;
use crate::model::capabilities::ModeSink;
use crate::model::capabilities::VideoMode;
use crate::model::capabilities::{
    BaseTimingBits, CvtRates, DescriptorPlace, EstablishedIiiTimings, ModeSource,
};
use crate::model::color::ChromaticityPoint;
use crate::model::color::{ColorManagementData, DcmChannel, DisplayGamma, WhitePoint};
use crate::model::diagnostics::EdidWarning;
use crate::model::manufacture::MonitorString;
use crate::model::options::{
    Cvt3ByteCodes, Cvt3ByteUnused, DecodeEnv, DecodeOptions, EstablishedIiiVersion,
    RangeLimitFfPixelClock, RangeLimitInvertedRange, RangeLimitLoneMinOffset, RangeLimitOffsets,
    RangeLimitZeroPixelClock, RangeLimitZeroRate,
};
use crate::model::timing::{
    CvtAspectRatio, CvtAspectRatios, CvtScaling, CvtSupportParams, GtfSecondaryParams,
    TimingFormula,
};
use display_types::PictureAspect;
use display_types::dmt::dmt_to_mode;

fn decode_timing_formula(bytes: &[u8]) -> Option<TimingFormula> {
    match bytes[10] {
        0x00 => Some(TimingFormula::DefaultGtf),
        0x01 => Some(TimingFormula::RangeLimitsOnly),
        0x02 => Some(TimingFormula::SecondaryGtf(GtfSecondaryParams {
            start_freq_khz: (bytes[12] as u16) * 2,
            c: bytes[13] / 2,
            m: ((bytes[15] as u16) << 8) | (bytes[14] as u16),
            k: bytes[16],
            j: bytes[17] / 2,
        })),
        0x04 => {
            let pixel_clock_adjust = (bytes[12] >> 2) & 0x3F;
            let h_raw = (bytes[13] as u16) + (((bytes[12] & 0x03) as u16) << 8);
            let max_h_active_pixels = if h_raw == 0 { None } else { Some(h_raw * 8) };
            let preferred_aspect_ratio = match (bytes[15] >> 5) & 0x07 {
                0b000 => Some(CvtAspectRatio::R4_3),
                0b001 => Some(CvtAspectRatio::R16_9),
                0b010 => Some(CvtAspectRatio::R16_10),
                0b011 => Some(CvtAspectRatio::R5_4),
                0b100 => Some(CvtAspectRatio::R15_9),
                _ => None,
            };
            Some(TimingFormula::Cvt(CvtSupportParams {
                version: bytes[11],
                pixel_clock_adjust,
                max_h_active_pixels,
                supported_aspect_ratios: CvtAspectRatios::from_bits_truncate(bytes[14]),
                preferred_aspect_ratio,
                standard_blanking: bytes[15] & 0x08 != 0,
                reduced_blanking: bytes[15] & 0x10 != 0,
                scaling: CvtScaling::from_bits_truncate(bytes[16]),
                preferred_v_rate: if bytes[17] != 0 {
                    Some(bytes[17])
                } else {
                    None
                },
            }))
        }
        _ => None,
    }
}

/// Bytes 0–2 of a display descriptor (VESA E-EDID A.2 Table 3.23): bytes 0–1 `00 00h` mark an
/// 18-byte descriptor as a display descriptor rather than a detailed timing, and byte 2 is
/// reserved.
const DISPLAY_DESCRIPTOR_PREFIX: [u8; 3] = [0x00, 0x00, RESERVED];

/// What a reserved byte of a display descriptor holds (VESA E-EDID A.2 Table 3.23).
const RESERVED: u8 = 0x00;

/// A display descriptor's tag, byte 3 (VESA E-EDID A.2 Table 3.23).
const DESCRIPTOR_TAG: usize = 3;

/// Byte 4 of a display descriptor: reserved, except in Display Range Limits, where it holds
/// the rate offsets (VESA E-EDID A.2 Table 3.23, Table 3.26).
const DESCRIPTOR_BYTE_4: usize = 4;

/// Byte 5, the version or revision of the descriptors that have one: Established Timings III
/// (§3.10.3.9), CVT 3 Byte Codes (§3.10.3.8) and Color Management Data (Table 3.34).
const DESCRIPTOR_VERSION: usize = 5;

/// A string descriptor's 13 characters, bytes 5–17 (VESA E-EDID A.2 Tables 3.24, 3.25 and
/// 3.29).
const DESCRIPTOR_STRING: core::ops::Range<usize> = 5..18;

/// The Display Product Serial Number descriptor's tag (VESA E-EDID A.2 §3.10.3.1).
const TAG_SERIAL_NUMBER: u8 = 0xFF;

/// The Alphanumeric Data String descriptor's tag (VESA E-EDID A.2 §3.10.3.2).
const TAG_ALPHANUMERIC_STRING: u8 = 0xFE;

/// The Display Range Limits descriptor's tag (VESA E-EDID A.2 §3.10.3.3).
const TAG_RANGE_LIMITS: u8 = 0xFD;

/// The Display Range Limits rate offset flags, byte 4 (VESA E-EDID A.2 Table 3.26).
const RANGE_MIN_V_OFFSET: u8 = 0x01;
const RANGE_MAX_V_OFFSET: u8 = 0x02;
const RANGE_MIN_H_OFFSET: u8 = 0x04;
const RANGE_MAX_H_OFFSET: u8 = 0x08;
/// The four flags together, bits 3–0; bits 7–4 are reserved.
const RANGE_OFFSET_FLAGS: u8 = 0x0F;
/// The two minimum flags, bits 0 and 2. Each direction's maximum flag is the bit above.
const RANGE_MIN_OFFSET_FLAGS: u8 = 0x05;

/// What E-EDID reserves in the four rate bytes and the maximum pixel clock byte (VESA E-EDID
/// A.2 Table 3.26).
const RANGE_RESERVED: u8 = 0x00;

/// The maximum pixel clock byte that some readers take as not given.
const RANGE_PIXEL_CLOCK_FFH: u8 = 0xFF;

/// What an offset flag adds to its rate, in Hz or kHz (VESA E-EDID A.2 Table 3.26).
const RANGE_RATE_OFFSET: u16 = 255;

/// Where the Display Range Limits values are: the four rates, then the maximum pixel clock
/// in units of 10 MHz (VESA E-EDID A.2 Table 3.26).
const RANGE_MIN_V_RATE: usize = 5;
const RANGE_MAX_V_RATE: usize = 6;
const RANGE_MIN_H_RATE: usize = 7;
const RANGE_MAX_H_RATE: usize = 8;
const RANGE_MAX_PIXEL_CLOCK: usize = 9;

/// The Display Product Name descriptor's tag (VESA E-EDID A.2 §3.10.3.4).
const TAG_PRODUCT_NAME: u8 = 0xFC;

/// The Color Point Data descriptor's tag (VESA E-EDID A.2 §3.10.3.5).
const TAG_COLOR_POINT: u8 = 0xFB;

/// The Color Management Data descriptor's tag (VESA E-EDID A.2 §3.10.3.7).
const TAG_COLOR_MANAGEMENT: u8 = 0xF9;

/// The only Color Management Data version, byte 5 (VESA E-EDID A.2 Table 3.34).
const COLOR_MANAGEMENT_VERSION: u8 = 0x03;

/// Whether `descriptor` is a display descriptor with `tag`; byte 4 is not checked.
fn is_display_descriptor(descriptor: &[u8], tag: u8) -> bool {
    descriptor[..DESCRIPTOR_TAG] == DISPLAY_DESCRIPTOR_PREFIX && descriptor[DESCRIPTOR_TAG] == tag
}

/// Whether `descriptor` is a display descriptor with `tag`, its reserved byte 4 and
/// `version` in byte 5.
fn is_versioned_descriptor(descriptor: &[u8], tag: u8, version: u8) -> bool {
    is_display_descriptor(descriptor, tag)
        && descriptor[DESCRIPTOR_BYTE_4] == RESERVED
        && descriptor[DESCRIPTOR_VERSION] == version
}

/// Decodes the non-mode-producing monitor descriptor slots (offsets 0x36, 0x48, 0x5A, 0x6C).
///
/// Populates scalar and fixed-array fields: manufacturer white points (`0xFB`), serial number
/// (`0xFF`), unspecified text (`0xFE`), color management data (`0xF9`), display name (`0xFC`),
/// and monitor range limits (`0xFD`).
///
/// Mode-producing descriptors (`0xF7`, `0xF8`, `0xFA`) are handled by [`decode_descriptors_modes`].
pub(super) fn decode_descriptors_meta(
    base: &[u8; 128],
    caps: &mut DisplayCapabilities,
    options: &DecodeOptions,
) {
    let mut unspecified_slot = 0usize;
    for i in 0..4 {
        let offset = 0x36 + (i * 18);
        debug_assert!(
            offset + 18 <= 128,
            "descriptor slot {i} at offset {offset:#04x} would exceed the 128-byte base block"
        );
        let descriptor = &base[offset..offset + 18];

        // Additional White Point Descriptor: tag 0xFB
        // Contains up to two white point entries at byte offsets 5 and 12.
        // Each entry: index (1), lsb (1), x_msb (1), y_msb (1), gamma (1). Index 0 = unused.
        if is_display_descriptor(descriptor, TAG_COLOR_POINT) {
            for (slot, &entry_off) in [5usize, 12usize].iter().enumerate() {
                let index = descriptor[entry_off];
                if index == 0 {
                    continue;
                }
                let lsb = descriptor[entry_off + 1];
                let x_raw = ((descriptor[entry_off + 2] as u16) << 2) | ((lsb >> 2) & 0x03) as u16;
                let y_raw = ((descriptor[entry_off + 3] as u16) << 2) | (lsb & 0x03) as u16;
                caps.white_points[slot] = Some(WhitePoint {
                    index,
                    chromaticity: ChromaticityPoint { x_raw, y_raw },
                    gamma: DisplayGamma::from_edid_byte(descriptor[entry_off + 4]),
                });
            }
        }

        // Serial Number Descriptor: tag 0xFF
        if is_display_descriptor(descriptor, TAG_SERIAL_NUMBER) {
            let mut bytes = [0u8; 13];
            bytes.copy_from_slice(&descriptor[DESCRIPTOR_STRING]);
            let ms = MonitorString(bytes);
            if !ms.as_str().is_empty() {
                caps.serial_number_string = Some(ms);
            }
        }

        // Unspecified ASCII Text Descriptor: tag 0xFE
        if is_display_descriptor(descriptor, TAG_ALPHANUMERIC_STRING) && unspecified_slot < 4 {
            let mut bytes = [0u8; 13];
            bytes.copy_from_slice(&descriptor[DESCRIPTOR_STRING]);
            let ms = MonitorString(bytes);
            if !ms.as_str().is_empty() {
                caps.unspecified_text[unspecified_slot] = Some(ms);
            }
            unspecified_slot += 1;
        }

        // Color Management Data: tag 0xF9
        // Byte 5 = version (must be 0x03). Bytes 6-17: three pairs of (a3 LSB, a3 MSB, a2 LSB, a2 MSB)
        // for red, green, blue in that order.
        if is_versioned_descriptor(descriptor, TAG_COLOR_MANAGEMENT, COLOR_MANAGEMENT_VERSION) {
            caps.color_management = Some(ColorManagementData {
                red: DcmChannel {
                    a3: ((descriptor[7] as u16) << 8) | (descriptor[6] as u16),
                    a2: ((descriptor[9] as u16) << 8) | (descriptor[8] as u16),
                },
                green: DcmChannel {
                    a3: ((descriptor[11] as u16) << 8) | (descriptor[10] as u16),
                    a2: ((descriptor[13] as u16) << 8) | (descriptor[12] as u16),
                },
                blue: DcmChannel {
                    a3: ((descriptor[15] as u16) << 8) | (descriptor[14] as u16),
                    a2: ((descriptor[17] as u16) << 8) | (descriptor[16] as u16),
                },
            });
        }

        // Monitor Name Descriptor: tag 0xFC
        if is_display_descriptor(descriptor, TAG_PRODUCT_NAME) {
            let mut bytes = [0u8; 13];
            bytes.copy_from_slice(&descriptor[DESCRIPTOR_STRING]);
            let ms = MonitorString(bytes);
            if !ms.as_str().is_empty() {
                caps.display_name = Some(ms);
            }
        }

        // Monitor Range Limits: tag 0xFD. Each applied offset flag adds 255 to its rate.
        if is_display_descriptor(descriptor, TAG_RANGE_LIMITS) {
            let Some([min_v, max_v, min_h, max_h]) = decoded_range_rates(base, descriptor, options)
            else {
                continue; // the options drop this descriptor
            };
            caps.min_v_rate = min_v;
            caps.max_v_rate = max_v;
            caps.min_h_rate_khz = min_h;
            caps.max_h_rate_khz = max_h;
            let clock = descriptor[RANGE_MAX_PIXEL_CLOCK];
            let given = match clock {
                RANGE_RESERVED => {
                    options.range_limit_zero_pixel_clock == RangeLimitZeroPixelClock::AsWritten
                }
                RANGE_PIXEL_CLOCK_FFH => {
                    options.range_limit_ff_pixel_clock == RangeLimitFfPixelClock::AsWritten
                }
                _ => true,
            };
            caps.max_pixel_clock_mhz = given.then(|| u16::from(clock) * 10);
            caps.timing_formula = decode_timing_formula(descriptor);
        }
    }
}

/// Whether `base` is older than EDID 1.4, which added the range limits rate offset flags:
/// its version (byte 18) and revision (byte 19), compared together.
fn predates_edid_1_4(base: &[u8; 128]) -> bool {
    (base[18], base[19]) < (1, 4)
}

/// Whether the range limits rate offset flags are read in `base`'s EDID version.
fn reads_range_offsets(base: &[u8; 128], setting: RangeLimitOffsets) -> bool {
    match setting {
        RangeLimitOffsets::FromEdid14 => !predates_edid_1_4(base),
        RangeLimitOffsets::AnyVersion => true,
        RangeLimitOffsets::Never => false,
    }
}

/// The minimum flags in `flags` whose maximum's flag is clear, which is reserved.
fn lone_min_offsets(flags: u8) -> u8 {
    flags & !(flags >> 1) & RANGE_MIN_OFFSET_FLAGS
}

/// The rate offset flags of a range limits `descriptor` in `base` that `options` apply, or
/// `None` where they drop the descriptor.
fn applied_range_offsets(
    base: &[u8; 128],
    descriptor: &[u8],
    options: &DecodeOptions,
) -> Option<u8> {
    if !reads_range_offsets(base, options.range_limit_offsets) {
        return Some(0);
    }
    let flags = descriptor[DESCRIPTOR_BYTE_4] & RANGE_OFFSET_FLAGS;
    let lone = lone_min_offsets(flags);
    if lone == 0 {
        return Some(flags);
    }
    match options.range_limit_lone_min_offset {
        RangeLimitLoneMinOffset::Ignore => Some(flags & !lone),
        RangeLimitLoneMinOffset::Apply => Some(flags),
        RangeLimitLoneMinOffset::DropDescriptor => None,
    }
}

/// Whether one of the four rate bytes of a range limits `descriptor` is 0, which is reserved
/// whatever its offset flag says.
fn has_zero_rate(descriptor: &[u8]) -> bool {
    descriptor[RANGE_MIN_V_RATE..=RANGE_MAX_H_RATE].contains(&RANGE_RESERVED)
}

/// The four rates of a range limits `descriptor`, minimum and maximum vertical then
/// horizontal, with the offset flags in `offsets` added and a byte of 0 as `zero` reads it.
fn range_limit_rates(descriptor: &[u8], offsets: u8, zero: RangeLimitZeroRate) -> [Option<u16>; 4] {
    [
        (RANGE_MIN_V_RATE, RANGE_MIN_V_OFFSET),
        (RANGE_MAX_V_RATE, RANGE_MAX_V_OFFSET),
        (RANGE_MIN_H_RATE, RANGE_MIN_H_OFFSET),
        (RANGE_MAX_H_RATE, RANGE_MAX_H_OFFSET),
    ]
    .map(|(byte, flag)| {
        let given = descriptor[byte] != RANGE_RESERVED || zero == RangeLimitZeroRate::AsWritten;
        let offset = if offsets & flag != 0 {
            RANGE_RATE_OFFSET
        } else {
            0
        };
        given.then(|| u16::from(descriptor[byte]) + offset)
    })
}

/// Whether a minimum of `rates`, as [`range_limit_rates`] orders them, is above its maximum.
fn has_inverted_range([min_v, max_v, min_h, max_h]: [Option<u16>; 4]) -> bool {
    let inverted = |min: Option<u16>, max| min.zip(max).is_some_and(|(min, max)| min > max);
    inverted(min_v, max_v) || inverted(min_h, max_h)
}

/// The rates `options` decode from a range limits `descriptor` in `base`, or `None` where
/// they drop the descriptor.
fn decoded_range_rates(
    base: &[u8; 128],
    descriptor: &[u8],
    options: &DecodeOptions,
) -> Option<[Option<u16>; 4]> {
    let offsets = applied_range_offsets(base, descriptor, options)?;
    let zero = options.range_limit_zero_rate;
    if zero == RangeLimitZeroRate::DropDescriptor && has_zero_rate(descriptor) {
        return None;
    }
    let rates = range_limit_rates(descriptor, offsets, zero);
    let drop_inverted =
        options.range_limit_inverted_range == RangeLimitInvertedRange::DropDescriptor;
    (!(drop_inverted && has_inverted_range(rates))).then_some(rates)
}

/// Reports what is wrong in the base block's range limits: offset flags in an EDID older than
/// 1.4 and a minimum's flag without its maximum's where they are not applied, a rate or
/// maximum pixel clock byte of 0 that is not given as written, and a minimum above its
/// maximum.
pub(super) fn range_limit_warnings(
    base: &[u8; 128],
    options: &DecodeOptions,
    warn: &mut dyn FnMut(EdidWarning),
) {
    let read = reads_range_offsets(base, options.range_limit_offsets);
    for descriptor in base[0x36..0x7E].chunks_exact(18) {
        if !is_display_descriptor(descriptor, TAG_RANGE_LIMITS) {
            continue;
        }
        let flags = descriptor[DESCRIPTOR_BYTE_4] & RANGE_OFFSET_FLAGS;
        if !read && flags != 0 && predates_edid_1_4(base) {
            warn(EdidWarning::RangeLimitOffsetsBeforeEdid14);
        }
        if read
            && lone_min_offsets(flags) != 0
            && options.range_limit_lone_min_offset != RangeLimitLoneMinOffset::Apply
        {
            warn(EdidWarning::RangeLimitMinOffsetWithoutMax);
        }
        if has_zero_rate(descriptor)
            && options.range_limit_zero_rate != RangeLimitZeroRate::AsWritten
        {
            warn(EdidWarning::RangeLimitZeroRate);
        }
        if descriptor[RANGE_MAX_PIXEL_CLOCK] == RANGE_RESERVED
            && options.range_limit_zero_pixel_clock != RangeLimitZeroPixelClock::AsWritten
        {
            warn(EdidWarning::RangeLimitZeroPixelClock);
        }
        // Judged for a descriptor the options drop too, as the warnings above are; one
        // dropped for a lone minimum flag is read with that flag left off.
        let offsets = applied_range_offsets(base, descriptor, options)
            .unwrap_or(flags & !lone_min_offsets(flags));
        let rates = range_limit_rates(descriptor, offsets, options.range_limit_zero_rate);
        if has_inverted_range(rates) {
            warn(EdidWarning::RangeLimitMinAboveMax);
        }
    }
}

/// The Established Timings III descriptor's tag, byte 3 (VESA E-EDID A.2 §3.10.3.9).
const TAG_ESTABLISHED_III: u8 = 0xF7;

/// The only Established Timings III revision, byte 5 (VESA E-EDID A.2 §3.10.3.9).
const ESTABLISHED_III_REVISION: u8 = 0x0A;

/// The Established Timings III timing bits, descriptor bytes 6–11 (VESA E-EDID A.2 Table
/// 3.36), read with [`EstablishedIiiTimings::from_bytes`].
const ESTABLISHED_III_TIMINGS: core::ops::Range<usize> = 6..12;

/// The CVT 3 Byte Code descriptor's tag, byte 3 (VESA E-EDID A.2 §3.10.3.8).
const TAG_CVT_3_BYTE: u8 = 0xF8;

/// The only CVT 3 Byte Code descriptor version, byte 5 (VESA E-EDID A.2 §3.10.3.8).
const CVT_3_BYTE_VERSION: u8 = 0x01;

/// The bytes of a CVT 3 Byte Code descriptor code #2–#4 that is not defined (VESA E-EDID A.2
/// Table 3.35, "If not defined then enter (00 00 00)h").
const CVT_3_BYTE_UNDEFINED: [u8; 3] = [0x00; 3];

/// Byte 0 of a CVT 3 Byte Code descriptor code that VESA E-EDID A.2 Table 3.35 reserves: the
/// 8 least significant bits of its lines value, "00h is Reserved: Do not use".
const CVT_3_BYTE_RESERVED_LINES: u8 = 0x00;

/// Whether code `index` (0–3) of a CVT 3 Byte Code descriptor is unused, as `rule` reads it.
fn cvt_code_is_unused(code: &[u8], index: usize, rule: Cvt3ByteUnused) -> bool {
    match rule {
        Cvt3ByteUnused::AllZeroAfterFirst => index > 0 && code == CVT_3_BYTE_UNDEFINED,
        Cvt3ByteUnused::AllZero => code == CVT_3_BYTE_UNDEFINED,
        Cvt3ByteUnused::FirstByteZero => code[0] == CVT_3_BYTE_RESERVED_LINES,
    }
}

/// A CVT 3 Byte Code descriptor's four codes, bytes 6–17, three bytes each (VESA E-EDID A.2
/// §3.10.3.8, Table 3.35); the third byte read with [`CvtRates::from_byte`].
const CVT_3_BYTE_CODES: core::ops::Range<usize> = 6..18;

/// The Standard Timing Identifier descriptor's tag, byte 3 (VESA E-EDID A.2 §3.10.3.6).
const TAG_STANDARD_TIMINGS: u8 = 0xFA;

/// A Standard Timing Identifier descriptor's six codes, bytes 5–16, two bytes each (VESA
/// E-EDID A.2 §3.10.3.6).
const STANDARD_TIMING_CODES: core::ops::Range<usize> = 5..17;

/// Records the timing bit sets of the display descriptor in `slot` (0–3) of the base block
/// into `bits`, as read: an Established Timings III descriptor's bytes 6–11, and the third
/// byte of each code of a CVT 3 Byte Code descriptor that is not unused
/// (`options.cvt_3_byte_unused`). A descriptor is one by its tag and revision, as
/// [`decode_descriptor_modes`] recognises it; whether its bits are decoded into modes
/// (`established_iii_version`, `cvt_3_byte_codes`) does not change the record.
pub(super) fn record_descriptor_timing_bits(
    base: &[u8; 128],
    slot: usize,
    bits: &mut BaseTimingBits,
    options: &DecodeOptions,
) {
    let offset = 0x36 + (slot * 18);
    let descriptor = &base[offset..offset + 18];
    if is_versioned_descriptor(descriptor, TAG_ESTABLISHED_III, ESTABLISHED_III_REVISION) {
        let bytes: [u8; 6] = descriptor[ESTABLISHED_III_TIMINGS]
            .try_into()
            .expect("an 18-byte descriptor holds bytes 6–11");
        bits.established_iii[slot] = Some(EstablishedIiiTimings::from_bytes(bytes));
    }
    if is_versioned_descriptor(descriptor, TAG_CVT_3_BYTE, CVT_3_BYTE_VERSION) {
        let codes = descriptor[CVT_3_BYTE_CODES].chunks_exact(3);
        for (index, (record, code)) in bits.cvt[slot].iter_mut().zip(codes).enumerate() {
            if !cvt_code_is_unused(code, index, options.cvt_3_byte_unused) {
                *record = Some(CvtRates::from_byte(code[2]));
            }
        }
    }
}

/// Decodes the modes of the display descriptor in `slot` (0–3) of the base block:
/// Established Timings III (`0xF7`), CVT 3-Byte Code (`0xF8`), and Additional Standard
/// Timing (`0xFA`). A descriptor of any other type gives none.
///
/// Non-mode-producing descriptor types are handled by [`decode_descriptors_meta`].
///
/// An Established Timings III descriptor is read in every EDID version, or only from EDID 1.1
/// or 1.4 when `env.options.established_iii_version` is `FromEdid11` or `FromEdid14`.
pub(super) fn decode_descriptor_modes(
    base: &[u8; 128],
    slot: usize,
    sink: &mut dyn ModeSink,
    env: DecodeEnv,
) {
    // EDID version (byte 18) and revision (byte 19), compared together.
    let version = (base[18], base[19]);
    let read_et3 = match env.options.established_iii_version {
        EstablishedIiiVersion::FromEdid11 => version >= (1, 1),
        EstablishedIiiVersion::FromEdid14 => version >= (1, 4),
        EstablishedIiiVersion::AnyVersion => true,
    };
    let offset = 0x36 + (slot * 18);
    let descriptor = &base[offset..offset + 18];

    // Established Timings III Descriptor: each set bit is its DMT mode, sourced by the
    // slot and the bit.
    if read_et3
        && is_versioned_descriptor(descriptor, TAG_ESTABLISHED_III, ESTABLISHED_III_REVISION)
    {
        let bytes: [u8; 6] = descriptor[ESTABLISHED_III_TIMINGS]
            .try_into()
            .expect("an 18-byte descriptor holds bytes 6–11");
        for timing in EstablishedIiiTimings::from_bytes(bytes).timings() {
            // Every Table 3.36 timing is in the DMT table (`every_et3_bit_is_a_dmt_entry`).
            if let Some(mode) = dmt_to_mode(timing.dmt_id()) {
                let slot = slot as u8; // 0–3
                sink.push_mode(mode.with_source(ModeSource::EstablishedIii { slot, timing }));
            }
        }
    }

    // CVT 3 Byte Code Descriptor: up to four codes, each sourced by the slot, its
    // position (0–3) and the rate bit. Which are unused is `cvt_3_byte_unused`'s; a code
    // read with the reserved lines byte warns, whether or not it is decoded.
    if is_versioned_descriptor(descriptor, TAG_CVT_3_BYTE, CVT_3_BYTE_VERSION) {
        let place = DescriptorPlace::Descriptor { slot: slot as u8 };
        let codes = descriptor[CVT_3_BYTE_CODES].chunks_exact(3);
        for (index, code) in (0u8..).zip(codes) {
            let (b0, b1, b2) = (code[0], code[1], code[2]);

            if cvt_code_is_unused(code, usize::from(index), env.options.cvt_3_byte_unused) {
                continue;
            }
            if b0 == CVT_3_BYTE_RESERVED_LINES {
                sink.push_warning(EdidWarning::Cvt3ByteReservedLines {
                    slot: slot as u8,
                    index,
                });
            }
            if env.options.cvt_3_byte_codes == Cvt3ByteCodes::Ignore {
                continue;
            }

            // Reconstruct vertical addressable lines:
            // stored = (VAdd / 2) - 1  →  VAdd = (stored + 1) * 2
            let lines_raw = (((b1 as u16) & 0xF0) << 4) | (b0 as u16);
            let v_add = (lines_raw + 1) * 2;

            // HAdd = 8 * floor((VAdd * AR) / 8)
            let h_add = {
                let v = v_add as u32;
                let h = match super::timings::cvt_3_byte_aspect_bits(b1) {
                    0b00 => v * 4 / 3,   // 4:3
                    0b01 => v * 16 / 9,  // 16:9
                    0b10 => v * 16 / 10, // 16:10
                    _ => v * 15 / 9,     // 15:9
                };
                ((h / 8) * 8) as u16
            };

            // The third byte's supported rates (Table 3.35), one declaration each. `VideoMode`
            // has no blanking flag, so 60 Hz and 60 Hz reduced blanking give the same mode;
            // their sources (`rate`) tell them apart.
            for rate in CvtRates::from_byte(b2).rates() {
                let mode = VideoMode::new(h_add, v_add, rate.refresh_hz(), false)
                    .with_picture_aspect(PictureAspect::from_cvt_code_bits(
                        super::timings::cvt_3_byte_aspect_bits(b1),
                    ));
                sink.push_mode(mode.with_source(ModeSource::Cvt3Byte { place, index, rate }));
            }
        }
    }

    // Standard Timing Identifier descriptor: each code sourced by the slot and its
    // position (0–5).
    if is_display_descriptor(descriptor, TAG_STANDARD_TIMINGS) {
        let place = Some(DescriptorPlace::Descriptor { slot: slot as u8 });
        let codes = descriptor[STANDARD_TIMING_CODES].chunks_exact(2);
        for (index, code) in (0u8..).zip(codes) {
            let (b1, b2) = (code[0], code[1]);
            if let Some(mode) = super::timings::decode_standard_timing_entry(
                b1,
                b2,
                version,
                super::timings::monitor_supports_reduced_blanking(base, &env),
                &env.options,
            ) {
                let source = super::timings::standard_source(place, index, [b1, b2]);
                sink.push_mode(mode.with_source(source));
            }
        }
    }
}

#[cfg(test)]
#[cfg(any(feature = "alloc", feature = "std"))]
mod tests {
    use crate::capabilities::base::BaseBlockHandler;
    use crate::capabilities::base::timings::dmt_mode_without_source;
    use crate::model::capabilities::{
        BaseTimingBits, CvtRate, DisplayCapabilities, DmtId, EstablishedIiiTiming, ModeSource,
        VideoMode,
    };
    use alloc::vec;

    /// DMT `id`'s mode as the Established Timings III descriptor in `slot` declares it. The
    /// timing is found by its DMT ID, unique in Table 3.36, so the bit's address is left to
    /// the test's own bytes.
    fn et3(slot: u8, id: u16) -> VideoMode {
        let timing = EstablishedIiiTiming::ALL
            .into_iter()
            .find(|t| t.dmt_id().get() == id)
            .expect("a Table 3.36 DMT ID");
        dmt_mode_without_source(DmtId::new(id))
            .unwrap()
            .with_source(ModeSource::EstablishedIii { slot, timing })
    }

    /// The source of the code at `index` in an FAh descriptor in slot 0, `dmt_id` being the
    /// DMT ID DMT 1.13 Table 2-1 gives its code.
    fn standard_in_slot_0(index: u8, dmt_id: Option<u16>) -> ModeSource {
        ModeSource::Standard {
            place: Some(crate::model::capabilities::DescriptorPlace::Descriptor { slot: 0 }),
            index,
            dmt_id: dmt_id.map(crate::model::capabilities::DmtId::new),
        }
    }
    use crate::model::color::{ChromaticityPoint, DisplayGamma};
    use crate::model::diagnostics::EdidWarning;
    use crate::model::extension::ExtensionHandler;
    use crate::model::prelude::Vec;

    /// Established Timings III: each bit is a DMT entry (VESA E-EDID A.2 §3.10.3.9, Table
    /// 3.36), reduced blanking included where the table marks it "(RB)": (byte, bit mask, DMT
    /// ID). Transcribed from the standard independently of display-types'
    /// `EstablishedIiiTiming::dmt_id`, which the decoder uses.
    const ET3_DMT_IDS: &[(usize, u8, u16)] = &[
        // Byte 6
        (6, 0x80, 0x01), // 640 × 350 @ 85 Hz
        (6, 0x40, 0x02), // 640 × 400 @ 85 Hz
        (6, 0x20, 0x03), // 720 × 400 @ 85 Hz
        (6, 0x10, 0x07), // 640 × 480 @ 85 Hz
        (6, 0x08, 0x0E), // 848 × 480 @ 60 Hz
        (6, 0x04, 0x0C), // 800 × 600 @ 85 Hz
        (6, 0x02, 0x13), // 1024 × 768 @ 85 Hz
        (6, 0x01, 0x15), // 1152 × 864 @ 75 Hz
        // Byte 7
        (7, 0x80, 0x16), // 1280 × 768 @ 60 Hz (RB)
        (7, 0x40, 0x17), // 1280 × 768 @ 60 Hz
        (7, 0x20, 0x18), // 1280 × 768 @ 75 Hz
        (7, 0x10, 0x19), // 1280 × 768 @ 85 Hz
        (7, 0x08, 0x20), // 1280 × 960 @ 60 Hz
        (7, 0x04, 0x21), // 1280 × 960 @ 85 Hz
        (7, 0x02, 0x23), // 1280 × 1024 @ 60 Hz
        (7, 0x01, 0x25), // 1280 × 1024 @ 85 Hz
        // Byte 8
        (8, 0x80, 0x27), // 1360 × 768 @ 60 Hz
        (8, 0x40, 0x2E), // 1440 × 900 @ 60 Hz (RB)
        (8, 0x20, 0x2F), // 1440 × 900 @ 60 Hz
        (8, 0x10, 0x30), // 1440 × 900 @ 75 Hz
        (8, 0x08, 0x31), // 1440 × 900 @ 85 Hz
        (8, 0x04, 0x29), // 1400 × 1050 @ 60 Hz (RB)
        (8, 0x02, 0x2A), // 1400 × 1050 @ 60 Hz
        (8, 0x01, 0x2B), // 1400 × 1050 @ 75 Hz
        // Byte 9
        (9, 0x80, 0x2C), // 1400 × 1050 @ 85 Hz
        (9, 0x40, 0x39), // 1680 × 1050 @ 60 Hz (RB)
        (9, 0x20, 0x3A), // 1680 × 1050 @ 60 Hz
        (9, 0x10, 0x3B), // 1680 × 1050 @ 75 Hz
        (9, 0x08, 0x3C), // 1680 × 1050 @ 85 Hz
        (9, 0x04, 0x33), // 1600 × 1200 @ 60 Hz
        (9, 0x02, 0x34), // 1600 × 1200 @ 65 Hz
        (9, 0x01, 0x35), // 1600 × 1200 @ 70 Hz
        // Byte 10
        (10, 0x80, 0x36), // 1600 × 1200 @ 75 Hz
        (10, 0x40, 0x37), // 1600 × 1200 @ 85 Hz
        (10, 0x20, 0x3E), // 1792 × 1344 @ 60 Hz
        (10, 0x10, 0x3F), // 1792 × 1344 @ 75 Hz
        (10, 0x08, 0x41), // 1856 × 1392 @ 60 Hz
        (10, 0x04, 0x42), // 1856 × 1392 @ 75 Hz
        (10, 0x02, 0x44), // 1920 × 1200 @ 60 Hz (RB)
        (10, 0x01, 0x45), // 1920 × 1200 @ 60 Hz
        // Byte 11 (bits 3-0 reserved)
        (11, 0x80, 0x46), // 1920 × 1200 @ 75 Hz
        (11, 0x40, 0x47), // 1920 × 1200 @ 85 Hz
        (11, 0x20, 0x49), // 1920 × 1440 @ 60 Hz
        (11, 0x10, 0x4A), // 1920 × 1440 @ 75 Hz
    ];

    #[test]
    fn test_additional_white_point() {
        let mut base = [0u8; 128];

        // 0xFB descriptor at 0x36: two white point entries
        base[0x36..0x3A].copy_from_slice(&[0x00, 0x00, 0x00, 0xFB]);
        base[0x3A] = 0x00; // reserved

        // Entry 1 at offset 5 (0x3B): index=1, lsb=0x05 (x[1:0]=1, y[1:0]=1), x_msb=80, y_msb=84, gamma=120
        base[0x3B] = 1; // index
        base[0x3C] = 0x05; // lsb: bits 3-2 = 01 (x), bits 1-0 = 01 (y)
        base[0x3D] = 80; // x MSB → x_raw = 80*4+1 = 321
        base[0x3E] = 84; // y MSB → y_raw = 84*4+1 = 337
        base[0x3F] = 120; // gamma = 2.20

        // Entry 2 at offset 12 (0x42): index=2, unused gamma (0xFF)
        base[0x42] = 2;
        base[0x43] = 0x00;
        base[0x44] = 96; // x_raw = 384
        base[0x45] = 32; // y_raw = 128
        base[0x46] = 0xFF; // gamma undefined

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert!(caps.white_points[0].is_some());
        assert!(caps.white_points[1].is_some());
        assert_eq!(caps.white_points[0].unwrap().index, 1);
        assert_eq!(
            caps.white_points[0].unwrap().chromaticity,
            ChromaticityPoint {
                x_raw: 321,
                y_raw: 337
            }
        );
        assert_eq!(
            caps.white_points[0].unwrap().gamma,
            DisplayGamma::from_edid_byte(120)
        );
        assert_eq!(caps.white_points[1].unwrap().index, 2);
        assert_eq!(
            caps.white_points[1].unwrap().chromaticity,
            ChromaticityPoint {
                x_raw: 384,
                y_raw: 128
            }
        );
        assert_eq!(caps.white_points[1].unwrap().gamma, None);
    }

    #[test]
    fn test_unspecified_text_descriptor() {
        let mut base = [0u8; 128];

        // Two 0xFE descriptors in slots 0 and 1
        base[0x36..0x3A].copy_from_slice(&[0x00, 0x00, 0x00, 0xFE]);
        base[0x3A] = 0x00;
        base[0x3B..0x3F].copy_from_slice(b"ABCD");
        base[0x3F] = 0x0A;
        for b in &mut base[0x40..0x48] {
            *b = 0x20;
        }

        base[0x48..0x4C].copy_from_slice(&[0x00, 0x00, 0x00, 0xFE]);
        base[0x4C] = 0x00;
        base[0x4D..0x51].copy_from_slice(b"EFGH");
        base[0x51] = 0x0A;
        for b in &mut base[0x52..0x5A] {
            *b = 0x20;
        }

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.unspecified_text[0].as_deref(), Some("ABCD"));
        assert_eq!(caps.unspecified_text[1].as_deref(), Some("EFGH"));
        assert!(caps.unspecified_text[2].is_none());
        assert!(caps.unspecified_text[3].is_none());
    }

    #[test]
    fn test_serial_number_descriptor() {
        let mut base = [0u8; 128];

        // Serial number descriptor at 0x36: "SN12345678"
        base[0x36..0x3A].copy_from_slice(&[0x00, 0x00, 0x00, 0xFF]);
        base[0x3A] = 0x00; // reserved
        base[0x3B..0x3F].copy_from_slice(b"SN12");
        base[0x3F..0x43].copy_from_slice(b"3456");
        base[0x43] = 0x0A; // newline terminator
        for b in &mut base[0x44..0x48] {
            *b = 0x20;
        }

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());
        assert_eq!(caps.serial_number_string.as_deref(), Some("SN123456"));
    }

    #[test]
    fn test_established_timings_iii() {
        let mut base = [0u8; 128];

        base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00]);
        base[0x3B] = 0x0A; // revision

        // Byte 6: set 1024x768@85 (bit 1) and 1152x864@75 (bit 0)
        base[0x3C] = 0x03;
        // Byte 7: set 1280x1024@60 (bit 1)
        base[0x3D] = 0x02;
        // Byte 9: set 1600x1200@60 (bit 2)
        base[0x3F] = 0x04;

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        let expected: Vec<VideoMode> = [0x13, 0x15, 0x23, 0x33]
            .into_iter()
            .map(|id| et3(0, id))
            .collect();
        assert_eq!(caps.supported_modes(), expected);
    }

    #[test]
    fn et3_source_names_its_descriptor_slot() {
        let mut base = [0u8; 128];
        let slot_2 = 0x36 + 2 * 18;
        base[slot_2..slot_2 + 5].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00]);
        base[slot_2 + 5] = 0x0A;
        base[slot_2 + 6] = 0x02; // 1024x768@85, DMT 0x13

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());
        assert_eq!(caps.supported_modes(), [et3(2, 0x13)]);
    }

    #[test]
    fn every_et3_bit_is_a_dmt_entry() {
        assert_eq!(ET3_DMT_IDS.len(), 44);
        for &(byte, mask, id) in ET3_DMT_IDS {
            let mut base = [0u8; 128];
            base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00]);
            base[0x3B] = 0x0A;
            base[0x36 + byte] = mask;
            let mut caps = DisplayCapabilities::default();
            BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());
            assert_eq!(caps.supported_modes(), [et3(0, id)], "DMT 0x{id:02X}");
        }
    }

    #[test]
    fn et3_can_be_read_from_edid_1_4_only() {
        use crate::model::options::{DecodeEnv, DecodeOptions, EstablishedIiiVersion};
        let mut base = [0u8; 128];
        base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00]);
        base[0x3B] = 0x0A;
        base[0x3C] = 0x02; // 1024x768@85, DMT 0x13
        base[18] = 1;
        let decode = |base: &[u8; 128], setting| {
            let mut caps = DisplayCapabilities::default();
            let options = DecodeOptions::new().with_established_iii_version(setting);
            super::decode_descriptor_modes(
                base,
                0,
                &mut caps,
                DecodeEnv::new(options, Default::default()),
            );
            caps.supported_modes().to_vec()
        };
        let dmt_0x13 = et3(0, 0x13);
        for revision in [3, 4] {
            base[19] = revision;
            assert_eq!(
                decode(&base, EstablishedIiiVersion::AnyVersion),
                core::slice::from_ref(&dmt_0x13),
                "1.{revision}"
            );
        }
        base[19] = 3;
        assert_eq!(
            decode(&base, EstablishedIiiVersion::FromEdid14),
            &[] as &[VideoMode]
        );
        assert_eq!(
            decode(&base, EstablishedIiiVersion::FromEdid11),
            core::slice::from_ref(&dmt_0x13)
        );
        base[19] = 0;
        assert_eq!(
            decode(&base, EstablishedIiiVersion::FromEdid11),
            &[] as &[VideoMode]
        );
        assert_eq!(
            decode(&base, EstablishedIiiVersion::AnyVersion),
            core::slice::from_ref(&dmt_0x13)
        );
        base[19] = 4;
        assert_eq!(
            decode(&base, EstablishedIiiVersion::FromEdid14),
            core::slice::from_ref(&dmt_0x13)
        );
    }

    /// VESA E-EDID A.2 Table 3.36, transcribed from the standard independently of
    /// `ET3_DMT_IDS`: (byte, bit mask, width, height, rate, reduced blanking).
    const TABLE_3_36: &[(usize, u8, u16, u16, u32, bool)] = &[
        (6, 0x80, 640, 350, 85, false),
        (6, 0x40, 640, 400, 85, false),
        (6, 0x20, 720, 400, 85, false),
        (6, 0x10, 640, 480, 85, false),
        (6, 0x08, 848, 480, 60, false),
        (6, 0x04, 800, 600, 85, false),
        (6, 0x02, 1024, 768, 85, false),
        (6, 0x01, 1152, 864, 75, false),
        (7, 0x80, 1280, 768, 60, true),
        (7, 0x40, 1280, 768, 60, false),
        (7, 0x20, 1280, 768, 75, false),
        (7, 0x10, 1280, 768, 85, false),
        (7, 0x08, 1280, 960, 60, false),
        (7, 0x04, 1280, 960, 85, false),
        (7, 0x02, 1280, 1024, 60, false),
        (7, 0x01, 1280, 1024, 85, false),
        (8, 0x80, 1360, 768, 60, false),
        (8, 0x40, 1440, 900, 60, true),
        (8, 0x20, 1440, 900, 60, false),
        (8, 0x10, 1440, 900, 75, false),
        (8, 0x08, 1440, 900, 85, false),
        (8, 0x04, 1400, 1050, 60, true),
        (8, 0x02, 1400, 1050, 60, false),
        (8, 0x01, 1400, 1050, 75, false),
        (9, 0x80, 1400, 1050, 85, false),
        (9, 0x40, 1680, 1050, 60, true),
        (9, 0x20, 1680, 1050, 60, false),
        (9, 0x10, 1680, 1050, 75, false),
        (9, 0x08, 1680, 1050, 85, false),
        (9, 0x04, 1600, 1200, 60, false),
        (9, 0x02, 1600, 1200, 65, false),
        (9, 0x01, 1600, 1200, 70, false),
        (10, 0x80, 1600, 1200, 75, false),
        (10, 0x40, 1600, 1200, 85, false),
        (10, 0x20, 1792, 1344, 60, false),
        (10, 0x10, 1792, 1344, 75, false),
        (10, 0x08, 1856, 1392, 60, false),
        (10, 0x04, 1856, 1392, 75, false),
        (10, 0x02, 1920, 1200, 60, true),
        (10, 0x01, 1920, 1200, 60, false),
        (11, 0x80, 1920, 1200, 75, false),
        (11, 0x40, 1920, 1200, 85, false),
        (11, 0x20, 1920, 1440, 60, false),
        (11, 0x10, 1920, 1440, 75, false),
    ];

    #[test]
    fn every_et3_bit_decodes_to_its_table_3_36_mode() {
        // Every defined bit is listed once: bytes 6–10 whole, byte 11 bits 7–4.
        let mut seen = [0u8; 12];
        for &(byte, mask, ..) in TABLE_3_36 {
            assert_eq!(
                seen[byte] & mask,
                0,
                "byte {byte} bit {mask:#04x} listed twice"
            );
            seen[byte] |= mask;
        }
        assert_eq!(seen[6..], [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xF0]);

        for &(byte, mask, w, h, rate, rb) in TABLE_3_36 {
            let mut base = [0u8; 128];
            base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00]);
            base[0x3B] = 0x0A;
            base[0x36 + byte] = mask;
            let mut caps = DisplayCapabilities::default();
            BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());
            assert_eq!(
                caps.supported_modes().len(),
                1,
                "byte {byte} bit {mask:#04x}"
            );
            let mode = &caps.supported_modes()[0];
            let at = (byte, mask);
            assert_eq!((mode.width, mode.height), (w, h), "{at:?}");
            assert_eq!(
                mode.refresh_rate.map(|r| r.rounded_hz()),
                Some(rate),
                "{at:?}"
            );
            assert!(mode.pixel_clock_khz.is_some(), "{at:?}");
            assert!(
                matches!(
                    mode.source,
                    Some(ModeSource::EstablishedIii { slot: 0, .. })
                ),
                "{at:?}"
            );
            // DMT's reduced-blanking timings (CVT-RB) have 160 blanking pixels; none of
            // the normal-blanking timings in this table does.
            assert_eq!(mode.h_blank == Some(160), rb, "{at:?}");
        }
    }

    #[test]
    fn et3_keeps_reduced_blanking_apart() {
        let mut base = [0u8; 128];
        base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00]);
        base[0x3B] = 0x0A;
        base[0x36 + 10] = 0x02 | 0x01; // 1920x1200@60 RB and 1920x1200@60

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.supported_modes(), [et3(0, 0x44), et3(0, 0x45)]);
    }

    #[test]
    fn test_additional_standard_timings() {
        let mut base = [0u8; 128];

        // 0xFA descriptor at 0x36 with two valid entries and four unused (0x01 0x01)
        base[0x36..0x3A].copy_from_slice(&[0x00, 0x00, 0x00, 0xFA]);
        base[0x3A] = 0x00; // reserved
        // 1920x1080@60: b1 = 1920/8 - 31 = 209, b2 = 16:9 (3<<6) | 0
        base[0x3B] = 209;
        base[0x3C] = 0xC0;
        // 1280x720@60: b1 = 1280/8 - 31 = 129, b2 = 16:9 (3<<6) | 0
        base[0x3D] = 129;
        base[0x3E] = 0xC0;
        // remaining 4 entries unused
        for i in 0..4 {
            base[0x3F + (i * 2)] = 0x01;
            base[0x40 + (i * 2)] = 0x01;
        }

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        // Both codes are DMT's (0x52 and 0x55), so both carry its timing; each is sourced by
        // the descriptor's slot and its position, with the code's DMT ID.
        for (index, id) in [(0, 0x52), (1, 0x55)] {
            let expected = dmt_mode_without_source(DmtId::new(id))
                .unwrap()
                .with_picture_aspect(display_types::PictureAspect::R16_9)
                .with_source(standard_in_slot_0(index, Some(id)));
            assert!(
                caps.supported_modes().contains(&expected),
                "DMT ID {id:#04x}"
            );
        }
    }

    #[test]
    fn an_fa_descriptor_reads_dmt_codes_and_aspect_00_as_the_base_block_does_before_edid_1_3() {
        let mut base = [0u8; 128];
        base[0x12] = 1;
        base[0x13] = 2;
        base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFA, 0x00]);
        base[0x3B..0x47].fill(0x01);
        // 81 00: DMT 0x1C's code, so 1280 x 800 @ 60 in EDID 1.2 too. 81 0A: aspect 00 at
        // 70 Hz, which DMT does not list, 1:1 before EDID 1.3.
        base[0x3B..0x3F].copy_from_slice(&[0x81, 0x00, 0x81, 0x0A]);

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        let dmt_0x1c = dmt_mode_without_source(DmtId::new(0x1C))
            .unwrap()
            .with_picture_aspect(display_types::PictureAspect::R16_10)
            .with_source(standard_in_slot_0(0, Some(0x1C)));
        // 81 0A is no DMT code: no DMT ID on the source.
        let one_to_one = VideoMode::new(1280, 1280, 70u32, false)
            .with_picture_aspect(display_types::PictureAspect::R1_1)
            .with_source(standard_in_slot_0(1, None));
        assert!(caps.supported_modes().contains(&dmt_0x1c));
        assert!(caps.supported_modes().contains(&one_to_one));
        assert_eq!(caps.supported_modes().len(), 2);
    }

    #[test]
    fn test_range_limits_offset_flags() {
        use crate::model::timing::TimingFormula;

        let mut base = [0u8; 128];
        base[18] = 1;
        base[19] = 4; // the offsets are read from EDID 1.4
        // 0xFD descriptor at 0x36
        // Byte 4 = 0x0B = 0b00001011: max_v+255, min_v+255, max_h+255, min_h not offset
        base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, 0x0B]);
        base[0x3B] = 10; // min_v stored = 10 → 10 + 255 = 265 Hz
        base[0x3C] = 20; // max_v stored = 20 → 20 + 255 = 275 Hz
        base[0x3D] = 30; // min_h stored = 30 → no offset = 30 kHz
        base[0x3E] = 40; // max_h stored = 40 → 40 + 255 = 295 kHz
        base[0x3F] = 60; // max pixel clock = 600 MHz
        base[0x40] = 0x01; // byte 10: RangeLimitsOnly

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.min_v_rate, Some(265));
        assert_eq!(caps.max_v_rate, Some(275));
        assert_eq!(caps.min_h_rate_khz, Some(30));
        assert_eq!(caps.max_h_rate_khz, Some(295));
        assert_eq!(caps.max_pixel_clock_mhz, Some(600));
        assert_eq!(caps.timing_formula, Some(TimingFormula::RangeLimitsOnly));
    }

    /// Which EDID versions each setting applies the offset flags in, and when flags left
    /// unapplied are reported.
    #[test]
    fn test_range_limit_offsets_by_version_and_setting() {
        use crate::model::diagnostics::EdidWarning;
        use crate::model::options::{DecodeOptions, RangeLimitOffsets};

        // [min_v, max_v, min_h, max_h] as stored, and with 255 added to each.
        let stored = [Some(10), Some(20), Some(30), Some(40)];
        let offset = [Some(265), Some(275), Some(285), Some(295)];
        let cases = [
            (RangeLimitOffsets::FromEdid14, 3, 0x0F, stored, true),
            (RangeLimitOffsets::FromEdid14, 4, 0x0F, offset, false),
            (RangeLimitOffsets::AnyVersion, 3, 0x0F, offset, false),
            (RangeLimitOffsets::AnyVersion, 4, 0x0F, offset, false),
            (RangeLimitOffsets::Never, 3, 0x0F, stored, true),
            (RangeLimitOffsets::Never, 4, 0x0F, stored, false),
            // No flags, or only byte 4's reserved bits: nothing is left unapplied.
            (RangeLimitOffsets::FromEdid14, 3, 0x00, stored, false),
            (RangeLimitOffsets::FromEdid14, 3, 0xF0, stored, false),
        ];
        for (setting, revision, flags, rates, warned) in cases {
            let mut base = [0u8; 128];
            base[18] = 1;
            base[19] = revision;
            // In the last of the four descriptor slots.
            base[0x6C..0x71].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, flags]);
            // The four rates and a maximum pixel clock.
            base[0x71..0x76].copy_from_slice(&[10, 20, 30, 40, 60]);
            let options = DecodeOptions::new().with_range_limit_offsets(setting);
            let case = alloc::format!("{setting:?}, EDID 1.{revision}, flags {flags:#04x}");

            let mut caps = DisplayCapabilities::default();
            super::decode_descriptors_meta(&base, &mut caps, &options);
            assert_eq!(
                [
                    caps.min_v_rate,
                    caps.max_v_rate,
                    caps.min_h_rate_khz,
                    caps.max_h_rate_khz
                ],
                rates,
                "{case}"
            );

            let mut warnings = alloc::vec::Vec::new();
            super::range_limit_warnings(&base, &options, &mut |w| warnings.push(w));
            let expected: &[EdidWarning] = if warned {
                &[EdidWarning::RangeLimitOffsetsBeforeEdid14]
            } else {
                &[]
            };
            assert_eq!(warnings, expected, "{case}");
        }
    }

    /// What each setting does with a minimum offset flag whose maximum's is clear, and when
    /// it is reported. Flags that are not read at all are reported for the version only.
    #[test]
    fn test_range_limit_lone_min_offset() {
        use crate::model::diagnostics::EdidWarning::{
            self, RangeLimitMinAboveMax as Inverted, RangeLimitMinOffsetWithoutMax as LoneMin,
            RangeLimitOffsetsBeforeEdid14 as TooOld,
        };
        use crate::model::options::DecodeOptions;
        use crate::model::options::RangeLimitLoneMinOffset::{Apply, DropDescriptor, Ignore};
        use crate::model::options::RangeLimitOffsets::{AnyVersion, FromEdid14};

        // [min_v, max_v, min_h, max_h]; `None` for a dropped descriptor.
        type Expected = Option<[u16; 4]>;
        let plain: Expected = Some([10, 20, 30, 40]);
        let cases: &[(_, _, u8, u8, Expected, &[EdidWarning])] = &[
            // Bit 0 alone is the vertical minimum's, bit 2 alone the horizontal's.
            (FromEdid14, Ignore, 4, 0x01, plain, &[LoneMin]),
            (FromEdid14, Ignore, 4, 0x04, plain, &[LoneMin]),
            (FromEdid14, Ignore, 4, 0x05, plain, &[LoneMin]),
            // The other direction's flags are applied all the same.
            (
                FromEdid14,
                Ignore,
                4,
                0x0D,
                Some([10, 20, 285, 295]),
                &[LoneMin],
            ),
            (
                FromEdid14,
                Ignore,
                4,
                0x07,
                Some([265, 275, 30, 40]),
                &[LoneMin],
            ),
            // Applying both gives inverted ranges, which is reported.
            (
                FromEdid14,
                Apply,
                4,
                0x05,
                Some([265, 20, 285, 40]),
                &[Inverted],
            ),
            (FromEdid14, DropDescriptor, 4, 0x01, None, &[LoneMin]),
            (FromEdid14, DropDescriptor, 4, 0x04, None, &[LoneMin]),
            // A maximum's flag alone, and both flags, are defined.
            (FromEdid14, Ignore, 4, 0x0A, Some([10, 275, 30, 295]), &[]),
            (
                FromEdid14,
                DropDescriptor,
                4,
                0x0F,
                Some([265, 275, 285, 295]),
                &[],
            ),
            (FromEdid14, DropDescriptor, 3, 0x01, plain, &[TooOld]),
            (AnyVersion, Ignore, 3, 0x01, plain, &[LoneMin]),
        ];
        for &(offsets, lone, revision, flags, rates, warned) in cases {
            let mut base = [0u8; 128];
            base[18] = 1;
            base[19] = revision;
            base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, flags]);
            // The four rates, a maximum pixel clock and "range limits only".
            base[0x3B..0x41].copy_from_slice(&[10, 20, 30, 40, 60, 0x01]);
            let options = DecodeOptions::new()
                .with_range_limit_offsets(offsets)
                .with_range_limit_lone_min_offset(lone);
            let case = alloc::format!("{offsets:?}, {lone:?}, EDID 1.{revision}, {flags:#04x}");

            let mut caps = DisplayCapabilities::default();
            super::decode_descriptors_meta(&base, &mut caps, &options);
            let [min_v, max_v, min_h, max_h] = rates.map_or([None; 4], |r| r.map(Some));
            assert_eq!(caps.min_v_rate, min_v, "{case}");
            assert_eq!(caps.max_v_rate, max_v, "{case}");
            assert_eq!(caps.min_h_rate_khz, min_h, "{case}");
            assert_eq!(caps.max_h_rate_khz, max_h, "{case}");
            // A dropped descriptor gives nothing else either.
            assert_eq!(caps.max_pixel_clock_mhz, rates.map(|_| 600), "{case}");
            assert_eq!(caps.timing_formula.is_some(), rates.is_some(), "{case}");

            let mut warnings = alloc::vec::Vec::new();
            super::range_limit_warnings(&base, &options, &mut |w| warnings.push(w));
            assert_eq!(warnings, warned, "{case}");
        }
    }

    /// A minimum above its maximum, vertical or horizontal, as decoded: offsets added, and a
    /// byte of 0 counted only where it is a rate.
    #[test]
    fn test_range_limit_inverted_range() {
        use crate::model::diagnostics::EdidWarning::{self, RangeLimitMinAboveMax as Inverted};
        use crate::model::options::DecodeOptions;
        use crate::model::options::RangeLimitInvertedRange::{
            self, AsWritten as Keep, DropDescriptor,
        };
        use crate::model::options::RangeLimitZeroRate::{self, AsWritten, NotIndicated};

        // An EDID 1.4 descriptor with these rates and offset flags: the rates decoded, or
        // `None` if the descriptor was dropped, and the warnings.
        let decode = |inverted: RangeLimitInvertedRange,
                      zero: RangeLimitZeroRate,
                      bytes: [u8; 4],
                      flags: u8| {
            let mut base = [0u8; 128];
            base[18] = 1;
            base[19] = 4;
            base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, flags]);
            base[0x3B..0x3F].copy_from_slice(&bytes);
            base[0x3F..0x41].copy_from_slice(&[60, 0x01]);
            let options = DecodeOptions::new()
                .with_range_limit_inverted_range(inverted)
                .with_range_limit_zero_rate(zero);
            let mut caps = DisplayCapabilities::default();
            super::decode_descriptors_meta(&base, &mut caps, &options);
            let mut warnings: alloc::vec::Vec<EdidWarning> = alloc::vec::Vec::new();
            super::range_limit_warnings(&base, &options, &mut |w| warnings.push(w));
            let rates = caps.max_pixel_clock_mhz.map(|_| {
                [
                    caps.min_v_rate,
                    caps.max_v_rate,
                    caps.min_h_rate_khz,
                    caps.max_h_rate_khz,
                ]
            });
            (rates, warnings)
        };
        let some = |rates: [u16; 4]| Some(rates.map(Some));

        // Vertical and horizontal, each alone. Equal ends are a range.
        for bytes in [[61, 60, 30, 80], [50, 75, 81, 80]] {
            let (rates, warnings) = decode(Keep, NotIndicated, bytes, 0x00);
            assert_eq!(rates, some(bytes.map(u16::from)), "{bytes:?}");
            assert_eq!(warnings, [Inverted], "{bytes:?}");

            let (rates, warnings) = decode(DropDescriptor, NotIndicated, bytes, 0x00);
            assert_eq!(rates, None, "{bytes:?}");
            assert_eq!(warnings, [Inverted], "{bytes:?}");
        }
        let (rates, warnings) = decode(DropDescriptor, NotIndicated, [60, 60, 80, 80], 0x00);
        assert_eq!(rates, some([60, 60, 80, 80]));
        assert_eq!(warnings, []);

        // Reported for a descriptor dropped for a lone minimum flag too, read without that
        // flag and with the others: 90 to 30 kHz is inverted, and with the horizontal
        // maximum's offset (bit 3) it is 90 to 285, which is not.
        let lone_vertical_min: [(u8, &[EdidWarning]); 2] = [
            (
                0x01,
                &[EdidWarning::RangeLimitMinOffsetWithoutMax, Inverted],
            ),
            (0x09, &[EdidWarning::RangeLimitMinOffsetWithoutMax]),
        ];
        for (flags, expected) in lone_vertical_min {
            let mut base = [0u8; 128];
            base[18] = 1;
            base[19] = 4;
            base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, flags]);
            base[0x3B..0x41].copy_from_slice(&[10, 20, 90, 30, 60, 0x01]);
            let options = DecodeOptions::new().with_range_limit_lone_min_offset(
                crate::model::options::RangeLimitLoneMinOffset::DropDescriptor,
            );
            let mut warnings = alloc::vec::Vec::new();
            super::range_limit_warnings(&base, &options, &mut |w| warnings.push(w));
            assert_eq!(warnings, expected, "{flags:#04x}");
        }

        // The offsets count: 100 Hz above 30 Hz + 255 is a range.
        let (rates, warnings) = decode(DropDescriptor, NotIndicated, [100, 30, 30, 80], 0x02);
        assert_eq!(rates, some([100, 285, 30, 80]));
        assert_eq!(warnings, []);

        // A maximum of 0 is below the minimum only where it is a rate.
        let (rates, warnings) = decode(DropDescriptor, NotIndicated, [50, 0, 30, 80], 0x00);
        assert_eq!(rates, Some([Some(50), None, Some(30), Some(80)]));
        assert_eq!(warnings, [EdidWarning::RangeLimitZeroRate]);
        let (rates, warnings) = decode(Keep, AsWritten, [50, 0, 30, 80], 0x00);
        assert_eq!(rates, some([50, 0, 30, 80]));
        assert_eq!(warnings, [Inverted]);
    }

    /// What each setting does with a rate byte of 0, in each of the four rates, with its
    /// offset flag and without, and that nothing happens without one.
    #[test]
    fn test_range_limit_zero_rate() {
        use crate::model::diagnostics::EdidWarning::{
            RangeLimitMinAboveMax as Inverted, RangeLimitZeroRate as ZeroRate,
        };
        use crate::model::options::DecodeOptions;
        use crate::model::options::RangeLimitZeroRate::{
            self, AsWritten, DropDescriptor, NotIndicated,
        };

        // Decodes an EDID 1.4 range limits descriptor with these rates, offset flags and
        // maximum pixel clock byte.
        let decode = |setting: RangeLimitZeroRate, bytes: [u8; 4], flags: u8, clock: u8| {
            let mut base = [0u8; 128];
            base[18] = 1;
            base[19] = 4;
            base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, flags]);
            base[0x3B..0x3F].copy_from_slice(&bytes);
            base[0x3F..0x41].copy_from_slice(&[clock, 0x01]);
            let options = DecodeOptions::new().with_range_limit_zero_rate(setting);
            let mut caps = DisplayCapabilities::default();
            super::decode_descriptors_meta(&base, &mut caps, &options);
            let mut warnings = alloc::vec::Vec::new();
            super::range_limit_warnings(&base, &options, &mut |w| warnings.push(w));
            (caps, warnings)
        };
        let rates = |caps: &DisplayCapabilities| {
            [
                caps.min_v_rate,
                caps.max_v_rate,
                caps.min_h_rate_khz,
                caps.max_h_rate_khz,
            ]
        };

        for zero in 0..4 {
            for (flags, offset) in [(0x00, 0), (0x0F, 255)] {
                let mut bytes = [10, 20, 30, 40];
                bytes[zero] = 0;
                let written = bytes.map(|b| Some(u16::from(b) + offset));
                let case = alloc::format!("rate {zero}, flags {flags:#04x}");

                let (caps, warnings) = decode(NotIndicated, bytes, flags, 60);
                let mut expected = written;
                expected[zero] = None;
                assert_eq!(rates(&caps), expected, "{case}");
                assert_eq!(caps.max_pixel_clock_mhz, Some(600), "{case}");
                assert_eq!(warnings, [ZeroRate], "{case}");

                let (caps, warnings) = decode(AsWritten, bytes, flags, 60);
                assert_eq!(rates(&caps), written, "{case}");
                // A maximum of 0 taken as a rate (255 with its offset) is below its minimum.
                let inverted: &[_] = if zero % 2 == 1 { &[Inverted] } else { &[] };
                assert_eq!(warnings, inverted, "{case}");

                let (caps, warnings) = decode(DropDescriptor, bytes, flags, 60);
                assert_eq!(rates(&caps), [None; 4], "{case}");
                assert_eq!(caps.max_pixel_clock_mhz, None, "{case}");
                assert!(caps.timing_formula.is_none(), "{case}");
                assert_eq!(warnings, [ZeroRate], "{case}");
            }
        }

        // The maximum pixel clock byte and the offset flags byte are not rates.
        let (caps, warnings) = decode(DropDescriptor, [10, 20, 30, 40], 0x00, 0);
        assert_eq!(rates(&caps), [Some(10), Some(20), Some(30), Some(40)]);
        assert_eq!(
            warnings,
            [crate::model::diagnostics::EdidWarning::RangeLimitZeroPixelClock]
        );
    }

    /// A maximum pixel clock byte of FFh under each setting, and FEh under neither's effect;
    /// nothing is reported.
    #[test]
    fn test_range_limit_ff_pixel_clock() {
        use crate::model::options::DecodeOptions;
        use crate::model::options::RangeLimitFfPixelClock::{AsWritten, NotIndicated};

        for (setting, byte, clock) in [
            (AsWritten, 0xFF, Some(2550)),
            (NotIndicated, 0xFF, None),
            (AsWritten, 0xFE, Some(2540)),
            (NotIndicated, 0xFE, Some(2540)),
        ] {
            let mut base = [0u8; 128];
            base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, 0x00]);
            base[0x3B..0x41].copy_from_slice(&[10, 20, 30, 40, byte, 0x01]);
            let options = DecodeOptions::new().with_range_limit_ff_pixel_clock(setting);

            let mut caps = DisplayCapabilities::default();
            super::decode_descriptors_meta(&base, &mut caps, &options);
            assert_eq!(caps.max_pixel_clock_mhz, clock, "{setting:?}, {byte:#04x}");

            let mut warnings = alloc::vec::Vec::new();
            super::range_limit_warnings(&base, &options, &mut |w| warnings.push(w));
            assert_eq!(warnings, [], "{setting:?}, {byte:#04x}");
        }
    }

    /// A maximum pixel clock byte of 0 under each setting; the rates are decoded either way.
    #[test]
    fn test_range_limit_zero_pixel_clock() {
        use crate::model::diagnostics::EdidWarning::RangeLimitZeroPixelClock as ZeroClock;
        use crate::model::options::DecodeOptions;
        use crate::model::options::RangeLimitZeroPixelClock::{AsWritten, NotIndicated};

        for (setting, byte, clock, warned) in [
            (NotIndicated, 0, None, true),
            (NotIndicated, 1, Some(10), false),
            (AsWritten, 0, Some(0), false),
            (AsWritten, 1, Some(10), false),
        ] {
            let mut base = [0u8; 128];
            base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, 0x00]);
            base[0x3B..0x41].copy_from_slice(&[10, 20, 30, 40, byte, 0x01]);
            let options = DecodeOptions::new().with_range_limit_zero_pixel_clock(setting);

            let mut caps = DisplayCapabilities::default();
            super::decode_descriptors_meta(&base, &mut caps, &options);
            assert_eq!(caps.max_pixel_clock_mhz, clock, "{setting:?}, {byte}");
            assert_eq!(caps.min_v_rate, Some(10), "{setting:?}, {byte}");

            let mut warnings = alloc::vec::Vec::new();
            super::range_limit_warnings(&base, &options, &mut |w| warnings.push(w));
            let expected: &[_] = if warned { &[ZeroClock] } else { &[] };
            assert_eq!(warnings, expected, "{setting:?}, {byte}");
        }
    }

    /// A descriptor that a setting drops still gets every warning, the ones another rule
    /// would raise included, and in each of the four descriptor slots.
    #[test]
    fn test_range_limit_warnings_of_a_dropped_descriptor_in_every_slot() {
        use crate::model::diagnostics::EdidWarning::{
            RangeLimitMinAboveMax, RangeLimitMinOffsetWithoutMax, RangeLimitZeroPixelClock,
            RangeLimitZeroRate as ZeroRate,
        };
        use crate::model::options::{
            DecodeOptions, RangeLimitInvertedRange, RangeLimitLoneMinOffset, RangeLimitZeroRate,
        };

        let drops = [
            DecodeOptions::new()
                .with_range_limit_lone_min_offset(RangeLimitLoneMinOffset::DropDescriptor),
            DecodeOptions::new().with_range_limit_zero_rate(RangeLimitZeroRate::DropDescriptor),
            DecodeOptions::new()
                .with_range_limit_inverted_range(RangeLimitInvertedRange::DropDescriptor),
        ];
        for offset in [0x36, 0x48, 0x5A, 0x6C] {
            // A lone vertical minimum flag, 50 to 40 Hz, a horizontal minimum of 0 and a
            // pixel clock byte of 0.
            let mut base = [0u8; 128];
            base[18] = 1;
            base[19] = 4;
            base[offset..offset + 5].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, 0x01]);
            base[offset + 5..offset + 11].copy_from_slice(&[50, 40, 0, 80, 0, 0x01]);
            for options in &drops {
                let mut caps = DisplayCapabilities::default();
                super::decode_descriptors_meta(&base, &mut caps, options);
                assert_eq!(caps.max_v_rate, None, "{offset:#04x}, {options:?}");
                assert!(caps.timing_formula.is_none(), "{offset:#04x}, {options:?}");

                let mut warnings = alloc::vec::Vec::new();
                super::range_limit_warnings(&base, options, &mut |w| warnings.push(w));
                assert_eq!(
                    warnings,
                    [
                        RangeLimitMinOffsetWithoutMax,
                        ZeroRate,
                        RangeLimitZeroPixelClock,
                        RangeLimitMinAboveMax,
                    ],
                    "{offset:#04x}, {options:?}"
                );
            }
        }
    }

    #[test]
    fn test_range_limits_secondary_gtf() {
        use crate::model::timing::{GtfSecondaryParams, TimingFormula};

        let mut base = [0u8; 128];
        base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, 0x00]);
        base[0x3B] = 48; // VMin
        base[0x3C] = 120; // VMax
        base[0x3D] = 30; // HMin
        base[0x3E] = 230; // HMax
        base[0x3F] = 60; // max pixel clock = 600 MHz
        base[0x40] = 0x02; // byte 10: SecondaryGtf
        base[0x41] = 0x00; // byte 11: reserved
        base[0x42] = 55; // byte 12: start_freq = 55 * 2 = 110 kHz
        base[0x43] = 68; // byte 13: C = 68 / 2 = 34
        base[0x44] = 0x58; // byte 14: M LSB (600 = 0x0258)
        base[0x45] = 0x02; // byte 15: M MSB
        base[0x46] = 128; // byte 16: K = 128
        base[0x47] = 40; // byte 17: J = 40 / 2 = 20

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(
            caps.timing_formula,
            Some(TimingFormula::SecondaryGtf(GtfSecondaryParams {
                start_freq_khz: 110,
                c: 34,
                m: 600,
                k: 128,
                j: 20,
            }))
        );
    }

    #[test]
    fn test_range_limits_cvt() {
        use crate::model::timing::{
            CvtAspectRatio, CvtAspectRatios, CvtScaling, CvtSupportParams, TimingFormula,
        };

        let mut base = [0u8; 128];
        base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, 0x00]);
        base[0x3B] = 48; // VMin
        base[0x3C] = 120; // VMax
        base[0x3D] = 30; // HMin
        base[0x3E] = 230; // HMax
        base[0x3F] = 60; // max pixel clock = 600 MHz
        base[0x40] = 0x04; // byte 10: CVT

        // byte 11: version 1.1
        base[0x41] = 0x11;
        // byte 12: pixel_clock_adjust = 4 (bits 7-2 = 0b000001_00 = 0x04),
        //          max_h_active_pixels MSBs = 0b01 → 1 × 256 = 256 contribution
        // bits 7-2 = 0b000001 → 0x04; bits 1-0 = 0b01 → byte value = 0x05
        base[0x42] = (4 << 2) | 0x01; // = 0x11
        // byte 13: max_h_active_pixels LSB = 0x80 = 128 → total = 128 + 256 = 384 → × 8 = 3072
        base[0x43] = 0x80;
        // byte 14: supported aspect ratios — 4:3, 16:9, 16:10
        base[0x44] = CvtAspectRatios::R4_3.bits()
            | CvtAspectRatios::R16_9.bits()
            | CvtAspectRatios::R16_10.bits();
        // byte 15: preferred = 16:9 (0b001 << 5 = 0x20), standard blanking (0x08), no reduced
        base[0x45] = 0x20 | 0x08;
        // byte 16: scaling — horizontal stretch + vertical shrink
        base[0x46] = CvtScaling::HORIZONTAL_STRETCH.bits() | CvtScaling::VERTICAL_SHRINK.bits();
        // byte 17: preferred vertical rate = 60 Hz
        base[0x47] = 60;

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(
            caps.timing_formula,
            Some(TimingFormula::Cvt(CvtSupportParams {
                version: 0x11,
                pixel_clock_adjust: 4,
                max_h_active_pixels: Some(3072),
                supported_aspect_ratios: CvtAspectRatios::R4_3
                    | CvtAspectRatios::R16_9
                    | CvtAspectRatios::R16_10,
                preferred_aspect_ratio: Some(CvtAspectRatio::R16_9),
                standard_blanking: true,
                reduced_blanking: false,
                scaling: CvtScaling::HORIZONTAL_STRETCH | CvtScaling::VERTICAL_SHRINK,
                preferred_v_rate: Some(60),
            }))
        );
    }

    #[test]
    fn test_color_management_data() {
        use crate::model::color::{ColorManagementData, DcmChannel};

        let mut base = [0u8; 128];
        base[0x36..0x3C].copy_from_slice(&[0x00, 0x00, 0x00, 0xF9, 0x00, 0x03]);
        // Red:   a3 = 0x1234, a2 = 0x5678
        base[0x3C] = 0x34;
        base[0x3D] = 0x12; // red a3 LSB, MSB
        base[0x3E] = 0x78;
        base[0x3F] = 0x56; // red a2 LSB, MSB
        // Green: a3 = 0xABCD, a2 = 0xEF01
        base[0x40] = 0xCD;
        base[0x41] = 0xAB; // green a3
        base[0x42] = 0x01;
        base[0x43] = 0xEF; // green a2
        // Blue:  a3 = 0x0200, a2 = 0x0400
        base[0x44] = 0x00;
        base[0x45] = 0x02; // blue a3
        base[0x46] = 0x00;
        base[0x47] = 0x04; // blue a2

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(
            caps.color_management,
            Some(ColorManagementData {
                red: DcmChannel {
                    a3: 0x1234,
                    a2: 0x5678
                },
                green: DcmChannel {
                    a3: 0xABCD,
                    a2: 0xEF01
                },
                blue: DcmChannel {
                    a3: 0x0200,
                    a2: 0x0400
                },
            })
        );
    }

    #[test]
    fn test_color_management_wrong_version_ignored() {
        let mut base = [0u8; 128];
        // Version byte = 0x02 (reserved) — should not decode
        base[0x36..0x3C].copy_from_slice(&[0x00, 0x00, 0x00, 0xF9, 0x00, 0x02]);
        base[0x3C] = 0xFF;
        base[0x3D] = 0xFF;

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.color_management, None);
    }

    /// The descriptors with a version in byte 5 (Established Timings III, CVT 3 Byte Codes,
    /// Color Management Data) are read only with byte 4 `00h`; the others are read whatever
    /// byte 4 holds, as before (a serial number here).
    #[test]
    fn test_versioned_descriptors_need_byte_4_clear() {
        let mut base = [0u8; 128];
        // Slot 0: Established Timings III, 1152×864 @ 75 Hz, byte 4 set.
        base[0x36..0x3C].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x01, 0x0A]);
        base[0x3C] = 0x01;
        // Slot 1: a CVT code for 1920×1080 at 60 Hz, byte 4 set.
        base[0x48..0x4E].copy_from_slice(&[0x00, 0x00, 0x00, 0xF8, 0x01, 0x01]);
        base[0x4E..0x51].copy_from_slice(&[0x1B, 0x44, 0x08]);
        // Slot 2: Color Management Data, byte 4 set.
        base[0x5A..0x60].copy_from_slice(&[0x00, 0x00, 0x00, 0xF9, 0x01, 0x03]);
        base[0x60] = 0xFF;
        // Slot 3: a serial number, byte 4 set.
        base[0x6C..0x71].copy_from_slice(&[0x00, 0x00, 0x00, 0xFF, 0x01]);
        base[0x71..0x75].copy_from_slice(b"SN1\n");

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.supported_modes(), []);
        assert_eq!(caps.color_management, None);
        assert_eq!(caps.serial_number_string.as_deref(), Some("SN1"));
    }

    #[test]
    fn test_cvt_3_byte_code_descriptor() {
        let mut base = [0u8; 128];

        // 0xF8 descriptor at 0x36, version byte 0x01
        base[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xF8, 0x00]);
        base[0x3B] = 0x01; // version

        // Entry 0: 1920x1080 @ 60 Hz preferred, 16:9
        // lines_raw = 1080/2 - 1 = 539 = 0x21B
        // b0 = 0x1B, b1 = (0x200>>4) | AR(16:9=0b01<<2) = 0x20|0x04 = 0x24
        // b2: 60 Hz (0x08) and 60 Hz reduced blanking (0x01)
        base[0x3C] = 0x1B;
        base[0x3D] = 0x24;
        base[0x3E] = 0x08 | 0x01;

        // Entry 1: 1280x720 @ 50 Hz, 16:9
        // lines_raw = 720/2 - 1 = 359 = 0x167
        // b0 = 0x67, b1 = (0x100>>4) | 0x04 = 0x10|0x04 = 0x14
        // b2: 50 Hz bit = 0x10
        base[0x3F] = 0x67;
        base[0x40] = 0x14;
        base[0x41] = 0x10;

        // Entries 2-3: unused (b0 = 0)

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        use crate::model::capabilities::{CvtRate, DescriptorPlace};
        let cvt = |index, rate| ModeSource::Cvt3Byte {
            place: DescriptorPlace::Descriptor { slot: 0 },
            index,
            rate,
        };
        // Each rate is sourced by the code's position and its bit, bit 4 to 0: 60 Hz and
        // 60 Hz RB are two declarations with one `VideoMode`, kept apart by the bit.
        assert_eq!(
            caps.supported_modes(),
            [
                VideoMode::new(1920, 1080, 60u32, false)
                    .with_picture_aspect(display_types::PictureAspect::R16_9)
                    .with_source(cvt(0, CvtRate::At60)),
                VideoMode::new(1920, 1080, 60u32, false)
                    .with_picture_aspect(display_types::PictureAspect::R16_9)
                    .with_source(cvt(0, CvtRate::At60Rb)),
                VideoMode::new(1280, 720, 50u32, false)
                    .with_picture_aspect(display_types::PictureAspect::R16_9)
                    .with_source(cvt(1, CvtRate::At50)),
            ]
        );
    }

    #[test]
    fn a_cvt_3_byte_code_states_the_aspect_of_its_bits() {
        // 600 lines (raw 0x12B), 60 Hz, the four aspect values: 4:3, 16:9, 16:10 and 15:9.
        let base = base_with_cvt_codes([
            [0x2B, 0x10, 0x08],
            [0x2B, 0x14, 0x08],
            [0x2B, 0x18, 0x08],
            [0x2B, 0x1C, 0x08],
        ]);
        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());
        let got: Vec<_> = caps
            .supported_modes()
            .iter()
            .map(|m| (m.width, m.height, m.picture_aspect))
            .collect();
        assert_eq!(
            got,
            [
                (800, 600, Some(display_types::PictureAspect::R4_3)),
                (1064, 600, Some(display_types::PictureAspect::R16_9)),
                (960, 600, Some(display_types::PictureAspect::R16_10)),
                (1000, 600, Some(display_types::PictureAspect::R15_9)),
            ]
        );
    }

    /// A base block whose slot 0 is a CVT 3 Byte Code descriptor holding `codes`.
    fn base_with_cvt_codes(codes: [[u8; 3]; 4]) -> [u8; 128] {
        let mut base = [0u8; 128];
        base[0x36..0x3C].copy_from_slice(&[0x00, 0x00, 0x00, 0xF8, 0x00, 0x01]);
        for (i, code) in codes.iter().enumerate() {
            base[0x3C + 3 * i..0x3F + 3 * i].copy_from_slice(code);
        }
        base
    }

    /// Decodes slot 0 under `options`: the modes' (code, rate) pairs, the codes recorded in
    /// `timing_bits`, and the codes `Cvt3ByteReservedLines` names.
    fn cvt_under(
        base: &[u8; 128],
        options: crate::model::options::DecodeOptions,
    ) -> (Vec<(u8, CvtRate)>, [bool; 4], Vec<u8>) {
        use crate::model::options::{DecodeEnv, EdidFacts};
        let mut caps = DisplayCapabilities::default();
        super::decode_descriptor_modes(
            base,
            0,
            &mut caps,
            DecodeEnv::new(options, EdidFacts::default()),
        );
        let mut bits = BaseTimingBits::new(
            crate::model::capabilities::EstablishedTimings::from_bytes([0; 3]),
        );
        super::record_descriptor_timing_bits(base, 0, &mut bits, &options);
        let modes = caps
            .supported_modes()
            .iter()
            .map(|m| match m.source {
                Some(ModeSource::Cvt3Byte { index, rate, .. }) => (index, rate),
                other => panic!("not a CVT source: {other:?}"),
            })
            .collect();
        let reserved = caps
            .warnings()
            .iter()
            .filter_map(|w| match (**w).downcast_ref::<EdidWarning>() {
                Some(EdidWarning::Cvt3ByteReservedLines { slot: 0, index }) => Some(*index),
                _ => None,
            })
            .collect();
        (modes, bits.cvt[0].map(|c| c.is_some()), reserved)
    }

    /// Which codes are unused follows `cvt_3_byte_unused`: by default the standard's (codes
    /// #2–#4 of `00 00 00`), Linux's (any `00 00 00`) and NVIDIA's (byte 0 `00h`) as
    /// settings; a code read with byte 0 `00h` warns.
    #[test]
    fn cvt_3_byte_unused_codes_follow_the_setting() {
        use crate::model::options::{Cvt3ByteUnused, DecodeOptions};
        // #1 `00 00 00`; #2 byte 0 `00h`, 514 lines (lines value 100h), 4:3, 60 Hz;
        // #3 `00 00 00`; #4 1280x720, 16:9, 50 Hz.
        let base = base_with_cvt_codes([
            [0x00, 0x00, 0x00],
            [0x00, 0x10, 0x08],
            [0x00, 0x00, 0x00],
            [0x67, 0x14, 0x10],
        ]);
        let under = |rule| cvt_under(&base, DecodeOptions::new().with_cvt_3_byte_unused(rule));

        // The standard: #1 is read (no rates, so no mode) and warns, #2 is read and warns.
        let standard = (
            vec![(1, CvtRate::At60), (3, CvtRate::At50)],
            [true, true, false, true],
            vec![0, 1],
        );
        assert_eq!(cvt_under(&base, DecodeOptions::new()), standard);
        assert_eq!(under(Cvt3ByteUnused::AllZeroAfterFirst), standard);
        // Linux: #1 unused too.
        assert_eq!(
            under(Cvt3ByteUnused::AllZero),
            (
                vec![(1, CvtRate::At60), (3, CvtRate::At50)],
                [false, true, false, true],
                vec![1]
            )
        );
        // NVIDIA: every code whose byte 0 is `00h` is unused, so nothing warns.
        assert_eq!(
            under(Cvt3ByteUnused::FirstByteZero),
            (
                vec![(3, CvtRate::At50)],
                [false, false, false, true],
                vec![]
            )
        );

        // The 514-line code is 680x514 (8 × floor(514 × 4 ÷ 3 ÷ 8)).
        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());
        assert_eq!(
            (
                caps.supported_modes()[0].width,
                caps.supported_modes()[0].height
            ),
            (680, 514)
        );
    }

    /// `cvt_3_byte_codes: Ignore` decodes no mode from the codes, and changes neither the
    /// record nor the warnings.
    #[test]
    fn cvt_3_byte_codes_ignore_decodes_no_mode() {
        use crate::model::options::{Cvt3ByteCodes, DecodeOptions};
        let base =
            base_with_cvt_codes([[0x1B, 0x24, 0x09], [0x00, 0x10, 0x08], [0x00; 3], [0x00; 3]]);
        let read = cvt_under(&base, DecodeOptions::new());
        assert_eq!(read.0.len(), 3);
        let ignored = cvt_under(
            &base,
            DecodeOptions::new().with_cvt_3_byte_codes(Cvt3ByteCodes::Ignore),
        );
        assert_eq!(ignored, (vec![], read.1, read.2));
    }

    /// A CVT or Standard Timing Identifier descriptor in a slot other than the first is
    /// sourced by that slot.
    #[test]
    fn cvt_and_standard_timing_descriptors_are_sourced_by_their_slot() {
        use crate::model::capabilities::{CvtRate, DescriptorPlace, DmtId};
        let mut base = [0u8; 128];
        // Slot 2 (0x5A): a Standard Timing Identifier descriptor, 1920×1080 @ 60 Hz first,
        // the other five codes unused.
        base[0x5A..0x5F].copy_from_slice(&[0x00, 0x00, 0x00, 0xFA, 0x00]);
        base[0x5F..0x61].copy_from_slice(&[209, 0xC0]);
        base[0x61..0x6B].fill(0x01);
        // Slot 3 (0x6C): a CVT descriptor, 1280×720 @ 50 Hz first.
        base[0x6C..0x72].copy_from_slice(&[0x00, 0x00, 0x00, 0xF8, 0x00, 0x01]);
        base[0x72..0x75].copy_from_slice(&[0x67, 0x14, 0x10]);

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        let sources: Vec<_> = caps.supported_modes().iter().map(|m| m.source).collect();
        assert_eq!(
            sources,
            [
                Some(ModeSource::Standard {
                    place: Some(DescriptorPlace::Descriptor { slot: 2 }),
                    index: 0,
                    dmt_id: Some(DmtId::new(0x52)),
                }),
                Some(ModeSource::Cvt3Byte {
                    place: DescriptorPlace::Descriptor { slot: 3 },
                    index: 0,
                    rate: CvtRate::At50,
                }),
            ]
        );
    }
}
