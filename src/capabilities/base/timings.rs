use crate::model::capabilities::{
    DescriptorPlace, DisplayCapabilities, DmtId, DtdArea, EstablishedTiming, EstablishedTimings,
    ModeSink, ModeSource, RefreshRate, StereoMode, SyncDefinition, VideoMode,
};
use crate::model::diagnostics::EdidWarning;
use crate::model::options::{
    DecodeEnv, DecodeOptions, DtdAspectImageSize, DtdBorderPolicy, DtdBorderReading,
    DtdInterlacePolicy, DtdInterlaceReading, Established1152x870, EstablishedInterlaced,
    EstablishedNonDmt, FieldRule, InterlaceDecoding, InterlaceReading, InterlacedRateHalfLine,
    Scan, Standard248Pixels, Standard256Pixels, StandardAsciiSpaces, StandardAspect00,
    StandardDmtMatch, Vic39Dtd,
};
use display_types::PictureAspect;
use display_types::dmt::{dmt_id_from_std_code, dmt_to_mode};

/// The base block's Established Timings I & II, bytes 23h–25h (VESA E-EDID A.2 §3.8,
/// Table 3.18).
const ESTABLISHED_TIMINGS: usize = 0x23;

/// VESA DMT 1.13's ID for 1152 × 864 @ 75 Hz, which
/// [`Established1152x870::Dmt1152x864`] reads the 1152 × 870 @ 75 Hz bit as.
const DMT_1152X864_AT75: DmtId = DmtId::new(0x15);

/// The established timings bytes, 23h–25h, as read: every bit, the manufacturer bits
/// included.
pub(super) fn established_timing_bits(base: &[u8; 128]) -> EstablishedTimings {
    EstablishedTimings::from_bytes([
        base[ESTABLISHED_TIMINGS],
        base[ESTABLISHED_TIMINGS + 1],
        base[ESTABLISHED_TIMINGS + 2],
    ])
}

/// Decodes the established timings bitmap (bytes 23h–25h, 17 predefined modes), each set
/// bit a mode with the source [`ModeSource::Established`].
///
/// The bits are read with [`EstablishedTimings::from_bytes`]; byte 25h bits 6–0 are
/// manufacturer-specific and name no timing. Each timing's mode is
/// [`established_mode`]'s, which the options choose; the source is the bit, whatever they
/// choose.
pub(super) fn decode_established_timings(
    base: &[u8; 128],
    sink: &mut dyn ModeSink,
    env: DecodeEnv,
) {
    for timing in established_timing_bits(base).timings() {
        if let Some(mode) = established_mode(timing, env) {
            sink.push_mode(mode.with_source(ModeSource::Established { timing }));
        }
    }
}

/// The mode an established timing is decoded as; `None` when the options omit it.
///
/// The eleven timings that are VESA DMT entries ([`EstablishedTiming::dmt_id`]) are their
/// DMT mode, [`dmt_to_mode`]'s, with its timing: the ten VESA E-EDID A.2 Table 3.18 sources
/// to VESA, and 640 × 480 @ 60 Hz, which it sources to "IBM, VGA" and DMT lists as 0x04
/// (§3.8: the bits are "Factory Supported Modes of VESA DMT as well as other industry
/// de-facto timings"). The IBM and Apple formats DMT does not list (720 × 400 @ 70 and
/// 88 Hz, 640 × 480 @ 67 Hz, 832 × 624 @ 75 Hz, 1152 × 870 @ 75 Hz) carry their size and
/// rate only ([`EstablishedTiming::size`], [`EstablishedTiming::refresh_hz`]): neither the
/// EDID nor the standard gives them a timing.
///
/// 1024 × 768 @ 87 Hz is interlaced as the standard defines it: it is VESA DMT 0x0F, unless
/// `env.options.established_interlaced` is `Progressive`, which reads it as a progressive
/// 1024 × 768 @ 87 Hz mode.
///
/// The five formats DMT does not list carry Linux's timings instead when
/// `env.options.established_non_dmt` is `LinuxTimings` ([`linux_non_dmt_mode`]), and are
/// not decoded when it is `Omit`. The 1152 × 870 @ 75 Hz bit is VESA DMT 0x15
/// (1152 × 864 @ 75 Hz) when `env.options.established_1152x870` is `Dmt1152x864`.
fn established_mode(timing: EstablishedTiming, env: DecodeEnv) -> Option<VideoMode> {
    let options = env.options;
    let dmt_id = match timing {
        EstablishedTiming::M1152x870At75
            if options.established_1152x870 == Established1152x870::Dmt1152x864 =>
        {
            Some(DMT_1152X864_AT75)
        }
        _ => timing.dmt_id(),
    };
    let progressive_87 = timing == EstablishedTiming::M1024x768At87I
        && options.established_interlaced == EstablishedInterlaced::Progressive;
    let mode = match (dmt_id, options.established_non_dmt) {
        (None, EstablishedNonDmt::Omit) => return None,
        (Some(id), _) if !progressive_87 => dmt_to_mode(id),
        (None, EstablishedNonDmt::LinuxTimings) => linux_non_dmt_mode(timing),
        _ => None,
    };
    let (width, height) = timing.size();
    Some(mode.unwrap_or_else(|| VideoMode::new(width, height, timing.refresh_hz(), false)))
}

/// The timing [`EstablishedNonDmt::LinuxTimings`] gives an established format DMT does not
/// list: Linux DRM's for the four 720 × 400, 640 × 480 and 832 × 624
/// formats (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:699`–`:710`, `:726`–`:728`), and
/// for 1152 × 870 the Macintosh mode edid-decode gives it (v4l-utils `d2e89246cefc`,
/// `utils/edid-decode/parse-base-block.cpp:276`–`:277`, from fbdev's (Linux
/// `4dce97c6c265`) `drivers/video/fbdev/macmodes.c:89`–`:91`). The rate is the nominal one
/// Table 3.18 names.
///
/// [`EstablishedNonDmt::LinuxTimings`]: crate::model::options::EstablishedNonDmt::LinuxTimings
fn linux_non_dmt_mode(timing: EstablishedTiming) -> Option<VideoMode> {
    // (timing, pixel clock kHz, h front porch, h sync, h blank, v front porch, v sync,
    //  v blank, h sync positive, v sync positive); size and rate are the timing's.
    type Timing = (
        EstablishedTiming,
        u32,
        u16,
        u16,
        u16,
        u16,
        u16,
        u16,
        bool,
        bool,
    );
    const TIMINGS: &[Timing] = &[
        // DRM: 720, 738, 846, 900 / 400, 412, 414, 449; -hsync +vsync
        (
            EstablishedTiming::M720x400At70,
            28_320,
            18,
            108,
            180,
            12,
            2,
            49,
            false,
            true,
        ),
        // DRM: 720, 738, 846, 900 / 400, 421, 423, 449; -hsync -vsync
        (
            EstablishedTiming::M720x400At88,
            35_500,
            18,
            108,
            180,
            21,
            2,
            49,
            false,
            false,
        ),
        // DRM: 640, 704, 768, 864 / 480, 483, 486, 525; -hsync -vsync
        (
            EstablishedTiming::M640x480At67,
            30_240,
            64,
            64,
            224,
            3,
            3,
            45,
            false,
            false,
        ),
        // DRM: 832, 864, 928, 1152 / 624, 625, 628, 667; -hsync -vsync
        (
            EstablishedTiming::M832x624At75,
            57_284,
            32,
            64,
            320,
            1,
            3,
            43,
            false,
            false,
        ),
        // fbdev mac18: 10000 ps; left 128, right 48, hsync 128 / upper 39, lower 3,
        // vsync 3; +hsync +vsync
        (
            EstablishedTiming::M1152x870At75,
            100_000,
            48,
            128,
            304,
            3,
            3,
            45,
            true,
            true,
        ),
    ];
    let (width, height) = timing.size();
    TIMINGS
        .iter()
        .find(|t| t.0 == timing)
        .map(|&(_, pc, hfp, hsw, hb, vfp, vsw, vb, hp, vp)| {
            VideoMode::new(width, height, timing.refresh_hz(), false)
                .with_detailed_timing(
                    pc,
                    hfp,
                    hsw,
                    vfp,
                    vsw,
                    0,
                    0,
                    StereoMode::None,
                    Some(SyncDefinition::DigitalSeparate {
                        h_sync_positive: hp,
                        v_sync_positive: vp,
                    }),
                )
                .with_h_blank(hb)
                .with_v_blank(vb)
        })
}

/// The DMT mode a standard timing stands for, without a source; its caller gives it the
/// timing's ([`standard_source`]).
pub(super) fn dmt_mode_without_source(id: DmtId) -> Option<VideoMode> {
    dmt_to_mode(id).map(|mut mode| {
        mode.source = None;
        mode
    })
}

/// Decodes a single 2-byte standard timing entry into a [`VideoMode`], in an EDID of
/// `version` (byte 12h, byte 13h).
///
/// Returns `None` for unused entries: `0x01 0x01`, `0x00 0x00`, and a first byte `0x00`
/// unless `options.standard_248_pixels` decodes it (248 pixels wide).
///
/// The mode has no source: each caller gives it the entry's `ModeSource::Standard`
/// ([`standard_source`]), which carries the place, the index and the DMT ID the code names.
///
/// A code VESA DMT lists is its DMT entry, with the entry's timing
/// (`dmt_id_from_std_code`, DMT 1.13 Table 2-1): VESA E-EDID A.2 §3.9 identifies a standard
/// timing by its code, as edid-decode (v4l-utils `d2e8924`,
/// `utils/edid-decode/parse-base-block.cpp:612`), fbdev (Linux `4dce97c6c265`,
/// `drivers/video/fbdev/core/fbmon.c:504`–`:516`) and libdisplay-info (`548330b`,
/// `dmt.c:59`–`:67`) match it. That holds in every EDID version: edid-decode and fbdev look
/// the code up before reading the aspect by version, and libdisplay-info has no version
/// rule. Any other code is its size and rate only (`VideoMode::new`), its height from the
/// aspect bits (E-EDID Table 3.19), aspect `00` as `options.standard_aspect_00` says.
/// `options.standard_256_pixels` and `options.standard_ascii_spaces` say whether a first byte
/// `01h` and the code `20h 20h` are decoded. Under a size-and-rate `options.standard_dmt_match`
/// the size and rate are looked up in DMT instead of the code ([`dmt_by_size_and_rate`]), with
/// `reduced_blanking` saying whether the monitor supports reduced blanking
/// ([`monitor_supports_reduced_blanking`]).
pub(super) fn decode_standard_timing_entry(
    b1: u8,
    b2: u8,
    version: (u8, u8),
    reduced_blanking: bool,
    options: &DecodeOptions,
) -> Option<VideoMode> {
    if (b1, b2) == (0x01, 0x01) || (b1, b2) == (0x00, 0x00) {
        return None;
    }
    if b1 == 0x00 && options.standard_248_pixels == Standard248Pixels::Unused {
        return None;
    }
    if b1 == 0x01 && options.standard_256_pixels == Standard256Pixels::Skip {
        return None;
    }
    if (b1, b2) == (0x20, 0x20) && options.standard_ascii_spaces == StandardAsciiSpaces::Unused {
        return None;
    }
    let one_to_one = match options.standard_aspect_00 {
        StandardAspect00::ByVersion => version < (1, 3),
        StandardAspect00::SixteenTen => false,
    };
    // The aspect the code's bits state. A mode that is a DMT entry has its aspect, which the
    // bits state as EDID 1.3 and later read them whatever the version (`00` is 16:10 for
    // `81 00`, the code of 1280 x 800); only a mode built from the bits reads `00` as 1:1
    // before 1.3.
    let aspect_bits = standard_timing_aspect_bits(b2);
    let dmt_aspect = PictureAspect::from_standard_timing_bits(aspect_bits, false);
    if options.standard_dmt_match == StandardDmtMatch::ByCode {
        if let Some(id) = dmt_id_from_std_code([b1, b2]) {
            return dmt_mode_without_source(id).map(|mode| mode.with_picture_aspect(dmt_aspect));
        }
    }
    let w = (b1 as u16 + 31) * 8;
    let h = match aspect_bits {
        0x00 if one_to_one => w, // 1:1
        0x00 => (w * 10) / 16,   // 16:10
        0x01 => (w * 3) / 4,     // 4:3
        0x02 => (w * 4) / 5,     // 5:4
        _ => (w * 9) / 16,       // 16:9
    };
    let rate = (b2 & 0x3F) as u16 + 60;
    if let Some(id) = dmt_by_size_and_rate(w, h, rate, options.standard_dmt_match, reduced_blanking)
    {
        return dmt_mode_without_source(id).map(|mode| mode.with_picture_aspect(dmt_aspect));
    }
    let aspect = PictureAspect::from_standard_timing_bits(aspect_bits, one_to_one);
    Some(VideoMode::new(w, h, rate, false).with_picture_aspect(aspect))
}

/// Whether the monitor supports reduced blanking, as Linux DRM decides it
/// (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:3218`–`:3230`): from EDID 1.4, a Display
/// Range Limits descriptor declares it; before, the input is digital (byte 14h bit 7,
/// `drm_edid_is_digital`, `:7862`–`:7866`).
pub(super) fn monitor_supports_reduced_blanking(base: &[u8; 128], env: &DecodeEnv) -> bool {
    if (base[0x12], base[0x13]) >= (1, 4) {
        env.facts.range_limits_cvt_reduced_blanking
    } else {
        base[0x14] & 0x80 != 0
    }
}

/// The DMT ID a standard timing of `width` × `height` at `rate` Hz matches by size and rate,
/// as `matching` reads it ([`StandardDmtMatch`]); `None` under `ByCode`.
fn dmt_by_size_and_rate(
    width: u16,
    height: u16,
    rate: u16,
    matching: StandardDmtMatch,
    reduced_blanking: bool,
) -> Option<DmtId> {
    // DMT IDs run from 0x01 to 0x58 (DMT 1.13 Table 2-1). No two entries share a size, a
    // rate and a blanking class among the sizes a standard timing can code, so the order of
    // the search does not matter.
    let find = |keep: &dyn Fn(&VideoMode) -> bool| {
        (0x01..=0x58).map(DmtId::new).find(|&id| {
            dmt_to_mode(id).is_some_and(|m| m.width == width && m.height == height && keep(&m))
        })
    };
    match matching {
        StandardDmtMatch::ByCode => None,
        StandardDmtMatch::SizeAndRateReducedWhenSupported => {
            let linux =
                |rb: bool| move |m: &VideoMode| linux_rate(m) == Some(rate) && is_rb(m) == rb;
            reduced_blanking
                .then(|| find(&linux(true)))
                .flatten()
                .or_else(|| find(&linux(false)))
        }
        StandardDmtMatch::SizeAndRateNormalFirst => {
            // NVIDIA splits its table by type, not by `is_rb`; the two agree wherever an
            // entry without reduced blanking and one with it share a size and rate, and
            // elsewhere the order picks nothing.
            let nvidia = |rb: bool| {
                move |m: &VideoMode| {
                    m.scan == Scan::Progressive
                        && m.refresh_rate == Some(RefreshRate::integral(rate.into()))
                        && is_rb(m) == rb
                }
            };
            find(&nvidia(false)).or_else(|| find(&nvidia(true)))
        }
    }
}

/// Linux DRM's test for reduced blanking (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:3080`–
/// `:3086`): horizontal blanking 160, the sync ending 80 pixels after the active area and
/// 32 wide, and a vertical front porch of 3.
fn is_rb(m: &VideoMode) -> bool {
    m.h_blank == Some(160)
        && m.h_front_porch + m.h_sync_width == 80
        && m.h_sync_width == 32
        && m.v_front_porch == 3
}

/// A DMT entry's rate as Linux DRM computes it for the search (`drm_mode_vrefresh`,
/// `4dce97c6c265`, `drivers/gpu/drm/drm_modes.c:1287`–`:1308`): the pixel clock over the
/// totals, twice that for an interlaced entry, rounded to the nearest hertz.
fn linux_rate(m: &VideoMode) -> Option<u16> {
    let h_total = u64::from(m.width) + u64::from(m.h_blank?);
    let (v_total, fields) = match m.scan {
        Scan::Progressive => (u64::from(m.height) + u64::from(m.v_blank?), 1),
        // `v_blank` is the first field's; the second field is a line longer.
        Scan::Interlaced(_) => (u64::from(m.height) + 2 * u64::from(m.v_blank?) + 1, 2),
    };
    let numerator = u64::from(m.pixel_clock_khz?) * 1000 * fields;
    let denominator = h_total * v_total;
    u16::try_from((numerator + denominator / 2) / denominator).ok()
}

/// The shift of the two aspect bits in a standard timing's second byte: bits 7:6 (VESA E-EDID
/// A.2 §3.9, Table 3.19).
const STANDARD_TIMING_ASPECT_SHIFT: u8 = 6;

/// The shift of the two aspect bits in a CVT 3-byte code's second byte: bits 3:2.
const CVT_3_BYTE_ASPECT_SHIFT: u8 = 2;

/// The mask of a two-bit aspect field once shifted down.
const ASPECT_BITS_MASK: u8 = 0b11;

/// The two aspect bits of a standard timing, from its second byte, for
/// `PictureAspect::from_standard_timing_bits`: where the layout is read, once.
pub(crate) const fn standard_timing_aspect_bits(second_byte: u8) -> u8 {
    (second_byte >> STANDARD_TIMING_ASPECT_SHIFT) & ASPECT_BITS_MASK
}

/// The two aspect bits of a CVT 3-byte code, from its second byte, for
/// `PictureAspect::from_cvt_code_bits`.
pub(crate) const fn cvt_3_byte_aspect_bits(second_byte: u8) -> u8 {
    (second_byte >> CVT_3_BYTE_ASPECT_SHIFT) & ASPECT_BITS_MASK
}

/// The base block's eight standard timings, bytes 26h–35h, two bytes each (VESA E-EDID A.2
/// §3.9).
const STANDARD_TIMINGS: core::ops::Range<usize> = 0x26..0x36;

/// The source of the standard timing `code` at `index` in `place` (`None` for bytes
/// 26h–35h). Its DMT ID is DMT 1.13 Table 2-1's for the code (`dmt_id_from_std_code`),
/// whatever mode the options decode the code as.
pub(crate) fn standard_source(
    place: Option<DescriptorPlace>,
    index: u8,
    code: [u8; 2],
) -> ModeSource {
    ModeSource::Standard {
        place,
        index,
        dmt_id: dmt_id_from_std_code(code),
    }
}

/// Decodes the eight standard timings (bytes 26h–35h), each with the source
/// [`ModeSource::Standard`], `place` `None` and `index` its position (0–7).
pub(super) fn decode_standard_timings(base: &[u8; 128], sink: &mut dyn ModeSink, env: DecodeEnv) {
    let version = (base[0x12], base[0x13]);
    let reduced_blanking = monitor_supports_reduced_blanking(base, &env);
    for (index, code) in (0u8..).zip(base[STANDARD_TIMINGS].chunks_exact(2)) {
        let (b1, b2) = (code[0], code[1]);
        if let Some(mode) =
            decode_standard_timing_entry(b1, b2, version, reduced_blanking, &env.options)
        {
            sink.push_mode(mode.with_source(standard_source(None, index, [b1, b2])));
        }
    }
}

/// The sizes (horizontal active, vertical active as stored) of the seven CEA interlaced
/// formats, whose Detailed Timing Descriptors store field lines in every decoder.
const CEA_INTERLACED_SIZES: [(u16, u16); 7] = [
    (1920, 540),
    (720, 240),
    (1440, 240),
    (2880, 240),
    (720, 288),
    (1440, 288),
    (2880, 288),
];

/// What a Detailed Timing Descriptor's vertical values and pixel clock decode to.
struct Vertical {
    /// The frame's active lines.
    height: u16,
    v_front_porch: u16,
    v_sync_width: u16,
    /// The refresh rate: `None` when the reduced fraction does not fit `u32`.
    rate: Option<RefreshRate>,
    /// The vertical blanking before it is checked against the porch and sync.
    v_blank_candidate: Option<u16>,
    scan: Scan,
    interlace_reading: Option<InterlaceReading>,
}

/// An interlaced descriptor's stored values.
struct InterlacedStored {
    h_active: u16,
    /// Vertical active as stored.
    v_active: u16,
    /// Vertical blanking as stored.
    v_blank: u16,
    /// The vertical blanking less the borders under EDID 1.3, the blanking under 1.4;
    /// `None` when the borders exceed it.
    stored_blank: Option<u16>,
    /// The border lines the reading adds to each field's total: 0 under 1.3.
    v_borders: u32,
    v_front_porch: u16,
    v_sync_width: u16,
    h_front_porch: u16,
    h_sync_width: u16,
    h_blank: u16,
    /// The horizontal total in pixels, with the borders under EDID 1.4.
    h_total: u64,
    /// The pixel clock in 10 kHz units.
    pixel_clock: u32,
    h_border: u8,
    v_border: u8,
}

/// Decodes the vertical values and the rate of an interlaced descriptor.
///
/// The reading (`env.options.dtd_interlace_policy`) says whether the stored vertical values
/// are field lines (the default) or, outside the seven CEA interlaced sizes, frame lines.
fn decode_interlaced_vertical(
    dtd: &[u8],
    env: DecodeEnv,
    d: &InterlacedStored,
    warn: &mut dyn FnMut(EdidWarning),
) -> Vertical {
    let at_cea_size = CEA_INTERLACED_SIZES.contains(&(d.h_active, d.v_active));
    let policy = env.options.dtd_interlace_policy;
    // The reading taken, and how it is recorded; an unsettled reading that would give a
    // different mode is an assumption: say so.
    let (reading, recorded) = match policy {
        DtdInterlacePolicy::Unsettled if at_cea_size => (
            DtdInterlaceReading::FieldLines,
            InterlaceReading::Agreed(InterlaceDecoding::Dtd(DtdInterlaceReading::FieldLines)),
        ),
        DtdInterlacePolicy::Unsettled => {
            warn(EdidWarning::InterlacedDtdOutsideCeaSizes {
                width: d.h_active,
                field_height: d.v_active,
            });
            (
                DtdInterlaceReading::FieldLines,
                InterlaceReading::Assumed(InterlaceDecoding::Dtd(DtdInterlaceReading::FieldLines)),
            )
        }
        DtdInterlacePolicy::Fixed(reading) => (
            reading,
            InterlaceReading::Chosen(InterlaceDecoding::Dtd(reading)),
        ),
    };
    let clock_hz = u64::from(d.pixel_clock) * 10_000;
    let h_total = d.h_total;
    let v_borders = u64::from(d.v_borders);
    let (v_active, v_blank) = (u64::from(d.v_active), u64::from(d.v_blank));

    // The rate from the frame total `t` in lines.
    let rate = |t: u64| {
        match env.options.interlaced_rate_half_line {
            InterlacedRateHalfLine::Omit => RefreshRate::from_ratio(clock_hz, h_total * (t / 2)),
            // Two fields per frame, the half line counted.
            InterlacedRateHalfLine::Include => RefreshRate::from_ratio(2 * clock_hz, h_total * t),
        }
    };

    // Frame lines: the seven sizes keep field lines under every reading.
    let frame_lines = reading == DtdInterlaceReading::FieldLinesAtCeaSizes && !at_cea_size;
    if frame_lines {
        // The stored values are frame values; the mode is the frame mode halved as Linux
        // halves it for field hardware (Linux `4dce97c6c265`,
        // `drivers/gpu/drm/drm_modes.c:1364`–`:1371`).
        let (va, vfp, vsw) = (d.v_active, d.v_front_porch, d.v_sync_width);
        if va % 2 != 0 || vfp % 2 != 0 || vsw % 2 != 0 {
            warn(EdidWarning::InterlacedHalfLineDropped);
        }
        // Linux reads no DTD borders, so the mode reproduces Linux's only without them.
        if d.h_border != 0 || d.v_border != 0 {
            warn(EdidWarning::InterlacedFrameLineDtdHasBorders {
                h_border: d.h_border,
                v_border: d.v_border,
            });
        }
        let v_front_porch = (va + vfp) / 2 - va / 2;
        let v_sync_width = (va + vfp + vsw) / 2 - (va + vfp) / 2;
        let rule = if d.v_blank % 2 == 1 {
            FieldRule::SecondFieldLonger
        } else {
            FieldRule::FieldsEqual
        };
        return Vertical {
            height: va,
            v_front_porch,
            v_sync_width,
            rate: rate(v_active + v_blank + 2 * v_borders),
            // Half the frame's blanking, less the borders under EDID 1.3 (`v_borders` is 0
            // there): the frame total, 4 × the border lines + 2 × `v_blank` (+ 1), is then
            // the total the rate came from.
            v_blank_candidate: if d.v_borders == 0 {
                (d.v_blank / 2).checked_sub(2 * u16::from(d.v_border))
            } else {
                Some(d.v_blank / 2)
            },
            scan: Scan::Interlaced(rule),
            interlace_reading: Some(recorded),
        };
    }

    // Field lines. VIC 39's timing, when the EDID lists VIC 39, has equal fields.
    let rule = if env.options.vic39_dtd == Vic39Dtd::Recognise && is_vic39_timing(dtd, d) {
        if env.facts.cta_lists_vic_39 {
            FieldRule::FieldsEqual
        } else {
            warn(EdidWarning::Vic39TimingWithoutVic39);
            FieldRule::SecondFieldLonger
        }
    } else {
        FieldRule::SecondFieldLonger
    };
    let t = 2 * (v_active + v_blank + v_borders) + u64::from(rule == FieldRule::SecondFieldLonger);
    Vertical {
        height: 2 * d.v_active,
        v_front_porch: d.v_front_porch,
        v_sync_width: d.v_sync_width,
        rate: rate(t),
        v_blank_candidate: d.stored_blank,
        scan: Scan::Interlaced(rule),
        interlace_reading: Some(recorded),
    }
}

/// Whether the descriptor has VIC 39's timing (1080i50 with 1250 lines): after edid-decode
/// (v4l-utils `d2e89246cefc`, `utils/edid-decode/parse-base-block.cpp:1095`–`:1103`), a
/// 1920 × 540 field, 72.00 MHz, 384 blanking pixels with front porch 32 and sync 168, 85
/// blanking lines with front porch 23 and sync 5, no borders, and digital separate sync with
/// positive horizontal and negative vertical polarity. edid-decode also excludes an SPWG
/// notebook layout, which piaf does not decode.
fn is_vic39_timing(dtd: &[u8], d: &InterlacedStored) -> bool {
    d.h_active == 1920
        && d.v_active == 540
        && d.pixel_clock == 7200
        && d.h_blank == 384
        && d.h_front_porch == 32
        && d.h_sync_width == 168
        && d.v_blank == 85
        && d.v_front_porch == 23
        && d.v_sync_width == 5
        && d.h_border == 0
        && d.v_border == 0
        && dtd[17] & 0x1E == 0x1A
}

/// Parses a single 18-byte DTD slice into a `VideoMode`.
///
/// The blanking is read with respect to the borders as `env.options.dtd_border_policy` says.
///
/// Non-fatal findings about a decoded mode ([`EdidWarning::DtdBordersAmbiguous`],
/// [`EdidWarning::DtdBlankingInconsistent`]) go to `warn`; the mode is still returned.
///
/// Returns:
/// - `Ok(None)` — monitor descriptor (zero pixel clock)
/// - `Ok(Some(mode))` — valid timing
/// - `Err(w)` — [`EdidWarning::DtdSlotTooShort`], [`EdidWarning::DtdPixelClockOverflow`]
///   (the refresh rate, in whole hertz, exceeds 65 535, or does not fit a [`RefreshRate`])
///   or [`EdidWarning::DtdGeometryInvalid`]
pub(crate) fn build_dtd_mode(
    dtd: &[u8],
    env: DecodeEnv,
    warn: &mut dyn FnMut(EdidWarning),
) -> Result<Option<VideoMode>, EdidWarning> {
    if dtd.len() < 18 {
        return Err(EdidWarning::DtdSlotTooShort);
    }
    if dtd[0] == 0x00 && dtd[1] == 0x00 {
        return Ok(None); // monitor descriptor, not a DTD
    }
    let pixel_clock = ((dtd[1] as u32) << 8) | (dtd[0] as u32);
    if pixel_clock == 0 {
        return Ok(None);
    }

    let hactive = (((dtd[4] as u16) & 0xF0) << 4) | (dtd[2] as u16);
    let hblank = (((dtd[4] as u16) & 0x0F) << 8) | (dtd[3] as u16);
    let vactive = (((dtd[7] as u16) & 0xF0) << 4) | (dtd[5] as u16);
    let vblank = (((dtd[7] as u16) & 0x0F) << 8) | (dtd[6] as u16);

    if hactive == 0 || vactive == 0 || hblank == 0 || vblank == 0 {
        return Err(EdidWarning::DtdGeometryInvalid {
            h_active: hactive,
            h_blank: hblank,
            v_active: vactive,
            v_blank: vblank,
        });
    }

    // Border (bytes 15–16): pixels/lines on each side of the active area.
    let h_border = dtd[15];
    let v_border = dtd[16];

    // EDID 1.3 §3.12 counts the borders in the blanking, EDID 1.4 §3.12 does not. Unless the
    // caller settled it, piaf reads 1.3, as EDIDs in practice do (warned below).
    let policy = env.options.dtd_border_policy;
    let reading = match policy {
        DtdBorderPolicy::Unsettled => DtdBorderReading::Edid13,
        DtdBorderPolicy::Fixed(reading) => reading,
    };
    // The borders on top of the blanking in each total: none under 1.3.
    let (h_borders, v_borders) = match reading {
        DtdBorderReading::Edid13 => (0, 0),
        DtdBorderReading::Edid14 => (2 * u32::from(h_border), 2 * u32::from(v_border)),
    };
    let h_total = u64::from(hactive) + u64::from(hblank) + u64::from(h_borders);
    let clock_hz = u64::from(pixel_clock) * 10_000;
    let interlaced = dtd[17] & 0x80 != 0;

    // Sync timing (bytes 8–11).
    // H values are 10-bit; V values are 6-bit. Byte 11 holds all four MSB pairs.
    let h_front_porch = (((dtd[11] as u16) >> 6) << 8) | (dtd[8] as u16);
    let h_sync_width = ((((dtd[11] as u16) >> 4) & 0x03) << 8) | (dtd[9] as u16);
    let stored_v_front_porch =
        ((((dtd[11] as u16) >> 2) & 0x03) << 4) | (((dtd[10] as u16) >> 4) & 0x0F);
    let stored_v_sync_width = (((dtd[11] as u16) & 0x03) << 4) | ((dtd[10] as u16) & 0x0F);

    // An unsettled reading is an assumption when there are borders: say so.
    if policy == DtdBorderPolicy::Unsettled && (h_border != 0 || v_border != 0) {
        warn(EdidWarning::DtdBordersAmbiguous { h_border, v_border });
    }
    // `VideoMode::h_blank` excludes the borders: under 1.3 both come off the blanking,
    // under 1.4 it is the blanking. It must still hold the front porch and the sync pulse;
    // when it does not, the reading is impossible and `h_blank` is not guessed.
    let h_blank = match reading {
        DtdBorderReading::Edid13 => hblank.checked_sub(2 * u16::from(h_border)),
        DtdBorderReading::Edid14 => Some(hblank),
    }
    .filter(|&b| b >= h_front_porch + h_sync_width);
    if h_blank.is_none() {
        warn(EdidWarning::DtdBlankingInconsistent {
            blanking: hblank,
            h_border,
            h_front_porch,
            h_sync_width,
        });
    }

    // The vertical blanking as stored, less the borders under 1.3: what the field (or, for a
    // progressive timing, the frame) holds besides its active lines and borders.
    let stored_blank = match reading {
        DtdBorderReading::Edid13 => vblank.checked_sub(2 * u16::from(v_border)),
        DtdBorderReading::Edid14 => Some(vblank),
    };

    let vertical = if interlaced {
        decode_interlaced_vertical(
            dtd,
            env,
            &InterlacedStored {
                h_active: hactive,
                v_active: vactive,
                v_blank: vblank,
                stored_blank,
                v_borders,
                v_front_porch: stored_v_front_porch,
                v_sync_width: stored_v_sync_width,
                h_front_porch,
                h_sync_width,
                h_blank: hblank,
                h_total,
                pixel_clock,
                h_border,
                v_border,
            },
            warn,
        )
    } else {
        let v_total = u64::from(vactive) + u64::from(vblank) + u64::from(v_borders);
        Vertical {
            height: vactive,
            v_front_porch: stored_v_front_porch,
            v_sync_width: stored_v_sync_width,
            // A progressive timing's rate is exact: the pixel clock over the frame's pixels.
            rate: RefreshRate::from_ratio(clock_hz, h_total * v_total),
            v_blank_candidate: stored_blank,
            scan: Scan::Progressive,
            interlace_reading: None,
        }
    };
    // `from_ratio` fails when the reduced fraction does not fit `u32`. A rate above 65 535
    // whole hertz is implausible whatever its geometry (a 1 × 1 timing at 655.35 MHz):
    // the descriptor is dropped, as it always was.
    let refresh_rate = match vertical.rate {
        Some(rate) if rate.numer() / rate.denom() <= u32::from(u16::MAX) => rate,
        _ => return Err(EdidWarning::DtdPixelClockOverflow),
    };
    let (v_front_porch, v_sync_width) = (vertical.v_front_porch, vertical.v_sync_width);

    // `VideoMode::v_blank`: the blanking less the borders under 1.3, the blanking under 1.4,
    // and it must hold the front porch and sync.
    let v_blank = vertical
        .v_blank_candidate
        .filter(|&b| b >= v_front_porch + v_sync_width);
    if v_blank.is_none() {
        warn(EdidWarning::DtdVerticalBlankingInconsistent {
            blanking: vblank,
            v_border,
            v_front_porch,
            v_sync_width,
        });
    }
    // An interlaced mode without a vertical blanking has no known field rule.
    let scan = match (vertical.scan, v_blank) {
        (Scan::Interlaced(_), None) => Scan::Interlaced(FieldRule::Unknown),
        (scan, _) => scan,
    };

    // Stereo (byte 17 bits 6, 5, and 0 — non-contiguous three-bit code).
    let stereo = match ((dtd[17] >> 5) & 0x03, dtd[17] & 0x01) {
        (0b00, _) => StereoMode::None,
        (0b01, 0) => StereoMode::FieldSequentialRightFirst,
        (0b10, 0) => StereoMode::FieldSequentialLeftFirst,
        (0b01, 1) => StereoMode::TwoWayInterleavedRightEven,
        (0b10, 1) => StereoMode::TwoWayInterleavedLeftEven,
        (0b11, 0) => StereoMode::FourWayInterleaved,
        _ => StereoMode::SideBySideInterleaved,
    };

    // Sync (byte 17 bits 4–1): bit 4 = digital, bit 3 = sync subtype.
    let sync = Some(if dtd[17] & 0x10 == 0 {
        let serrations = dtd[17] & 0x04 != 0;
        let sync_on_all_rgb = dtd[17] & 0x02 != 0;
        if dtd[17] & 0x08 == 0 {
            SyncDefinition::AnalogComposite {
                serrations,
                sync_on_all_rgb,
            }
        } else {
            SyncDefinition::BipolarAnalogComposite {
                serrations,
                sync_on_all_rgb,
            }
        }
    } else {
        let h_sync_positive = dtd[17] & 0x02 != 0;
        if dtd[17] & 0x08 == 0 {
            SyncDefinition::DigitalComposite {
                serrations: dtd[17] & 0x04 != 0,
                h_sync_positive,
            }
        } else {
            SyncDefinition::DigitalSeparate {
                v_sync_positive: dtd[17] & 0x04 != 0,
                h_sync_positive,
            }
        }
    });

    let mode = VideoMode::new(hactive, vertical.height, refresh_rate, false)
        .with_scan(scan)
        .with_detailed_timing(
            pixel_clock * 10,
            h_front_porch,
            h_sync_width,
            v_front_porch,
            v_sync_width,
            h_border,
            v_border,
            stereo,
            sync,
        );
    let mode = match vertical.interlace_reading {
        Some(reading) => mode.with_interlace_reading(reading),
        None => mode,
    };
    let mode = match h_blank {
        Some(h_blank) => mode.with_h_blank(h_blank),
        None => mode,
    };
    let mode = match v_blank {
        Some(v_blank) => mode.with_v_blank(v_blank),
        None => mode,
    };
    // An image size of 16 × 9 or 4 × 3 mm declares the aspect, unless it is read as a size.
    let (h_mm, v_mm) = dtd_image_size_mm(dtd);
    let mode = match PictureAspect::from_dtd_image_size(h_mm, v_mm) {
        Some(aspect) if env.options.dtd_aspect_image_size == DtdAspectImageSize::AsAspect => {
            mode.with_picture_aspect(aspect)
        }
        _ => mode,
    };
    Ok(Some(match policy {
        DtdBorderPolicy::Unsettled => mode,
        DtdBorderPolicy::Fixed(reading) => mode.with_dtd_border_reading(reading),
    }))
}

/// Decodes a single 18-byte Detailed Timing Descriptor slice into [`DisplayCapabilities`].
///
/// Returns without modifying `caps` if the slot is a monitor descriptor (zero pixel clock)
/// or contains invalid geometry; otherwise appends the mode, whatever else declares it.
///
/// The mode's source is `Dtd { block, area: DtdArea::Descriptors, index }`; without a `block`
/// (the caller does not know where the descriptor sits) the mode has no source.
///
/// Returns the decoded mode, or `None` when the
/// slot holds no decodable timing.
///
/// This is `pub(crate)` so that the CEA-861 handler can reuse it for DTDs in extension blocks.
#[cfg(any(feature = "alloc", feature = "std"))]
pub(crate) fn decode_dtd_slot(
    dtd: &[u8],
    caps: &mut DisplayCapabilities,
    block: Option<u8>,
    dtd_index: u8,
    env: DecodeEnv,
) -> Option<VideoMode> {
    let mode = match build_dtd_mode(dtd, env, &mut |w| caps.push_warning(w)) {
        Err(w) => {
            caps.push_warning(w);
            return None;
        }
        Ok(None) => return None,
        Ok(Some(m)) => with_dtd_source(m, block, dtd_index),
    };
    // Every declaration is kept (`ModeSink::push_mode`).
    caps.push_mode(mode.clone());
    Some(mode)
}

/// Decodes a single 18-byte Detailed Timing Descriptor slice into a [`ModeSink`].
///
/// Like [`decode_dtd_slot`] but writes into any [`ModeSink`] rather than directly into
/// [`DisplayCapabilities`]. Returns the decoded mode, as `decode_dtd_slot` does.
///
/// This is `pub(crate)` so that the CEA-861 handler can use it for DTDs in extension blocks
/// in no-alloc builds.
pub(crate) fn decode_dtd_slot_into_sink(
    dtd: &[u8],
    sink: &mut dyn ModeSink,
    block: Option<u8>,
    dtd_index: u8,
    env: DecodeEnv,
) -> Option<VideoMode> {
    match build_dtd_mode(dtd, env, &mut |w| sink.push_warning(w)) {
        Err(w) => {
            sink.push_warning(w);
            None
        }
        Ok(None) => None,
        Ok(Some(mode)) => {
            let mode = with_dtd_source(mode, block, dtd_index);
            sink.push_mode(mode.clone());
            Some(mode)
        }
    }
}

/// Sets `mode`'s source to `Dtd { block, area: Descriptors, index }`, or leaves it unset
/// without a `block`. Every caller decodes the 18-byte descriptors of the base block or a
/// CTA extension.
fn with_dtd_source(mode: VideoMode, block: Option<u8>, index: u8) -> VideoMode {
    match block {
        Some(block) => mode.with_source(ModeSource::Dtd {
            block,
            area: DtdArea::Descriptors,
            index,
        }),
        None => mode,
    }
}

/// Whether the EDID has a preferred timing: always from EDID 1.4 (revision byte `0x13`),
/// and in EDID 1.3 and earlier only when the preferred-timing feature bit (byte `0x18`,
/// bit 1) is set; from 1.4 that bit means the timing is also the native format.
///
/// As edid-decode, libdisplay-info and Linux's DRM read it.
pub(super) fn has_preferred_timing(base: &[u8; 128]) -> bool {
    base[0x13] >= 4 || base[0x18] & 0x02 != 0
}

/// Reports a preferred timing that is not where EDID puts it:
/// [`EdidWarning::PreferredTimingNotInFirstSlot`] when the EDID has one but slot 0 is not a
/// timing, [`EdidWarning::PreferredTimingBitClear`] for EDID 1.3 without the feature bit.
pub(super) fn preferred_timing_warnings(base: &[u8; 128], warn: &mut dyn FnMut(EdidWarning)) {
    if has_preferred_timing(base) {
        let mut slots = base[0x36..0x7E].chunks_exact(18);
        if !slots.next().is_some_and(is_timing_descriptor) {
            let timing_slot = (1..4u8).zip(slots).find(|(_, s)| is_timing_descriptor(s));
            warn(EdidWarning::PreferredTimingNotInFirstSlot {
                timing_slot: timing_slot.map(|(i, _)| i),
            });
        }
    } else if base[0x13] == 3 {
        warn(EdidWarning::PreferredTimingBitClear);
    }
}

/// [`EdidWarning::PreferredImageSizeShapeMismatch`] when the preferred timing's image size
/// does not have the shape of its pixels, as edid-decode checks it: sizes under
/// 100 × 100 mm are skipped, the expected size keeps one side and derives the other from
/// the active pixels (an interlaced timing's height is its frame lines too), and a difference over 10 mm
/// is reported.
pub(super) fn preferred_image_shape_warning(
    mode: &VideoMode,
    (width_mm, height_mm): (u16, u16),
) -> Option<EdidWarning> {
    let (w_mm, h_mm) = (u32::from(width_mm), u32::from(height_mm));
    if w_mm < 100 || h_mm < 100 {
        return None;
    }
    let h_act = u32::from(mode.width);
    let v_act = u32::from(mode.height);
    let d = gcd(h_act, v_act);
    if d == 0 {
        return None;
    }
    let (h_ratio, v_ratio) = (h_act / d, v_act / d);
    let v_expected = w_mm * v_ratio / h_ratio;
    let h_expected = h_mm * h_ratio / v_ratio;
    let off = |expected: u32, declared: u32| expected + 10 < declared || expected > declared + 10;
    let (expected_width_mm, expected_height_mm) =
        if v_expected > h_mm + 10 && h_expected < w_mm + 10 {
            off(h_expected, w_mm).then_some((h_expected, h_mm))?
        } else {
            off(v_expected, h_mm).then_some((w_mm, v_expected))?
        };
    Some(EdidWarning::PreferredImageSizeShapeMismatch {
        width_mm,
        height_mm,
        expected_width_mm,
        expected_height_mm,
    })
}

const fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The descriptor slot of the preferred timing: the base block's first timing descriptor,
/// wherever it sits. `None` when the EDID has no preferred timing
/// ([`has_preferred_timing`]) or the base block holds no timing descriptor.
pub(super) fn preferred_timing_slot(base: &[u8; 128]) -> Option<&[u8]> {
    if !has_preferred_timing(base) {
        return None;
    }
    base[0x36..0x7E]
        .chunks_exact(18)
        .find(|slot| is_timing_descriptor(slot))
}

/// The preferred timing decoded on its own, with the caller's border reading and source
/// `Dtd { block: 0, area: DtdArea::Descriptors, index: 0 }`: for the bare `no_std`
/// `capabilities_from_edid`, which has no mode list to decode it into. Warnings from decoding it go to `warn`.
#[cfg(not(any(feature = "alloc", feature = "std")))]
pub(super) fn decode_preferred_timing(
    base: &[u8; 128],
    env: DecodeEnv,
    warn: &mut dyn FnMut(EdidWarning),
) -> Option<VideoMode> {
    let slot = preferred_timing_slot(base)?;
    match build_dtd_mode(slot, env, warn) {
        Ok(mode) => mode.map(|m| with_dtd_source(m, Some(0), 0)),
        Err(w) => {
            warn(w);
            None
        }
    }
}

/// The image size a Detailed Timing Descriptor holds, in mm `(width, height)`: 12 bits each,
/// the low bytes at 12 and 13 and the high nibbles together in byte 14 (VESA E-EDID A.2,
/// Table 3.21). A size of 16 × 9 or 4 × 3 mm is an aspect and not a size; the caller reads it.
fn dtd_image_size_mm(dtd: &[u8]) -> (u16, u16) {
    let h_mm = (((dtd[14] as u16) & 0xF0) << 4) | (dtd[12] as u16);
    let v_mm = (((dtd[14] as u16) & 0x0F) << 8) | (dtd[13] as u16);
    (h_mm, v_mm)
}

/// The image size of the preferred timing, in mm: the size in its descriptor
/// ([`preferred_timing_slot`]).
///
/// `None` when the EDID has no preferred timing, when either axis is 0 (undefined), or, under
/// `dtd_aspect_image_size: AsAspect`, when the size is 16 × 9 or 4 × 3 mm, which declares an
/// aspect and is no size (the mode has the aspect).
pub(super) fn preferred_image_size_mm(
    base: &[u8; 128],
    options: &DecodeOptions,
) -> Option<(u16, u16)> {
    let dtd = preferred_timing_slot(base)?;
    let (h_mm, v_mm) = dtd_image_size_mm(dtd);
    let declares_aspect = options.dtd_aspect_image_size == DtdAspectImageSize::AsAspect
        && PictureAspect::from_dtd_image_size(h_mm, v_mm).is_some();
    (h_mm != 0 && v_mm != 0 && !declares_aspect).then_some((h_mm, v_mm))
}

/// Whether an 18-byte descriptor slot holds a timing (non-zero pixel clock), not a display
/// descriptor or padding.
///
/// `ModeSource::Dtd { index }` counts these slots within a block, whether or not the timing
/// then decodes. In the base block that is edid-decode's numbering ("DTD 1" is index 0);
/// edid-decode carries its count on into extension blocks, piaf restarts it in each block.
/// A display descriptor before a
/// timing does not shift its index.
pub(crate) fn is_timing_descriptor(slot: &[u8]) -> bool {
    matches!(slot, [lo, hi, ..] if *lo != 0 || *hi != 0)
}

#[cfg(test)]
#[cfg(any(feature = "alloc", feature = "std"))]
mod tests {
    use crate::capabilities::base::BaseBlockHandler;
    use crate::model::capabilities::SyncDefinition;
    use crate::model::capabilities::{
        DisplayCapabilities, DmtId, DtdArea, EstablishedTiming, ModeSource, RefreshRate, VideoMode,
    };
    use crate::model::diagnostics::EdidWarning;
    use crate::model::extension::ExtensionHandler;

    /// `mode` with the source of the established `timing`'s bit.
    pub(crate) fn established(timing: EstablishedTiming, mode: VideoMode) -> VideoMode {
        mode.with_source(ModeSource::Established { timing })
    }
    use crate::model::options::{
        DecodeEnv, DecodeOptions, DtdBorderPolicy, DtdBorderReading, Established1152x870,
        EstablishedNonDmt,
    };
    use crate::model::prelude::Vec;

    #[test]
    fn test_established_timings() {
        let mut base = [0u8; 128];

        // Set 640x480@60, 800x600@60, 1024x768@60, 1280x1024@75
        base[0x23] = 0x20; // 640x480@60
        base[0x23] |= 0x01; // 800x600@60
        base[0x24] = 0x08; // 1024x768@60
        base[0x24] |= 0x01; // 1280x1024@75

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        // The VESA bits are their DMT entries, with the timing, each sourced by its bit.
        let expected: Vec<VideoMode> = [
            (EstablishedTiming::M640x480At60, 0x04),
            (EstablishedTiming::M800x600At60, 0x09),
            (EstablishedTiming::M1024x768At60, 0x10),
            (EstablishedTiming::M1280x1024At75, 0x24),
        ]
        .into_iter()
        .map(|(timing, id)| {
            established(
                timing,
                super::dmt_mode_without_source(DmtId::new(id)).unwrap(),
            )
        })
        .collect();
        assert_eq!(caps.supported_modes(), expected);
        for mode in caps.supported_modes() {
            assert!(mode.pixel_clock_khz.is_some());
            assert!(mode.h_blank.is_some());
        }
    }

    #[test]
    fn every_established_vesa_bit_is_its_dmt_entry() {
        // (byte, bit mask, timing, DMT ID): the eleven bits that are DMT entries (E-EDID A.2
        // Table 3.18 sources ten to VESA and 640x480@60, DMT 0x04, to IBM).
        use EstablishedTiming as T;
        const VESA: &[(usize, u8, EstablishedTiming, u16)] = &[
            (0x23, 0x20, T::M640x480At60, 0x04),
            (0x23, 0x08, T::M640x480At72, 0x05),
            (0x23, 0x04, T::M640x480At75, 0x06),
            (0x23, 0x02, T::M800x600At56, 0x08),
            (0x23, 0x01, T::M800x600At60, 0x09),
            (0x24, 0x80, T::M800x600At72, 0x0A),
            (0x24, 0x40, T::M800x600At75, 0x0B),
            (0x24, 0x08, T::M1024x768At60, 0x10),
            (0x24, 0x04, T::M1024x768At70, 0x11),
            (0x24, 0x02, T::M1024x768At75, 0x12),
            (0x24, 0x01, T::M1280x1024At75, 0x24),
        ];
        for &(byte, mask, timing, id) in VESA {
            let mut base = [0u8; 128];
            base[byte] = mask;
            let mut caps = DisplayCapabilities::default();
            BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());
            let expected = established(
                timing,
                super::dmt_mode_without_source(DmtId::new(id)).unwrap(),
            );
            assert_eq!(caps.supported_modes(), [expected], "DMT 0x{id:02X}");
        }
    }

    #[test]
    fn the_non_dmt_established_timings_carry_size_and_rate_only() {
        let mut base = [0u8; 128];
        base[0x23] = 0x80 | 0x40 | 0x10; // 720x400@70, 720x400@88, 640x480@67
        base[0x24] = 0x20; // 832x624@75
        base[0x25] = 0x80; // 1152x870@75

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        use EstablishedTiming as T;
        assert_eq!(
            caps.supported_modes(),
            [
                established(T::M720x400At70, VideoMode::new(720, 400, 70u32, false)),
                established(T::M720x400At88, VideoMode::new(720, 400, 88u32, false)),
                established(T::M640x480At67, VideoMode::new(640, 480, 67u32, false)),
                established(T::M832x624At75, VideoMode::new(832, 624, 75u32, false)),
                established(T::M1152x870At75, VideoMode::new(1152, 870, 75u32, false)),
            ]
        );
    }

    fn established_with(base: &[u8; 128], options: DecodeOptions) -> DisplayCapabilities {
        let mut caps = DisplayCapabilities::default();
        super::decode_established_timings(
            base,
            &mut caps,
            DecodeEnv::new(options, Default::default()),
        );
        caps
    }

    #[test]
    fn the_non_dmt_established_timings_can_carry_linux_timings() {
        let mut base = [0u8; 128];
        base[0x23] = 0x80 | 0x40 | 0x10; // 720x400@70, 720x400@88, 640x480@67
        base[0x24] = 0x20; // 832x624@75
        base[0x25] = 0x80; // 1152x870@75
        let options =
            DecodeOptions::new().with_established_non_dmt(EstablishedNonDmt::LinuxTimings);
        let caps = established_with(&base, options);

        // (width, height, nominal rate, pixel clock kHz, h total, v total)
        // Front porches and sync widths, checked apart from the totals (edid-decode's copy of
        // the 720x400 entries has the same totals with the vertical porches swapped):
        // (width, height, rate, pixel clock kHz, h total, v total, hfp, hsync, vfp, vsync).
        let porches = [
            (18, 108, 12, 2),
            (18, 108, 21, 2),
            (64, 64, 3, 3),
            (32, 64, 1, 3),
            (48, 128, 3, 3),
        ];
        let expected = [
            (720, 400, 70, 28_320, 900, 449),
            (720, 400, 88, 35_500, 900, 449),
            (640, 480, 67, 30_240, 864, 525),
            (832, 624, 75, 57_284, 1152, 667),
            (1152, 870, 75, 100_000, 1456, 915),
        ];
        for (mode, &(hfp, hsw, vfp, vsw)) in caps.supported_modes().iter().zip(&porches) {
            assert_eq!(
                (
                    mode.h_front_porch,
                    mode.h_sync_width,
                    mode.v_front_porch,
                    mode.v_sync_width
                ),
                (hfp, hsw, vfp, vsw),
                "{}x{}@{:?}",
                mode.width,
                mode.height,
                mode.refresh_rate
            );
        }
        assert_eq!(caps.supported_modes().len(), expected.len());
        for (mode, &(w, h, rate, pc, h_total, v_total)) in
            caps.supported_modes().iter().zip(&expected)
        {
            assert_eq!((mode.width, mode.height), (w, h));
            assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(rate)));
            assert_eq!(mode.pixel_clock_khz, Some(pc));
            assert_eq!(mode.h_blank.map(|b| mode.width + b), Some(h_total));
            assert_eq!(mode.v_blank.map(|b| mode.height + b), Some(v_total));
            // The timing's own rate is the nominal one, to the hertz.
            let total = h_total as u64 * v_total as u64;
            let actual = (pc as u64 * 1000 + total / 2) / total;
            assert_eq!(actual, rate as u64, "{w}x{h}@{rate}");
        }
        // Linux's timing changes the mode, not the source: each is still its bit.
        use EstablishedTiming as T;
        let timings = [
            T::M720x400At70,
            T::M720x400At88,
            T::M640x480At67,
            T::M832x624At75,
            T::M1152x870At75,
        ];
        assert!(
            caps.supported_modes()
                .iter()
                .map(|m| m.source)
                .eq(timings.map(|timing| Some(ModeSource::Established { timing })))
        );
        // Sync polarities: 720x400@70 is -hsync +vsync, 1152x870 +/+, the rest -/-.
        let sync = |m: &VideoMode| m.sync;
        assert_eq!(
            sync(&caps.supported_modes()[0]),
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive: false,
                v_sync_positive: true
            })
        );
        assert_eq!(
            sync(&caps.supported_modes()[4]),
            Some(SyncDefinition::DigitalSeparate {
                h_sync_positive: true,
                v_sync_positive: true
            })
        );
        for mode in &caps.supported_modes()[1..4] {
            assert_eq!(
                sync(mode),
                Some(SyncDefinition::DigitalSeparate {
                    h_sync_positive: false,
                    v_sync_positive: false
                })
            );
        }
    }

    #[test]
    fn the_1152x870_bit_can_be_read_as_dmt_0x15() {
        let mut base = [0u8; 128];
        base[0x25] = 0x80; // 1152x870@75
        let dmt_0x15 = super::dmt_mode_without_source(DmtId::new(0x15)).unwrap();
        assert_eq!((dmt_0x15.width, dmt_0x15.height), (1152, 864));
        // Read as DMT 0x15, its source is still the 1152x870 bit.
        let dmt_0x15 = established(EstablishedTiming::M1152x870At75, dmt_0x15);
        for non_dmt in [
            EstablishedNonDmt::SizeAndRate,
            EstablishedNonDmt::LinuxTimings,
        ] {
            let options = DecodeOptions::new()
                .with_established_1152x870(Established1152x870::Dmt1152x864)
                .with_established_non_dmt(non_dmt);
            let caps = established_with(&base, options);
            assert_eq!(
                caps.supported_modes(),
                core::slice::from_ref(&dmt_0x15),
                "{non_dmt:?}"
            );
        }
        // By default it is 1152x870, size and rate only.
        let caps = established_with(&base, DecodeOptions::new());
        assert_eq!(
            caps.supported_modes(),
            [established(
                EstablishedTiming::M1152x870At75,
                VideoMode::new(1152, 870, 75u32, false)
            )]
        );
    }

    #[test]
    fn the_non_dmt_established_timings_can_be_omitted() {
        let mut base = [0u8; 128];
        base[0x23] = 0x80 | 0x40 | 0x10 | 0x20; // 720x400@70 and @88, 640x480@67; 640x480@60
        base[0x24] = 0x20; // 832x624@75
        base[0x25] = 0x80; // 1152x870@75
        let omit = DecodeOptions::new().with_established_non_dmt(EstablishedNonDmt::Omit);
        let at_60 = established(
            EstablishedTiming::M640x480At60,
            super::dmt_mode_without_source(DmtId::new(0x04)).unwrap(),
        );
        // Only the DMT entry, 640x480@60, is left.
        let caps = established_with(&base, omit);
        assert_eq!(caps.supported_modes(), core::slice::from_ref(&at_60));
        // Read as DMT 0x15, the 1152x870 bit is not one of them.
        let caps = established_with(
            &base,
            omit.with_established_1152x870(Established1152x870::Dmt1152x864),
        );
        assert_eq!(
            caps.supported_modes(),
            [
                at_60,
                established(
                    EstablishedTiming::M1152x870At75,
                    super::dmt_mode_without_source(DmtId::new(0x15)).unwrap()
                )
            ]
        );
    }

    #[test]
    fn linux_timings_leave_the_vesa_bits_as_dmt() {
        let mut base = [0u8; 128];
        base[0x23] = 0x20; // 640x480@60, DMT 0x04
        let options =
            DecodeOptions::new().with_established_non_dmt(EstablishedNonDmt::LinuxTimings);
        let caps = established_with(&base, options);
        assert_eq!(
            caps.supported_modes(),
            [established(
                EstablishedTiming::M640x480At60,
                super::dmt_mode_without_source(DmtId::new(0x04)).unwrap()
            )]
        );
    }

    #[test]
    fn test_standard_timings() {
        let mut base = [0u8; 128];

        // 1920x1080 @ 60Hz: width byte = 1920/8 - 31 = 209, flags = 16:9 (3<<6) | 0Hz offset
        base[0x26] = 209;
        base[0x27] = 0xC0;

        // 1280x1024 @ 75Hz: width byte = 1280/8 - 31 = 129, flags = 5:4 (2<<6) | 15Hz offset
        base[0x28] = 129;
        base[0x29] = 0x8F;

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.supported_modes().len(), 2);
        assert_eq!(caps.supported_modes()[0].width, 1920);
        assert_eq!(caps.supported_modes()[0].height, 1080);
        assert_eq!(
            caps.supported_modes()[0].refresh_rate,
            Some(RefreshRate::integral(60))
        );
        assert_eq!(caps.supported_modes()[1].width, 1280);
        assert_eq!(caps.supported_modes()[1].height, 1024);
        assert_eq!(
            caps.supported_modes()[1].refresh_rate,
            Some(RefreshRate::integral(75))
        );
    }

    #[test]
    fn test_detailed_timing_and_range_limits() {
        let mut base = [0u8; 128];

        // DTD at 0x36: 1920x1080 @ 60Hz
        // Pixel clock: 14850 (units of 10kHz = 148.50 MHz)
        base[0x36] = 0x02;
        base[0x37] = 0x3A;
        // HActive=1920 (0x780), HBlank=280 (0x118): high nibbles packed into byte 4
        base[0x38] = 0x80; // HActive LSB
        base[0x39] = 0x18; // HBlank LSB
        base[0x3A] = 0x71; // HActive high (0x7) | HBlank high (0x1)
        // VActive=1080 (0x438), VBlank=45 (0x02D): high nibbles packed into byte 7
        base[0x3B] = 0x38; // VActive LSB
        base[0x3C] = 0x2D; // VBlank LSB
        base[0x3D] = 0x40; // VActive high (0x4) | VBlank high (0x0)

        // Monitor Range Limits at 0x48
        base[0x48..0x4D].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, 0x00]);
        base[0x4D] = 48; // VMin
        base[0x4E] = 75; // VMax
        base[0x4F] = 30; // HMin (kHz)
        base[0x50] = 83; // HMax (kHz)
        base[0x51] = 17; // Max pixel clock (170 MHz)

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.supported_modes().len(), 1);
        assert_eq!(caps.supported_modes()[0].width, 1920);
        assert_eq!(caps.supported_modes()[0].height, 1080);
        assert_eq!(
            caps.supported_modes()[0].refresh_rate,
            Some(RefreshRate::integral(60))
        );
        assert_eq!(caps.min_v_rate, Some(48));
        assert_eq!(caps.max_v_rate, Some(75));
        assert_eq!(caps.min_h_rate_khz, Some(30));
        assert_eq!(caps.max_h_rate_khz, Some(83));
        assert_eq!(caps.max_pixel_clock_mhz, Some(170));
        // Sync timing fields (bytes 8-11)
        // 1080p timing: H front porch=88px, H sync=44px, V front porch=4 lines, V sync=5 lines
        // Encode: byte8=88, byte9=44, byte10=(4<<4)|5=0x45, byte11=0 (all MSBs zero)
    }

    #[test]
    fn test_dtd_sync_timing() {
        let mut base = [0u8; 128];

        // DTD at 0x36: pixel clock 14850 (148.50 MHz), 1920x1080 active
        base[0x36] = 0x02;
        base[0x37] = 0x3A;
        base[0x38] = 0x80;
        base[0x39] = 0x18;
        base[0x3A] = 0x71; // H
        base[0x3B] = 0x38;
        base[0x3C] = 0x2D;
        base[0x3D] = 0x40; // V
        // Sync timing:
        //   H front porch = 88 px  → byte8 = 88, byte11 bits 7-6 = 0
        //   H sync width  = 44 px  → byte9 = 44, byte11 bits 5-4 = 0
        //   V front porch = 4 lines → byte10 bits 7-4 = 4, byte11 bits 3-2 = 0
        //   V sync width  = 5 lines → byte10 bits 3-0 = 5, byte11 bits 1-0 = 0
        base[0x3E] = 88; // byte 8: H front porch LSBs
        base[0x3F] = 44; // byte 9: H sync width LSBs
        base[0x40] = (4 << 4) | 5; // byte 10: V FP nibble | V SW nibble
        base[0x41] = 0x00; // byte 11: all MSBs zero

        // Test MSB extension: set byte11 = 0b10_01_11_10
        //   H FP MSBs = 0b10 → H front porch = (2 << 8) | 88 = 600
        //   H SW MSBs = 0b01 → H sync width  = (1 << 8) | 44 = 300
        //   V FP MSBs = 0b11 → V front porch = (3 << 4) | 4  = 52
        //   V SW MSBs = 0b10 → V sync width  = (2 << 4) | 5  = 37
        // Override byte11 for this test
        base[0x41] = 0b10_01_11_10;

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.supported_modes().len(), 1);
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.h_front_porch, 600);
        assert_eq!(mode.h_sync_width, 300);
        assert_eq!(mode.v_front_porch, 52);
        assert_eq!(mode.v_sync_width, 37);
    }

    #[test]
    fn test_dtd_and_standard_timing_of_one_mode_are_both_kept() {
        let mut base = [0u8; 128];

        // Standard timing at 0x26: 1920x1080@60 (16:9)
        // b1 = 1920/8 - 31 = 209, b2 = (3<<6) | 0 = 0xC0
        base[0x26] = 209;
        base[0x27] = 0xC0;

        // DTD at 0x36: same 1920x1080@60 with sync detail
        base[0x36] = 0x02;
        base[0x37] = 0x3A;
        base[0x38] = 0x80;
        base[0x39] = 0x18;
        base[0x3A] = 0x71;
        base[0x3B] = 0x38;
        base[0x3C] = 0x2D;
        base[0x3D] = 0x40;
        base[0x3E] = 88;
        base[0x3F] = 44;
        base[0x40] = (4 << 4) | 5;
        base[0x41] = 0x00;

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        // Two declarations: the standard timing, then the DTD with its own sync detail.
        let mut modes = caps
            .supported_modes()
            .iter()
            .filter(|m| m.width == 1920 && m.height == 1080);
        let standard = modes.next().unwrap();
        assert!(matches!(standard.source, Some(ModeSource::Standard { .. })));
        let dtd = modes.next().unwrap();
        assert!(matches!(dtd.source, Some(ModeSource::Dtd { .. })));
        assert_eq!(dtd.h_front_porch, 88);
        assert_eq!(dtd.v_front_porch, 4);
        assert!(modes.next().is_none());
    }

    #[test]
    fn test_dtd_interlace_and_image_size() {
        let mut base = [0u8; 128];
        base[0x13] = 4; // EDID 1.4: the first timing is the preferred timing

        // DTD at 0x36: 1920x1080i @ 60Hz (interlaced) with image size 527x296 mm
        // Pixel clock 7425 × 10kHz = 74.25 MHz (halved for interlace field rate)
        base[0x36] = 0x29; // pixel clock LSB (0x1D11 >> 8 = ... actually let's just set blanking)
        base[0x37] = 0x1D; // pixel clock = 0x1D29 = 7465
        // HActive=1920 (0x780), HBlank=280 (0x118)
        base[0x38] = 0x80;
        base[0x39] = 0x18;
        base[0x3A] = 0x71;
        // VActive=540 (0x21C) (field height for 1080i), VBlank=22 (0x016)
        base[0x3B] = 0x1C;
        base[0x3C] = 0x16;
        base[0x3D] = 0x20;
        // Sync/border bytes (arbitrary non-zero)
        base[0x3E] = 0x00;
        base[0x3F] = 0x00;
        base[0x40] = 0x00;
        base[0x41] = 0x00;
        // Image size: H=527mm (0x20F), V=296mm (0x128)
        // byte 12 = H LSB = 0x0F
        // byte 13 = V LSB = 0x28
        // byte 14 = (H MSN << 4) | V MSN = (0x2 << 4) | 0x1 = 0x21
        base[0x42] = 0x0F; // H image size LSB
        base[0x43] = 0x28; // V image size LSB
        base[0x44] = 0x21; // H MSN=2, V MSN=1
        // Border
        base[0x45] = 0x00;
        base[0x46] = 0x00;
        // Byte 17: bit 7 = interlaced
        base[0x47] = 0x80;

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert_eq!(caps.supported_modes().len(), 1);
        assert!(caps.supported_modes()[0].is_interlaced());
        assert_eq!(caps.preferred_image_size_mm, Some((527, 296)));
    }

    #[test]
    fn test_dtd_progressive_no_image_size() {
        let mut base = [0u8; 128];

        // DTD at 0x36: 1920x1080 @ ~60Hz, progressive, image size bytes zeroed
        base[0x36] = 0x02;
        base[0x37] = 0x3A;
        base[0x38] = 0x80;
        base[0x39] = 0x18;
        base[0x3A] = 0x71;
        base[0x3B] = 0x38;
        base[0x3C] = 0x2D;
        base[0x3D] = 0x40;
        // bytes 12-14: all zero → no image size
        // byte 17: 0 → progressive
        base[0x47] = 0x00;

        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());

        assert!(!caps.supported_modes()[0].is_interlaced());
        assert_eq!(caps.preferred_image_size_mm, None);
    }

    // Helper: build a minimal valid 1920x1080@60 DTD with byte 17 set to `flags`.
    #[cfg(any(feature = "alloc", feature = "std"))]
    fn dtd_with_byte17(flags: u8) -> VideoMode {
        let mut base = [0u8; 128];
        base[0x36] = 0x02;
        base[0x37] = 0x3A;
        base[0x38] = 0x80;
        base[0x39] = 0x18;
        base[0x3A] = 0x71;
        base[0x3B] = 0x38;
        base[0x3C] = 0x2D;
        base[0x3D] = 0x40;
        base[0x45] = 3; // h_border
        base[0x46] = 2; // v_border
        base[0x47] = flags;
        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[&base], &mut caps, &mut Vec::new());
        caps.supported_modes()[0].clone()
    }

    /// A base block with one DTD: 1920×1080, 148.50 MHz, blanking 280 × 45, and the given
    /// borders.
    fn base_with_bordered_1080p(h_border: u8, v_border: u8) -> [u8; 128] {
        let mut base = [0u8; 128];
        base[0x36] = 0x02;
        base[0x37] = 0x3A; // 14850 × 10 kHz
        base[0x38] = 0x80; // H active LSB (1920)
        base[0x39] = 0x18; // H blank LSB (280)
        base[0x3A] = 0x71; // H active MSB 7, H blank MSB 1
        base[0x3B] = 0x38; // V active LSB (1080)
        base[0x3C] = 0x2D; // V blank LSB (45)
        base[0x3D] = 0x40; // V active MSB 4, V blank MSB 0
        base[0x3E] = 88;
        base[0x3F] = 44;
        base[0x40] = (4 << 4) | 5;
        base[0x45] = h_border;
        base[0x46] = v_border;
        base[0x47] = 0x1E;
        base
    }

    fn decode_base(base: &[u8; 128]) -> DisplayCapabilities {
        let mut caps = DisplayCapabilities::default();
        BaseBlockHandler.process(&[base], &mut caps, &mut Vec::new());
        caps
    }

    /// `base_with_bordered_1080p(0, 0)` with the same timing in slot 1, sized 600 × 340 mm,
    /// in an EDID 1.4 base block (which always has a preferred timing).
    fn base_with_sized_second_dtd() -> [u8; 128] {
        let mut base = base_with_bordered_1080p(0, 0);
        base[0x13] = 4;
        base.copy_within(0x36..0x48, 0x48);
        base[0x48 + 12..0x48 + 15].copy_from_slice(&[0x58, 0x54, 0x21]);
        base
    }

    #[test]
    fn test_image_size_comes_from_the_preferred_timing_only() {
        // Slot 0 gives no size: another slot's size does not stand in for it.
        let mut base = base_with_sized_second_dtd();
        assert_eq!(decode_base(&base).preferred_image_size_mm, None);

        base[0x36 + 12..0x36 + 15].copy_from_slice(&[0x0F, 0x28, 0x21]); // 527 × 296 mm
        assert_eq!(decode_base(&base).preferred_image_size_mm, Some((527, 296)));
    }

    /// Writes `(h_mm, v_mm)` into the image-size bytes of the 18-byte descriptor at `slot`.
    fn set_image_size(base: &mut [u8; 128], slot: usize, h_mm: u16, v_mm: u16) {
        base[slot + 12] = (h_mm & 0xFF) as u8;
        base[slot + 13] = (v_mm & 0xFF) as u8;
        base[slot + 14] = (((h_mm >> 8) as u8) << 4) | (v_mm >> 8) as u8;
    }

    #[test]
    fn test_a_16_by_9_or_4_by_3_mm_size_declares_the_aspect_and_is_no_size() {
        use display_types::PictureAspect;
        for (h_mm, v_mm, aspect) in [(16, 9, PictureAspect::R16_9), (4, 3, PictureAspect::R4_3)] {
            let mut base = base_with_sized_second_dtd();
            set_image_size(&mut base, 0x36, h_mm, v_mm);
            let caps = decode_base(&base);
            assert_eq!(caps.preferred_image_size_mm, None, "{h_mm}x{v_mm}");
            assert_eq!(
                caps.preferred_timing.as_ref().unwrap().picture_aspect,
                Some(aspect),
                "{h_mm}x{v_mm}"
            );
            assert_eq!(caps.supported_modes()[0].picture_aspect, Some(aspect));
            // The second descriptor, 600 x 340 mm, is a size and declares nothing.
            assert_eq!(caps.supported_modes()[1].picture_aspect, None);
        }
    }

    #[test]
    fn test_every_dtd_declares_its_aspect_not_only_the_preferred_one() {
        use display_types::PictureAspect;
        let mut base = base_with_sized_second_dtd();
        set_image_size(&mut base, 0x48, 16, 9);
        let caps = decode_base(&base);
        assert_eq!(caps.supported_modes()[0].picture_aspect, None);
        assert_eq!(
            caps.supported_modes()[1].picture_aspect,
            Some(PictureAspect::R16_9)
        );
    }

    #[test]
    fn test_a_size_of_the_same_shape_is_a_size() {
        // 160 x 90 mm is a real panel's size; so are 9 x 16 and 3 x 4.
        for (h_mm, v_mm) in [(160, 90), (9, 16), (3, 4)] {
            let mut base = base_with_sized_second_dtd();
            set_image_size(&mut base, 0x36, h_mm, v_mm);
            let caps = decode_base(&base);
            assert_eq!(caps.preferred_image_size_mm, Some((h_mm, v_mm)));
            assert_eq!(caps.preferred_timing.as_ref().unwrap().picture_aspect, None);
        }
    }

    #[test]
    fn test_dtd_aspect_image_size_as_millimetres_reads_the_two_sizes_as_sizes() {
        use crate::model::options::{DecodeEnv, DecodeOptions, DtdAspectImageSize};
        let options =
            DecodeOptions::new().with_dtd_aspect_image_size(DtdAspectImageSize::AsMillimetres);
        let mut base = base_with_sized_second_dtd();
        set_image_size(&mut base, 0x36, 16, 9);
        assert_eq!(
            super::preferred_image_size_mm(&base, &options),
            Some((16, 9))
        );
        // The default setting reports none, and the mode declares the aspect.
        assert_eq!(
            super::preferred_image_size_mm(&base, &DecodeOptions::new()),
            None
        );
        let env = DecodeEnv::new(options, Default::default());
        let mode = super::build_dtd_mode(&base[0x36..0x48], env, &mut |_| {})
            .unwrap()
            .unwrap();
        assert_eq!(mode.picture_aspect, None);
    }

    #[test]
    fn test_preferred_timing_skips_a_display_descriptor_in_slot_0() {
        let mut base = base_with_sized_second_dtd();
        // A display product name descriptor, whose text falls where a DTD's size would be.
        base[0x36..0x48].fill(0);
        base[0x39] = 0xFC;
        base[0x3B..0x48].copy_from_slice(b"Pinball DMD\n ");
        let caps = decode_base(&base);

        // The first timing descriptor (slot 1) is the preferred timing, with its size.
        assert_eq!(caps.preferred_image_size_mm, Some((600, 340)));
        let preferred = caps.preferred_timing.unwrap();
        assert_eq!((preferred.width, preferred.height), (1920, 1080));
        assert_eq!(
            preferred.source,
            Some(ModeSource::Dtd {
                block: 0,
                area: DtdArea::Descriptors,
                index: 0
            })
        );
    }

    #[test]
    fn test_preferred_timing_is_the_decoded_first_timing() {
        let mut base = base_with_bordered_1080p(0, 0);
        base[0x13] = 4;
        let caps = decode_base(&base);

        let preferred = caps.preferred_timing.as_ref().unwrap();
        assert_eq!(preferred.pixel_clock_khz, Some(148_500));
        assert_eq!(
            preferred.source,
            Some(ModeSource::Dtd {
                block: 0,
                area: DtdArea::Descriptors,
                index: 0
            })
        );
        // The same mode as in the list.
        assert_eq!(caps.supported_modes(), core::slice::from_ref(preferred));
    }

    #[test]
    fn test_undecodable_preferred_timing_is_reported() {
        let mut base = base_with_bordered_1080p(0, 0);
        base[0x13] = 4;
        base[0x36 + 12..0x36 + 15].copy_from_slice(&[0x0F, 0x28, 0x21]); // 527 × 296 mm
        base[0x38] = 0; // H active 0 (low byte) …
        base[0x3A] &= 0x0F; // … and high nibble
        let caps = decode_base(&base);

        assert_eq!(caps.preferred_timing, None);
        assert_eq!(caps.preferred_image_size_mm, Some((527, 296)));
        // The fixture's manufacturer ID is all zero, which is not what this test is about.
        let warnings: Vec<_> = caps
            .iter_warnings()
            .filter_map(|w| w.downcast_ref::<EdidWarning>().copied())
            .filter(|w| *w != EdidWarning::InvalidManufacturerId)
            .collect();
        assert_eq!(
            warnings,
            [EdidWarning::DtdGeometryInvalid {
                h_active: 0,
                h_blank: 280,
                v_active: 1080,
                v_blank: 45
            }]
        );
    }

    fn shape_warning(w: u16, h: u16, interlaced: bool, mm: (u16, u16)) -> Option<(u32, u32)> {
        let mode = VideoMode::new(w, h, 60u32, interlaced);
        super::preferred_image_shape_warning(&mode, mm).map(|w| match w {
            EdidWarning::PreferredImageSizeShapeMismatch {
                expected_width_mm,
                expected_height_mm,
                ..
            } => (expected_width_mm, expected_height_mm),
            other => panic!("unexpected {other:?}"),
        })
    }

    #[test]
    fn test_image_shape_matches_the_pixels() {
        assert_eq!(shape_warning(1920, 1080, false, (527, 296)), None);
        assert_eq!(shape_warning(3840, 2160, false, (941, 529)), None);
        // Interlaced: the height is the frame's lines, which have the shape.
        assert_eq!(shape_warning(1920, 1080, true, (527, 296)), None);
    }

    #[test]
    fn test_image_shape_mismatch_keeps_one_side() {
        // PinReady's DMD panel: a 16:10 preferred timing on a 16:9 image area.
        assert_eq!(
            shape_warning(1280, 800, false, (575, 323)),
            Some((516, 323))
        );
        assert_eq!(
            shape_warning(1920, 1080, false, (527, 400)),
            Some((527, 296))
        );
    }

    #[test]
    fn test_image_shape_not_checked_below_100_mm() {
        assert_eq!(shape_warning(1920, 1080, false, (99, 400)), None);
    }

    #[test]
    fn test_preferred_timing_warnings_are_reported_once() {
        let mut base = base_with_bordered_1080p(2, 2);
        base[0x13] = 4;
        let caps = decode_base(&base);

        assert!(caps.preferred_timing.is_some());
        assert_eq!(borders_warnings(&caps).len(), 1);
    }

    #[test]
    fn test_preferred_timing_is_its_dtd_beside_a_standard_timing_of_the_mode() {
        let mut base = base_with_bordered_1080p(0, 0);
        base[0x13] = 4;
        base[0x26] = 209; // standard timing 1920×1080 @ 60 Hz
        base[0x27] = 0xC0;
        let caps = decode_base(&base);

        // The preferred timing is the DTD's declaration, the second in address order.
        assert_eq!(caps.preferred_timing.as_ref().unwrap().h_front_porch, 88);
        assert_eq!(caps.supported_modes().len(), 2);
        assert!(matches!(
            caps.supported_modes()[0].source,
            Some(ModeSource::Standard { .. })
        ));
        assert_eq!(
            caps.preferred_timing.as_ref(),
            caps.supported_modes().get(1)
        );
    }

    #[test]
    fn test_preferred_timing_follows_the_edid_version_and_feature_bit() {
        // (revision, feature byte, has a preferred timing)
        for (revision, features, preferred) in [
            (3, 0x00, false), // EDID 1.3 without the bit
            (3, 0x02, true),  // EDID 1.3 with it
            (4, 0x00, true),  // EDID 1.4: always (the bit means "native")
            (4, 0x02, true),
        ] {
            let mut base = base_with_sized_second_dtd();
            base[0x13] = revision;
            base[0x18] = features;
            base[0x36 + 12..0x36 + 15].copy_from_slice(&[0x0F, 0x28, 0x21]); // 527 × 296 mm
            let caps = decode_base(&base);

            assert_eq!(
                caps.preferred_timing.is_some(),
                preferred,
                "1.{revision} {features:#x}"
            );
            let size = preferred.then_some((527, 296));
            assert_eq!(
                caps.preferred_image_size_mm, size,
                "1.{revision} {features:#x}"
            );
            // The timing itself is decoded either way.
            assert!(caps.supported_modes().iter().any(|m| m.width == 1920));
        }
    }

    fn borders_warnings(caps: &DisplayCapabilities) -> Vec<EdidWarning> {
        caps.iter_warnings()
            .filter_map(|w| w.downcast_ref::<EdidWarning>().copied())
            .filter(|w| matches!(w, EdidWarning::DtdBordersAmbiguous { .. }))
            .collect()
    }

    #[test]
    fn test_dtd_h_blank_without_borders() {
        let caps = decode_base(&base_with_bordered_1080p(0, 0));
        assert_eq!(caps.supported_modes()[0].h_blank, Some(280));
        assert!(borders_warnings(&caps).is_empty());
    }

    #[test]
    fn test_dtd_h_blank_with_borders_reads_edid_1_3() {
        // EDID 1.3: the 280 of blanking include 8 + 8 pixels of border.
        let caps = decode_base(&base_with_bordered_1080p(8, 2));
        let mode = &caps.supported_modes()[0];
        assert_eq!(mode.h_blank, Some(264));
        assert_eq!(mode.h_border, 8);
        // The refresh rate takes the same reading: 148.5 MHz / (2200 × 1125) = 60 Hz.
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        // An assumption, not a settled reading.
        assert_eq!(mode.dtd_border_reading, None);
        assert_eq!(
            borders_warnings(&caps),
            [EdidWarning::DtdBordersAmbiguous {
                h_border: 8,
                v_border: 2
            }]
        );
    }

    #[test]
    fn test_dtd_borders_wider_than_blanking_leave_h_blank_unset() {
        // 2 × 150 > 280: no reading fits.
        let caps = decode_base(&base_with_bordered_1080p(150, 0));
        assert_eq!(caps.supported_modes()[0].h_blank, None);
        assert_eq!(borders_warnings(&caps).len(), 1);
    }

    fn inconsistent_warnings(caps: &DisplayCapabilities) -> Vec<EdidWarning> {
        caps.iter_warnings()
            .filter_map(|w| w.downcast_ref::<EdidWarning>().copied())
            .filter(|w| matches!(w, EdidWarning::DtdBlankingInconsistent { .. }))
            .collect()
    }

    #[test]
    fn test_dtd_border_boundary_against_porch_and_sync() {
        // Blanking 280, front porch 88, sync 44: the 1.3 reading needs 280 − 2b ≥ 132.
        let caps = decode_base(&base_with_bordered_1080p(74, 0)); // 280 − 148 = 132
        assert_eq!(caps.supported_modes()[0].h_blank, Some(132));
        assert!(inconsistent_warnings(&caps).is_empty());

        let caps = decode_base(&base_with_bordered_1080p(75, 0)); // 280 − 150 = 130
        assert_eq!(caps.supported_modes()[0].h_blank, None);
        assert_eq!(
            inconsistent_warnings(&caps),
            [EdidWarning::DtdBlankingInconsistent {
                blanking: 280,
                h_border: 75,
                h_front_porch: 88,
                h_sync_width: 44
            }]
        );
        // Both warnings: the borders are ambiguous, and the 1.3 reading impossible.
        assert_eq!(borders_warnings(&caps).len(), 1);
    }

    #[test]
    fn test_dtd_without_borders_but_blanking_too_short() {
        // Front porch 200 + sync 100 in a blanking of 280: malformed, h_blank not guessed.
        let mut base = base_with_bordered_1080p(0, 0);
        base[0x3E] = 200;
        base[0x3F] = 100;
        let caps = decode_base(&base);
        assert_eq!(caps.supported_modes()[0].h_blank, None);
        assert_eq!(inconsistent_warnings(&caps).len(), 1);
        assert!(borders_warnings(&caps).is_empty());
    }

    #[test]
    fn test_dtd_sink_path_forwards_every_warning() {
        use crate::model::capabilities::ModeSink;
        #[derive(Default)]
        struct Collect(Vec<EdidWarning>, Vec<VideoMode>);
        impl ModeSink for Collect {
            fn push_mode(&mut self, mode: VideoMode) {
                self.1.push(mode);
            }
            fn push_displayid_preferred(&mut self, _: ModeSource) {}
            fn push_warning(&mut self, w: EdidWarning) {
                self.0.push(w);
            }
        }
        let base = base_with_bordered_1080p(80, 2); // ambiguous, and 280 − 160 < 132
        let mut sink = Collect::default();
        super::decode_dtd_slot_into_sink(
            &base[0x36..0x48],
            &mut sink,
            Some(0),
            0,
            crate::model::options::DecodeEnv::default(),
        );
        assert_eq!(sink.1.len(), 1);
        assert_eq!(sink.1[0].h_blank, None);
        assert!(matches!(
            sink.0[..],
            [
                EdidWarning::DtdBordersAmbiguous { .. },
                EdidWarning::DtdBlankingInconsistent { .. }
            ]
        ));
    }

    /// Decodes the DTD of `base_with_bordered_1080p` under `policy`.
    fn decode_dtd(base: &[u8; 128], policy: DtdBorderPolicy) -> (VideoMode, Vec<EdidWarning>) {
        let mut warnings = Vec::new();
        let env = crate::model::options::DecodeEnv::new(
            crate::model::options::DecodeOptions::new().with_dtd_border_policy(policy),
            Default::default(),
        );
        let mode = super::build_dtd_mode(&base[0x36..0x48], env, &mut |w| warnings.push(w))
            .unwrap()
            .unwrap();
        (mode, warnings)
    }

    #[test]
    fn test_dtd_fixed_edid_1_4_puts_borders_outside_the_blanking() {
        let policy = DtdBorderPolicy::Fixed(DtdBorderReading::Edid14);
        let (mode, warnings) = decode_dtd(&base_with_bordered_1080p(8, 2), policy);
        // The 280 of blanking exclude the borders.
        assert_eq!(mode.h_blank, Some(280));
        // 148.5 MHz / ((1920 + 280 + 16) × (1080 + 45 + 4)) = 59.36 Hz exactly.
        assert_eq!(mode.refresh_rate.map(RefreshRate::rounded_hz), Some(59));
        assert_eq!(mode.dtd_border_reading, Some(DtdBorderReading::Edid14));
        // Settled, so not ambiguous.
        assert!(warnings.is_empty());
    }

    #[test]
    fn test_dtd_fixed_edid_1_3_matches_unsettled_without_the_warning() {
        let base = base_with_bordered_1080p(8, 2);
        let (fixed, warnings) = decode_dtd(&base, DtdBorderPolicy::Fixed(DtdBorderReading::Edid13));
        let (unsettled, _) = decode_dtd(&base, DtdBorderPolicy::Unsettled);
        assert_eq!(fixed.h_blank, Some(264));
        assert_eq!(fixed.dtd_border_reading, Some(DtdBorderReading::Edid13));
        assert_eq!(
            fixed,
            unsettled.with_dtd_border_reading(DtdBorderReading::Edid13)
        );
        assert!(warnings.is_empty());
    }

    #[test]
    fn test_dtd_fixed_edid_1_4_fits_where_edid_1_3_cannot() {
        // 2 × 150 > 280 under 1.3; under 1.4 the blanking holds porch 88 and sync 44.
        let base = base_with_bordered_1080p(150, 0);
        let (mode, warnings) = decode_dtd(&base, DtdBorderPolicy::Fixed(DtdBorderReading::Edid14));
        assert_eq!(mode.h_blank, Some(280));
        assert!(warnings.is_empty());

        let (mode, warnings) = decode_dtd(&base, DtdBorderPolicy::Fixed(DtdBorderReading::Edid13));
        assert_eq!(mode.h_blank, None);
        assert!(matches!(
            warnings[..],
            [EdidWarning::DtdBlankingInconsistent { .. }]
        ));
    }

    #[test]
    fn test_dtd_fixed_edid_1_4_still_checks_porch_and_sync() {
        // Front porch 200 + sync 100 do not fit a blanking of 280 under either reading.
        let mut base = base_with_bordered_1080p(8, 0);
        base[0x3E] = 200;
        base[0x3F] = 100;
        let (mode, warnings) = decode_dtd(&base, DtdBorderPolicy::Fixed(DtdBorderReading::Edid14));
        assert_eq!(mode.h_blank, None);
        assert!(matches!(
            warnings[..],
            [EdidWarning::DtdBlankingInconsistent { blanking: 280, .. }]
        ));
    }

    #[test]
    fn test_dtd_without_borders_is_the_same_under_every_policy() {
        let base = base_with_bordered_1080p(0, 0);
        let (unsettled, _) = decode_dtd(&base, DtdBorderPolicy::Unsettled);
        for reading in [DtdBorderReading::Edid13, DtdBorderReading::Edid14] {
            let (fixed, warnings) = decode_dtd(&base, DtdBorderPolicy::Fixed(reading));
            assert_eq!(fixed, unsettled.clone().with_dtd_border_reading(reading));
            assert!(warnings.is_empty());
        }
    }

    #[test]
    fn test_dtd_border() {
        let mode = dtd_with_byte17(0x1E); // progressive, digital separate, positive/positive
        assert_eq!(mode.h_border, 3);
        assert_eq!(mode.v_border, 2);
    }

    #[test]
    fn test_dtd_stereo() {
        use crate::model::capabilities::StereoMode;
        // bits 6-5 = 00: no stereo
        assert_eq!(dtd_with_byte17(0x1E).stereo, StereoMode::None);
        // bits 6-5 = 01, bit 0 = 0: field sequential right first
        assert_eq!(
            dtd_with_byte17(0x3E).stereo,
            StereoMode::FieldSequentialRightFirst
        );
        // bits 6-5 = 10, bit 0 = 0: field sequential left first
        assert_eq!(
            dtd_with_byte17(0x5E).stereo,
            StereoMode::FieldSequentialLeftFirst
        );
        // bits 6-5 = 01, bit 0 = 1: 2-way interleaved right even
        assert_eq!(
            dtd_with_byte17(0x3F).stereo,
            StereoMode::TwoWayInterleavedRightEven
        );
        // bits 6-5 = 10, bit 0 = 1: 2-way interleaved left even
        assert_eq!(
            dtd_with_byte17(0x5F).stereo,
            StereoMode::TwoWayInterleavedLeftEven
        );
        // bits 6-5 = 11, bit 0 = 0: 4-way interleaved
        assert_eq!(dtd_with_byte17(0x7E).stereo, StereoMode::FourWayInterleaved);
        // bits 6-5 = 11, bit 0 = 1: side-by-side
        assert_eq!(
            dtd_with_byte17(0x7F).stereo,
            StereoMode::SideBySideInterleaved
        );
    }

    #[test]
    fn test_dtd_sync_types() {
        use crate::model::capabilities::SyncDefinition;
        // Analog composite, no serrations, sync on green: bits 4-1 = 0b0000
        assert_eq!(
            dtd_with_byte17(0x00).sync,
            Some(SyncDefinition::AnalogComposite {
                serrations: false,
                sync_on_all_rgb: false
            })
        );
        // Analog composite, serrations, sync on all RGB: bits 4-1 = 0b0011
        assert_eq!(
            dtd_with_byte17(0x06).sync,
            Some(SyncDefinition::AnalogComposite {
                serrations: true,
                sync_on_all_rgb: true
            })
        );
        // Bipolar analog composite, no serrations, sync on all RGB: bits 4-1 = 0b0101 (0x0A)
        assert_eq!(
            dtd_with_byte17(0x0A).sync,
            Some(SyncDefinition::BipolarAnalogComposite {
                serrations: false,
                sync_on_all_rgb: true
            })
        );
        // Digital composite, no serrations, H-sync negative: bits 4-1 = 0b1000
        assert_eq!(
            dtd_with_byte17(0x10).sync,
            Some(SyncDefinition::DigitalComposite {
                serrations: false,
                h_sync_positive: false
            })
        );
        // Digital composite, serrations, H-sync positive: bits 4-1 = 0b1011
        assert_eq!(
            dtd_with_byte17(0x16).sync,
            Some(SyncDefinition::DigitalComposite {
                serrations: true,
                h_sync_positive: true
            })
        );
        // Digital separate, V-sync negative, H-sync negative: bits 4-1 = 0b1100
        assert_eq!(
            dtd_with_byte17(0x18).sync,
            Some(SyncDefinition::DigitalSeparate {
                v_sync_positive: false,
                h_sync_positive: false
            })
        );
        // Digital separate, V-sync positive, H-sync positive: bits 4-1 = 0b1111
        assert_eq!(
            dtd_with_byte17(0x1E).sync,
            Some(SyncDefinition::DigitalSeparate {
                v_sync_positive: true,
                h_sync_positive: true
            })
        );
    }

    #[test]
    fn a_standard_timing_dmt_lists_is_its_dmt_entry() {
        use super::{DecodeOptions, decode_standard_timing_entry, dmt_mode_without_source};
        for (code, id, aspect) in [
            ([0x61, 0x40], 0x10, display_types::PictureAspect::R4_3),
            ([0xD1, 0xC0], 0x52, display_types::PictureAspect::R16_9),
            ([0xE1, 0xC0], 0x54, display_types::PictureAspect::R16_9),
        ] {
            let mode = decode_standard_timing_entry(
                code[0],
                code[1],
                (1, 4),
                false,
                &DecodeOptions::new(),
            )
            .unwrap();
            assert_eq!(
                mode,
                dmt_mode_without_source(DmtId::new(id))
                    .unwrap()
                    .with_picture_aspect(aspect),
                "{code:02x?}"
            );
            assert!(mode.pixel_clock_khz.is_some());
            assert_eq!(mode.source, None);
        }
        // (81, 00)h is 1280 x 800 @ 60 Hz's code: DMT 0x1C, not the reduced-blanking 0x1B.
        let mode =
            decode_standard_timing_entry(0x81, 0x00, (1, 4), false, &DecodeOptions::new()).unwrap();
        // The mode is DMT's and has DMT's aspect, though the bits `00` read 1:1 before 1.3.
        assert_eq!(
            mode,
            dmt_mode_without_source(DmtId::new(0x1C))
                .unwrap()
                .with_picture_aspect(display_types::PictureAspect::R16_10)
        );
    }

    #[test]
    fn a_dmt_code_is_its_dmt_entry_before_edid_1_3_too() {
        use super::{DecodeOptions, decode_standard_timing_entry, dmt_mode_without_source};
        // Aspect bits 00, which mean 1:1 before EDID 1.3; the code is DMT 0x1C's all the same.
        let mode =
            decode_standard_timing_entry(0x81, 0x00, (1, 2), false, &DecodeOptions::new()).unwrap();
        // The mode is DMT's and has DMT's aspect, though the bits `00` read 1:1 before 1.3.
        assert_eq!(
            mode,
            dmt_mode_without_source(DmtId::new(0x1C))
                .unwrap()
                .with_picture_aspect(display_types::PictureAspect::R16_10)
        );
    }

    #[test]
    fn a_standard_timing_dmt_does_not_list_is_its_size_and_rate() {
        use super::{DecodeOptions, decode_standard_timing_entry, dmt_id_from_std_code};
        // (A9, 00)h: 1600 pixels, aspect 00, 60 Hz; no DMT entry has this code.
        assert_eq!(dmt_id_from_std_code([0xA9, 0x00]), None);
        let at_1_3 =
            decode_standard_timing_entry(0xA9, 0x00, (1, 3), false, &DecodeOptions::new()).unwrap();
        assert_eq!(
            at_1_3,
            VideoMode::new(1600, 1000, 60u32, false)
                .with_picture_aspect(display_types::PictureAspect::R16_10)
        );
        let at_1_2 =
            decode_standard_timing_entry(0xA9, 0x00, (1, 2), false, &DecodeOptions::new()).unwrap();
        assert_eq!(
            at_1_2,
            VideoMode::new(1600, 1600, 60u32, false)
                .with_picture_aspect(display_types::PictureAspect::R1_1)
        );
        // 1280 x 1024 (5:4) @ 70 Hz: a size DMT has, at a rate it has no code for.
        let other_rate =
            decode_standard_timing_entry(0x81, 0x80 | 10, (1, 4), false, &DecodeOptions::new())
                .unwrap();
        assert_eq!(
            other_rate,
            VideoMode::new(1280, 1024, 70u32, false)
                .with_picture_aspect(display_types::PictureAspect::R5_4)
        );
    }

    #[test]
    fn unused_standard_timing_codes_decode_to_nothing() {
        use super::{DecodeOptions, decode_standard_timing_entry};
        assert_eq!(
            decode_standard_timing_entry(0x01, 0x01, (1, 4), false, &DecodeOptions::new()),
            None
        );
        assert_eq!(
            decode_standard_timing_entry(0x00, 0x40, (1, 4), false, &DecodeOptions::new()),
            None
        );
        // Byte 1 01h with another byte 2 is 256 pixels (E-EDID Table 3.19).
        let mode =
            decode_standard_timing_entry(0x01, 0x40, (1, 4), false, &DecodeOptions::new()).unwrap();
        assert_eq!(
            mode,
            VideoMode::new(256, 192, 60u32, false)
                .with_picture_aspect(display_types::PictureAspect::R4_3)
        );
    }

    #[test]
    fn standard_timing_settings_change_only_their_codes() {
        use super::{
            DecodeOptions, Standard248Pixels, Standard256Pixels, StandardAsciiSpaces,
            StandardAspect00, decode_standard_timing_entry, dmt_mode_without_source,
        };
        let default = DecodeOptions::new();
        let decode = |b1, b2, version, options: &DecodeOptions| {
            decode_standard_timing_entry(b1, b2, version, false, options)
        };
        // Byte 1 00h: unused by default, 248 pixels under `Decode`; 00 00 unused either way.
        let decode_248 = DecodeOptions::new().with_standard_248_pixels(Standard248Pixels::Decode);
        assert_eq!(decode(0x00, 0x40, (1, 4), &default), None);
        assert_eq!(
            decode(0x00, 0x40, (1, 4), &decode_248),
            Some(
                VideoMode::new(248, 186, 60u32, false)
                    .with_picture_aspect(display_types::PictureAspect::R4_3)
            )
        );
        assert_eq!(decode(0x00, 0x00, (1, 4), &decode_248), None);
        // Byte 1 01h: 256 pixels by default, skipped under `Skip`.
        let skip_256 = DecodeOptions::new().with_standard_256_pixels(Standard256Pixels::Skip);
        assert!(decode(0x01, 0x40, (1, 4), &default).is_some());
        assert_eq!(decode(0x01, 0x40, (1, 4), &skip_256), None);
        // 20h 20h: 504 x 315 @ 92 Hz (aspect 00, EDID 1.4) by default, unused under `Unused`.
        let spaces = DecodeOptions::new().with_standard_ascii_spaces(StandardAsciiSpaces::Unused);
        assert_eq!(
            decode(0x20, 0x20, (1, 4), &default),
            Some(
                VideoMode::new(504, 315, 92u32, false)
                    .with_picture_aspect(display_types::PictureAspect::R16_10)
            )
        );
        assert_eq!(decode(0x20, 0x20, (1, 4), &spaces), None);
        // Aspect 00 before EDID 1.3: 1:1 by default, 16:10 under `SixteenTen`.
        let wide = DecodeOptions::new().with_standard_aspect_00(StandardAspect00::SixteenTen);
        assert_eq!(
            decode(0xA9, 0x00, (1, 2), &wide),
            Some(
                VideoMode::new(1600, 1000, 60u32, false)
                    .with_picture_aspect(display_types::PictureAspect::R16_10)
            )
        );
        // None of them touches a code DMT lists, or another code.
        let all = skip_256
            .with_standard_ascii_spaces(StandardAsciiSpaces::Unused)
            .with_standard_aspect_00(StandardAspect00::SixteenTen);
        assert_eq!(
            decode(0x81, 0x00, (1, 2), &all),
            dmt_mode_without_source(DmtId::new(0x1C))
                .map(|m| m.with_picture_aspect(display_types::PictureAspect::R16_10))
        );
        assert_eq!(
            decode(0x81, 0x80 | 10, (1, 4), &all),
            decode(0x81, 0x80 | 10, (1, 4), &default)
        );
    }
    #[test]
    fn standard_dmt_match_readings_pick_their_entries() {
        use super::{
            DecodeOptions, StandardDmtMatch, decode_standard_timing_entry, dmt_mode_without_source,
        };
        let by_code = DecodeOptions::new();
        let linux = DecodeOptions::new()
            .with_standard_dmt_match(StandardDmtMatch::SizeAndRateReducedWhenSupported);
        let nvidia =
            DecodeOptions::new().with_standard_dmt_match(StandardDmtMatch::SizeAndRateNormalFirst);
        // Which entry matches is the question here; the aspect has its own tests.
        let d = |b1, b2, rb, o: &DecodeOptions| {
            decode_standard_timing_entry(b1, b2, (1, 4), rb, o).map(|mut mode| {
                mode.picture_aspect = None;
                mode
            })
        };
        let dmt = |id: u16| dmt_mode_without_source(DmtId::new(id));
        // 1280 x 800 @ 60 (81 00): 0x1C by code; 0x1B (RB) under Linux when supported.
        assert_eq!(d(0x81, 0x00, true, &by_code), dmt(0x1C));
        assert_eq!(d(0x81, 0x00, true, &linux), dmt(0x1B));
        assert_eq!(d(0x81, 0x00, false, &linux), dmt(0x1C));
        assert_eq!(d(0x81, 0x00, true, &nvidia), dmt(0x1C));
        // 640 x 480 @ 72 (31 4C): Linux computes 0x05 at 73 Hz, so no match.
        assert_eq!(d(0x31, 0x4C, true, &by_code), dmt(0x05));
        assert_eq!(
            d(0x31, 0x4C, true, &linux),
            Some(VideoMode::new(640, 480, 72u32, false))
        );
        assert_eq!(d(0x31, 0x4C, true, &nvidia), dmt(0x05));
        // 1024 x 768 @ 87 (61 5B): no code; Linux matches the interlaced 0x0F, NVIDIA nothing.
        let size_only = Some(VideoMode::new(1024, 768, 87u32, false));
        assert_eq!(d(0x61, 0x5B, false, &by_code), size_only);
        assert_eq!(d(0x61, 0x5B, false, &linux), dmt(0x0F));
        assert_eq!(d(0x61, 0x5B, false, &nvidia), size_only);
        // 800 x 600 @ 120 RB (45 7C), no code: Linux only when RB is supported, NVIDIA always.
        assert_eq!(
            d(0x45, 0x7C, false, &linux),
            Some(VideoMode::new(800, 600, 120u32, false))
        );
        assert_eq!(d(0x45, 0x7C, true, &linux), dmt(0x0D));
        assert_eq!(d(0x45, 0x7C, false, &nvidia), dmt(0x0D));
        // 1600 x 900 @ 60 (A9 C0): Linux's test calls 0x53 not RB, so it matches either way.
        assert_eq!(d(0xA9, 0xC0, false, &linux), dmt(0x53));
    }

    /// A standard timing's source is its position in bytes 26h–35h, unused codes counted,
    /// and the DMT ID Table 2-1 gives its code, whatever DMT entry an option decodes it as.
    #[test]
    fn standard_timing_sources_are_positions_and_table_2_1_ids() {
        use super::{DecodeOptions, StandardDmtMatch, decode_standard_timings};
        let mut base = [0u8; 128];
        (base[0x12], base[0x13]) = (1, 4); // EDID 1.4: aspect 00 is 16:10
        base[0x26..0x36].fill(0x01);
        // Index 0 unused; 1: 81 00, DMT 0x1C's code; 2: 61 5B, 1024 x 768 @ 87, no DMT code.
        base[0x28..0x2C].copy_from_slice(&[0x81, 0x00, 0x61, 0x5B]);
        // Index 7, the last (34h–35h): D1 C0, DMT 0x52's code.
        base[0x34..0x36].copy_from_slice(&[0xD1, 0xC0]);
        let linux = DecodeOptions::new()
            .with_standard_dmt_match(StandardDmtMatch::SizeAndRateReducedWhenSupported);
        let mut caps = DisplayCapabilities::default();
        decode_standard_timings(&base, &mut caps, DecodeEnv::new(linux, Default::default()));

        let standard = |index, id: Option<u16>| ModeSource::Standard {
            place: None,
            index,
            dmt_id: id.map(DmtId::new),
        };
        let dmt = |id, aspect| {
            super::dmt_mode_without_source(DmtId::new(id))
                .unwrap()
                .with_picture_aspect(aspect)
        };
        use display_types::PictureAspect::{R4_3, R16_9, R16_10};
        assert_eq!(
            caps.supported_modes(),
            [
                dmt(0x1C, R16_10).with_source(standard(1, Some(0x1C))),
                // Linux's size-and-rate match finds the interlaced DMT 0x0F; the code is not
                // its code, so the source has no DMT ID.
                dmt(0x0F, R4_3).with_source(standard(2, None)),
                dmt(0x52, R16_9).with_source(standard(7, Some(0x52))),
            ]
        );
    }
}
