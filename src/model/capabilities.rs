use crate::model::diagnostics::EdidWarning;
use crate::model::manufacture::{ManufacturerId, MonitorString};
use crate::model::options::{DecodeEnv, DecodeOptions, EdidFacts, FieldRule, Scan};
use crate::model::warnings::InlineWarnings;

pub use display_types::{
    CvtAlgorithm, ModeSource, RefreshRate, StereoMode, SyncDefinition, TypeIxStereoMode, VideoMode,
};
// `ModeSource`'s parts, so a caller can build and match a source without naming display-types.
pub use display_types::{
    CvtRate, CvtRates, DescriptorPlace, DisplayIdContainer, DisplayIdTiming, DmtId, DtdArea,
    EstablishedIiiTiming, EstablishedIiiTimings, EstablishedTiming, EstablishedTimings, HdmiVic,
    TimingCode, Vic,
};
// From its module: display-types re-exports it at the root only with `alloc`.
#[cfg(any(feature = "alloc", feature = "std"))]
pub use display_types::ExtensionData;
pub use display_types::capabilities::DisplayCapabilities;

/// Sink for mode and warning writes from extension handlers.
///
/// Implemented by [`DisplayCapabilities`] (alloc builds, writes to `Vec`) and
/// `StaticDisplayCapabilities` (no_alloc builds, writes to a fixed array). Both handler traits —
#[cfg_attr(
    any(feature = "alloc", feature = "std"),
    doc = " [`ExtensionHandler`][crate::ExtensionHandler] and `StaticExtensionHandler` — write their output"
)]
#[cfg_attr(
    not(any(feature = "alloc", feature = "std")),
    doc = " `ExtensionHandler` and `StaticExtensionHandler` — write their output"
)]
/// through this trait so the core parsing logic is shared across build configurations.
pub trait ModeSink {
    /// Push a decoded video mode. [`DisplayCapabilities`] and `StaticDisplayCapabilities`
    /// merge it the same way: when an entry is the same mode (the same width, height and
    /// scan, the rate to the hertz, and the same frame total where both are known), the
    /// entry is kept and the new mode dropped, unless the new mode is a DTD and the entry
    /// is not, the new mode has a timing (a pixel clock) and the entry has none, or both have
    /// a timing and only the new mode has a source; then the new mode takes its place.
    ///
    /// A DTD is recognised by its source (`ModeSource::Dtd`): a DTD decoded without a block
    /// number has no source and takes over only an entry without a timing, whereas
    /// `DisplayCapabilities`' DTD decoder replaces a matching non-DTD entry either way. The
    /// built-in pipelines always supply block numbers.
    fn push_mode(&mut self, mode: VideoMode);
    /// Push a non-fatal warning encountered while processing a block.
    fn push_warning(&mut self, w: EdidWarning);
}

/// Output context passed to [`StaticExtensionHandler::process`][crate::StaticExtensionHandler].
///
/// Handlers write decoded data through this type rather than directly to a sink trait object.
/// This allows the context to grow over time — additional sink types can be added as
/// `Option` fields without changing the handler trait signature.
///
/// Currently wraps a [`ModeSink`] for video mode and warning output, the run's
/// [`DecodeOptions`] and the EDID block number of each block. Future fields will provide access to identity, colorimetry, and other
/// sink types as the static pipeline is extended.
pub struct StaticContext<'a> {
    modes: &'a mut dyn ModeSink,
    options: DecodeOptions,
    facts: EdidFacts,
    block_numbers: &'a [u8],
    vic_counts: VicCounts,
}

/// How many VICs CTA-861 data block collections declared: SVDs, and Y420 Video Data Block
/// VICs, each decoded into a mode or not.
///
/// An SVD's or a Y420 VDB VIC's index is its position in `Cea861Capabilities::vics` or
/// `y420_vics`, the list a YCbCr 4:2:0 Capability Map's bits index. Every pipeline numbers
/// as Linux DRM lists them (see [`edid_facts`][crate::edid_facts]): the CTA-861 extensions'
/// VICs in block order, then those of the CTA blocks inside DisplayID extensions (`0x81`) in
/// block order, from [`EdidFacts::cta_extension_svds`] and `cta_extension_y420_vics` on,
/// whatever order the blocks sit in or the handlers run in.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CtaVicCounts {
    /// SVDs, decoded into a mode or not.
    pub(crate) svds: usize,
    /// Y420 Video Data Block VICs, decoded into a mode or not.
    #[cfg(any(feature = "alloc", feature = "std"))]
    pub(crate) y420_vics: usize,
}

impl CtaVicCounts {
    /// Where the VICs of the CTA blocks inside DisplayID extensions are numbered from: after
    /// every CTA-861 extension's.
    pub(crate) fn displayid_start(facts: EdidFacts) -> Self {
        Self {
            svds: usize::from(facts.cta_extension_svds),
            #[cfg(any(feature = "alloc", feature = "std"))]
            y420_vics: usize::from(facts.cta_extension_y420_vics),
        }
    }
}

/// The VICs decoded so far, kept apart by where they are numbered from ([`CtaVicCounts`]):
/// the CTA-861 extensions' and the DisplayID CTA blocks'. The static dispatch carries them
/// from one [`StaticContext`] to the next.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct VicCounts {
    /// In CTA-861 extension blocks.
    pub(crate) cta_extensions: CtaVicCounts,
    /// In the CTA blocks inside DisplayID extensions.
    pub(crate) displayid: CtaVicCounts,
}

impl<'a> StaticContext<'a> {
    /// Creates a new context backed by `modes`, with the default [`DecodeOptions`] and no
    /// block numbers.
    pub fn new(modes: &'a mut dyn ModeSink) -> Self {
        Self {
            modes,
            options: DecodeOptions::new(),
            facts: EdidFacts::default(),
            block_numbers: &[],
            vic_counts: VicCounts::default(),
        }
    }

    /// Sets the decode options, returning the updated context.
    pub fn with_options(mut self, options: DecodeOptions) -> Self {
        self.options = options;
        self
    }

    /// Sets the facts known about the EDID before its base block was decoded, returning
    /// the updated context. [`edid_facts`][crate::edid_facts] gathers them. A context without
    /// facts reads every Detailed Timing Descriptor with VIC 39's timing as unlisted, and
    /// warns.
    pub const fn with_facts(mut self, facts: EdidFacts) -> Self {
        self.facts = facts;
        self
    }

    /// Sets the block numbers, returning the updated context: `block_numbers[i]` is the
    /// EDID block number (0 for the base block, `n` for the `n`th block after it) of the
    /// handler's `blocks[i]`.
    pub fn with_block_numbers(mut self, block_numbers: &'a [u8]) -> Self {
        self.block_numbers = block_numbers;
        self
    }

    /// The EDID block number of the handler's `blocks[i]`; `None` when the context was
    /// built without block numbers or `i` is out of range.
    pub fn block_number(&self, i: usize) -> Option<u8> {
        self.block_numbers.get(i).copied()
    }

    /// The options the caller decodes with. A handler applies them to the data it decodes,
    /// e.g. [`dtd_border_policy`][DecodeOptions::dtd_border_policy] to any Detailed Timing
    /// Descriptor in its blocks.
    pub fn options(&self) -> &DecodeOptions {
        &self.options
    }

    /// The facts known about the EDID before its base block was decoded.
    pub fn facts(&self) -> EdidFacts {
        self.facts
    }

    /// The options and facts the decoders take.
    pub(crate) fn env(&self) -> DecodeEnv {
        DecodeEnv::new(self.options, self.facts)
    }

    /// Sets the VICs counted so far, returning the updated context.
    pub(crate) fn with_vic_counts(mut self, counts: VicCounts) -> Self {
        self.vic_counts = counts;
        self
    }

    /// The VICs counted so far.
    pub(crate) fn vic_counts(&self) -> VicCounts {
        self.vic_counts
    }

    /// Records the VICs counted after the handler's blocks.
    pub(crate) fn set_vic_counts(&mut self, counts: VicCounts) {
        self.vic_counts = counts;
    }

    /// Pushes a decoded video mode. Duplicate modes are silently ignored.
    pub fn push_mode(&mut self, mode: VideoMode) {
        self.modes.push_mode(mode);
    }

    /// Pushes a non-fatal warning encountered while processing a block.
    pub fn push_warning(&mut self, w: EdidWarning) {
        self.modes.push_warning(w);
    }
}

impl ModeSink for StaticContext<'_> {
    fn push_mode(&mut self, mode: VideoMode) {
        self.modes.push_mode(mode);
    }

    fn push_warning(&mut self, w: EdidWarning) {
        self.modes.push_warning(w);
    }
}

/// `ModeSink` implementation for `DisplayCapabilities` (alloc/std builds only).
///
/// `push_mode` merges modes as the static pipeline does (`merge_mode`): a mode that is the
/// same mode as an entry (`same_mode`) takes over the entry when it is a DTD and the entry
/// is not, has a timing (a pixel clock) and the entry has none, or has a source where both
/// have a timing and the entry has none, and is dropped otherwise.
/// `push_warning` delegates to the inherent `push_warning` method from display-types.
#[cfg(any(feature = "alloc", feature = "std"))]
impl ModeSink for DisplayCapabilities {
    fn push_mode(&mut self, mode: VideoMode) {
        merge_mode(&mut self.supported_modes, mode);
    }

    fn push_warning(&mut self, w: EdidWarning) {
        // Calls DisplayCapabilities::push_warning from display-types (inherent method).
        // Inherent methods take priority over trait methods in method resolution,
        // so this calls the display-types method, not this trait impl recursively.
        self.push_warning(w);
    }
}

/// No-alloc display capability model derived from a parsed EDID.
///
/// Contains the same scalar fields as [`DisplayCapabilities`] plus a fixed-capacity mode list.
/// Use `MAX_MODES` to set the maximum number of video modes that can be stored; 64 is a
/// reasonable default for most displays (real displays rarely declare more than ~40 modes).
/// Modes beyond the capacity are not stored but counted in
/// [`modes_dropped`][Self::modes_dropped]. Warnings are capped at
/// [`MAX_STATIC_WARNINGS`]; those beyond it are counted in
/// [`warnings_dropped`][Self::warnings_dropped].
///
/// Produced by `capabilities_from_edid_static`.
///
/// # Stack size
///
/// Each mode slot takes 56 bytes, and the other fields about 480 bytes on a 32-bit target
/// (560 on a 64-bit one): at `MAX_MODES = 64` this struct is about 4 KB (4,064 bytes on
/// `thumbv7em-none-eabi`, 4,144 on x86-64). On targets with very limited stack
/// space, consider placing the value in a `static mut` or a statically-allocated buffer
/// rather than on the stack.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct StaticDisplayCapabilities<const MAX_MODES: usize> {
    /// Three-character PNP manufacturer ID (e.g. `GSM` for LG, `SAM` for Samsung).
    pub manufacturer: Option<ManufacturerId>,
    /// Manufacture date or model year, decoded from bytes 16–17.
    pub manufacture_date: Option<crate::model::manufacture::ManufactureDate>,
    /// EDID version and revision, decoded from bytes 18–19.
    pub edid_version: Option<crate::model::edid::EdidVersion>,
    /// Manufacturer-assigned product code.
    pub product_code: Option<u16>,
    /// Manufacturer-assigned serial number, if encoded numerically in the base block.
    pub serial_number: Option<u32>,
    /// Serial number string from the monitor serial number descriptor (`0xFF`), if present.
    pub serial_number_string: Option<MonitorString>,
    /// Human-readable display name from the monitor name descriptor, if present.
    pub display_name: Option<MonitorString>,
    /// Unspecified ASCII text strings from `0xFE` descriptors, in descriptor slot order.
    ///
    /// Up to four entries (one per descriptor slot). Each slot is `None` if the corresponding
    /// descriptor was not a `0xFE` entry.
    pub unspecified_text: [Option<MonitorString>; 4],
    /// Additional white points from the `0xFB` descriptor.
    ///
    /// Up to two entries (the EDID `0xFB` descriptor has two fixed slots). Each slot is
    /// `None` if the corresponding entry was unused (index byte `0x00`).
    pub white_points: [Option<crate::model::color::WhitePoint>; 2],
    /// `true` if the display uses a digital input interface.
    pub digital: bool,
    /// Color bit depth per primary channel, decoded from byte `0x14` bits 6–4.
    /// `None` for analog displays or when the field is undefined or reserved.
    pub color_bit_depth: Option<crate::model::color::ColorBitDepth>,
    /// Physical display technology (e.g. TFT, OLED, PDP), from DisplayID 0x0C byte 0 bits 7:4.
    /// `None` when the Display Device Data Block is absent.
    pub display_technology: Option<crate::model::panel::DisplayTechnology>,
    /// Technology-specific sub-type code, from DisplayID 0x0C byte 0 bits 3:0 (raw, 0–15).
    /// `None` when the Display Device Data Block is absent.
    pub display_subtype: Option<u8>,
    /// Panel operating mode (continuous or non-continuous refresh), from DisplayID 0x0C byte 1 bits 3:0.
    /// `None` when the Display Device Data Block is absent.
    pub operating_mode: Option<crate::model::panel::OperatingMode>,
    /// Backlight type, from DisplayID 0x0C byte 1 bits 5:4.
    /// `None` when the Display Device Data Block is absent.
    pub backlight_type: Option<crate::model::panel::BacklightType>,
    /// Whether the panel uses a Data Enable (DE) signal, from DisplayID 0x0C byte 1 bit 6.
    /// `None` when the Display Device Data Block is absent.
    pub data_enable_used: Option<bool>,
    /// Data Enable signal polarity: `true` = positive, `false` = negative.
    /// From DisplayID 0x0C byte 1 bit 7. Valid only when `data_enable_used` is `Some(true)`.
    /// `None` when the Display Device Data Block is absent.
    pub data_enable_positive: Option<bool>,
    /// Native pixel format `(width_px, height_px)` from DisplayID 0x0C bytes 2–5.
    /// `None` when the Display Device Data Block is absent or either dimension is zero.
    pub native_pixels: Option<(u16, u16)>,
    /// Panel aspect ratio encoded as `(AR − 1) × 100` (raw byte), from DisplayID 0x0C byte 6.
    /// For example `77` represents approximately 16:9 (AR ≈ 1.77). `None` when the block is absent.
    pub panel_aspect_ratio_100: Option<u8>,
    /// Physical mounting orientation of the panel, from DisplayID 0x0C byte 7 bits 1:0.
    /// `None` when the Display Device Data Block is absent.
    pub physical_orientation: Option<crate::model::panel::PhysicalOrientation>,
    /// Panel rotation capability, from DisplayID 0x0C byte 7 bits 3:2.
    /// `None` when the Display Device Data Block is absent.
    pub rotation_capability: Option<crate::model::panel::RotationCapability>,
    /// Location of the zero (origin) pixel in the framebuffer, from DisplayID 0x0C byte 7 bits 5:4.
    /// `None` when the Display Device Data Block is absent.
    pub zero_pixel_location: Option<crate::model::panel::ZeroPixelLocation>,
    /// Fast-scan direction relative to H-sync, from DisplayID 0x0C byte 7 bits 7:6.
    /// `None` when the Display Device Data Block is absent.
    pub scan_direction: Option<crate::model::panel::ScanDirection>,
    /// Sub-pixel color filter arrangement, from DisplayID 0x0C byte 8.
    /// `None` when the Display Device Data Block is absent.
    pub subpixel_layout: Option<crate::model::panel::SubpixelLayout>,
    /// Pixel pitch `(horizontal_hundredths_mm, vertical_hundredths_mm)` in 0.01 mm units,
    /// from DisplayID 0x0C bytes 9–10. `None` when the Display Device Data Block is absent or
    /// either pitch is zero.
    pub pixel_pitch_hundredths_mm: Option<(u8, u8)>,
    /// Pixel response time in milliseconds, from DisplayID 0x0C byte 12.
    /// `None` when the Display Device Data Block is absent or the value is zero.
    pub pixel_response_time_ms: Option<u8>,
    /// Interface power sequencing timing parameters from DisplayID 0x0D.
    /// `None` when the Interface Power Sequencing Block is absent.
    pub power_sequencing: Option<crate::model::panel::PowerSequencing>,
    /// Physical display interface capabilities from DisplayID 0x0F.
    /// `None` when the Display Interface Data Block is absent.
    pub display_id_interface: Option<crate::model::panel::DisplayIdInterface>,
    /// Stereo display interface parameters from DisplayID 0x10.
    /// `None` when the Stereo Display Interface Data Block is absent.
    pub stereo_interface: Option<crate::model::panel::DisplayIdStereoInterface>,
    /// Tiled display topology from DisplayID 0x12.
    /// `None` when the Tiled Display Topology Data Block is absent.
    pub tiled_topology: Option<crate::model::panel::DisplayIdTiledTopology>,
    /// CIE xy chromaticity coordinates for the color primaries and white point,
    /// decoded from bytes `0x19`–`0x22`.
    pub chromaticity: crate::model::color::Chromaticity,
    /// Display gamma from byte `0x17`. `None` if the display did not specify a gamma value.
    pub gamma: Option<crate::model::color::DisplayGamma>,
    /// Display feature support flags from byte `0x18`.
    pub display_features: Option<crate::model::features::DisplayFeatureFlags>,
    /// Supported color encoding formats, decoded from byte `0x18` bits 4–3.
    /// Only populated for EDID 1.4+ digital displays.
    pub digital_color_encoding: Option<crate::model::color::DigitalColorEncoding>,
    /// Color type, decoded from byte `0x18` bits 4–3.
    /// Only populated for analog displays; `None` for the undefined value (`0b11`).
    pub analog_color_type: Option<crate::model::color::AnalogColorType>,
    /// Video interface type, decoded from byte `0x14` bits 3–0.
    /// `None` for analog displays or when the field is undefined or reserved.
    pub video_interface: Option<crate::model::input::VideoInterface>,
    /// Analog sync and video white levels, decoded from byte `0x14` bits 6–5.
    /// Only populated for analog displays.
    pub analog_sync_level: Option<crate::model::input::AnalogSyncLevel>,
    /// Physical screen dimensions or aspect ratio, decoded from bytes `0x15`–`0x16`.
    /// `None` when both bytes are zero (undefined).
    pub screen_size: Option<crate::model::screen::ScreenSize>,
    /// Minimum supported vertical refresh rate in Hz.
    pub min_v_rate: Option<u16>,
    /// Maximum supported vertical refresh rate in Hz.
    pub max_v_rate: Option<u16>,
    /// Minimum supported horizontal scan rate in kHz.
    pub min_h_rate_khz: Option<u16>,
    /// Maximum supported horizontal scan rate in kHz.
    pub max_h_rate_khz: Option<u16>,
    /// Maximum pixel clock in MHz.
    pub max_pixel_clock_mhz: Option<u16>,
    /// Image size of the preferred timing, in millimetres `(width_mm, height_mm)`: the size
    /// in the descriptor that [`preferred_timing`][Self::preferred_timing] is decoded from.
    ///
    /// More precise than [`screen_size`][Self::screen_size] (which is in cm from the base
    /// block header). `None` when the EDID has no preferred timing or that descriptor gives
    /// no size (either axis 0). As [`DisplayCapabilities::preferred_image_size_mm`], including
    /// its known gap: an EDID 1.3 or earlier without the preferred-timing feature bit reports
    /// no size here, even when its first timing descriptor gives one.
    pub preferred_image_size_mm: Option<(u16, u16)>,
    /// The preferred timing: the base block's first timing descriptor, with its full
    /// timing. EDID 1.4 and later always have one; EDID 1.3 and earlier only with the
    /// preferred-timing feature bit set. As [`DisplayCapabilities::preferred_timing`].
    ///
    /// Set even when [`supported_modes`][Self::supported_modes] is full.
    pub preferred_timing: Option<VideoMode>,
    /// Video timing formula reported in the display range limits descriptor (`0xFD`), byte 10.
    pub timing_formula: Option<crate::model::timing::TimingFormula>,
    /// DCM polynomial coefficients decoded from a Color Management Data descriptor (`0xF9`).
    pub color_management: Option<crate::model::color::ColorManagementData>,
    /// Video modes decoded from the base block and extension handlers.
    ///
    /// Populated up to `MAX_MODES` entries. Use [`iter_modes`][Self::iter_modes] for a
    /// safe iterator that respects [`num_modes`][Self::num_modes].
    pub supported_modes: [Option<VideoMode>; MAX_MODES],
    /// Number of valid entries in [`supported_modes`][Self::supported_modes].
    pub num_modes: usize,
    // Non-fatal conditions collected from the parser and all handlers.
    warnings: InlineWarnings<MAX_STATIC_WARNINGS>,
    // Modes that did not fit in `supported_modes` (saturating).
    modes_dropped: u16,
}

/// The number of warnings a [`StaticDisplayCapabilities`] stores; further warnings are
/// counted in [`warnings_dropped`][StaticDisplayCapabilities::warnings_dropped].
pub const MAX_STATIC_WARNINGS: usize = 8;

impl<const MAX_MODES: usize> Default for StaticDisplayCapabilities<MAX_MODES> {
    fn default() -> Self {
        Self {
            manufacturer: None,
            manufacture_date: None,
            edid_version: None,
            product_code: None,
            serial_number: None,
            serial_number_string: None,
            display_name: None,
            unspecified_text: Default::default(),
            white_points: Default::default(),
            digital: false,
            color_bit_depth: None,
            display_technology: None,
            display_subtype: None,
            operating_mode: None,
            backlight_type: None,
            data_enable_used: None,
            data_enable_positive: None,
            native_pixels: None,
            panel_aspect_ratio_100: None,
            physical_orientation: None,
            rotation_capability: None,
            zero_pixel_location: None,
            scan_direction: None,
            subpixel_layout: None,
            pixel_pitch_hundredths_mm: None,
            pixel_response_time_ms: None,
            power_sequencing: None,
            display_id_interface: None,
            stereo_interface: None,
            tiled_topology: None,
            chromaticity: Default::default(),
            gamma: None,
            display_features: None,
            digital_color_encoding: None,
            analog_color_type: None,
            video_interface: None,
            analog_sync_level: None,
            screen_size: None,
            min_v_rate: None,
            max_v_rate: None,
            min_h_rate_khz: None,
            max_h_rate_khz: None,
            max_pixel_clock_mhz: None,
            preferred_image_size_mm: None,
            preferred_timing: None,
            timing_formula: None,
            color_management: None,
            // `Option<VideoMode>` is not `Copy` so array repeat syntax is unavailable;
            // `core::array::from_fn` constructs each slot individually.
            supported_modes: core::array::from_fn(|_| None),
            num_modes: 0,
            warnings: InlineWarnings::new(),
            modes_dropped: 0,
        }
    }
}

impl<const MAX_MODES: usize> StaticDisplayCapabilities<MAX_MODES> {
    /// Returns an iterator over decoded video modes.
    pub fn iter_modes(&self) -> impl Iterator<Item = &VideoMode> {
        self.supported_modes[..self.num_modes].iter().flatten()
    }

    /// The collected warnings, in the order they occurred.
    pub fn warnings(&self) -> &[EdidWarning] {
        self.warnings.as_slice()
    }

    /// Returns an iterator over collected warnings, in the order they occurred.
    pub fn iter_warnings(&self) -> impl Iterator<Item = &EdidWarning> {
        self.warnings().iter()
    }

    /// The number of warnings that did not fit in the [`MAX_STATIC_WARNINGS`] slots
    /// (saturating at `u16::MAX`).
    pub fn warnings_dropped(&self) -> u16 {
        self.warnings.dropped()
    }

    /// The number of modes that did not fit in the `MAX_MODES` slots of
    /// [`supported_modes`][Self::supported_modes] (saturating at `u16::MAX`); non-zero
    /// exactly when a mode was lost.
    ///
    /// A mode that repeats a stored one is deduplicated, not counted. One that repeats a
    /// mode that was itself dropped cannot be recognised (nothing was stored to compare
    /// with) and is counted again, so this is an upper bound on the distinct modes lost.
    pub fn modes_dropped(&self) -> u16 {
        self.modes_dropped
    }

    // Counts warnings dropped upstream (by the parser) in `warnings_dropped`.
    pub(crate) fn add_warnings_dropped(&mut self, n: u16) {
        self.warnings.add_dropped(n);
    }

    /// Sorts the stored modes by [`block_key`], stably: an insertion sort, as `core` has no
    /// stable sort, over the tens of modes an EDID declares.
    pub(crate) fn sort_modes_by_block(&mut self) {
        let modes = &mut self.supported_modes[..self.num_modes];
        let key = |m: &Option<VideoMode>| m.as_ref().map_or(0, block_key);
        for i in 1..modes.len() {
            let mut j = i;
            while j > 0 && key(&modes[j - 1]) > key(&modes[j]) {
                modes.swap(j - 1, j);
                j -= 1;
            }
        }
    }
}

/// Whether a mode carries a timing (a pixel clock), as a DTD, a VIC or a DMT entry does, and
/// an established or standard timing known by its size and rate only does not.
pub(crate) fn has_timing(mode: &VideoMode) -> bool {
    mode.pixel_clock_khz.is_some()
}

/// Where a mode sits for address order: the EDID block holding its declaration
/// ([`ModeSource::block`]); a mode without one (no source, or a table lookup) after every
/// block. The pipelines sort their lists by it, stably, once every handler has run
/// ([`sort_by_block`], `StaticDisplayCapabilities::sort_modes_by_block`): each handler
/// pushes its blocks' declarations in address order, so the list is in address order
/// whatever order the handlers run in and however their tags interleave.
pub(crate) fn block_key(mode: &VideoMode) -> u16 {
    mode.source
        .as_ref()
        .and_then(ModeSource::block)
        .map_or(u16::from(u8::MAX) + 1, u16::from)
}

/// Sorts `modes` by [`block_key`], stably.
#[cfg(any(feature = "alloc", feature = "std"))]
pub(crate) fn sort_by_block(modes: &mut [VideoMode]) {
    modes.sort_by_key(block_key);
}

/// Adds `mode` to `modes` by the "Merging" rule, as `StaticDisplayCapabilities::push_mode`
/// does: if an entry is the same mode (`same_mode`), `mode` takes its place when it takes
/// over (`takes_over`) and is dropped otherwise; if none is, it is appended.
#[cfg(any(feature = "alloc", feature = "std"))]
pub(crate) fn merge_mode(modes: &mut crate::model::prelude::Vec<VideoMode>, mode: VideoMode) {
    match modes.iter_mut().find(|m| same_mode(m, &mode)) {
        Some(existing) => {
            if takes_over(&mode, existing) {
                *existing = mode;
            }
        }
        None => modes.push(mode),
    }
}

/// Whether `new` takes over `existing`, an entry that is the same mode: a DTD takes over an
/// entry from any other source, a mode with a timing takes over one without, and of two
/// with a timing, a mode with a source takes over one without (a declaration piaf gives no
/// source, such as a DisplayID timing). Otherwise the first
/// entry is kept.
fn takes_over(new: &VideoMode, existing: &VideoMode) -> bool {
    let is_dtd = |m: &VideoMode| matches!(m.source, Some(ModeSource::Dtd { .. }));
    (is_dtd(new) && !is_dtd(existing))
        || (has_timing(new) && !has_timing(existing))
        || (has_timing(new) == has_timing(existing)
            && new.source.is_some()
            && existing.source.is_none())
}

/// Whether two modes are one mode for the purpose of merging.
///
/// They are when their width and height are equal, their scans agree, their refresh rates
/// round to the same hertz (both `None` counts as equal), and their frame totals are equal
/// whenever both are known.
///
/// - A DTD's exact rate (60.004 Hz) and the table rate of the same mode (60 Hz) are one
///   mode.
/// - The scans agree when both are progressive, or both interlaced with the same field rule;
///   an interlaced mode whose rule is `Unknown` (a mode known only by its size and rate)
///   agrees with any rule, as it is the same mode with less known about it.
/// - The frame total keeps apart timings that differ in the line count only: VIC 20 (1125
///   lines) and VIC 39 (1250), and a VIC 39 DTD the EDID does not list as VIC 39 (1251
///   lines, 49.96 Hz) and VIC 20, whose scans and rounded rates are equal.
pub(crate) fn same_mode(a: &VideoMode, b: &VideoMode) -> bool {
    let scans_agree = match (a.scan, b.scan) {
        (Scan::Progressive, Scan::Progressive) => true,
        (Scan::Interlaced(x), Scan::Interlaced(y)) => {
            x == y || x == FieldRule::Unknown || y == FieldRule::Unknown
        }
        _ => false,
    };
    let totals_agree = match (a.frame_total_lines(), b.frame_total_lines()) {
        (Some(x), Some(y)) => x == y,
        _ => true,
    };
    a.width == b.width
        && a.height == b.height
        && scans_agree
        && totals_agree
        && a.refresh_rate.map(RefreshRate::rounded_hz)
            == b.refresh_rate.map(RefreshRate::rounded_hz)
}

impl<const MAX_MODES: usize> ModeSink for StaticDisplayCapabilities<MAX_MODES> {
    fn push_mode(&mut self, mode: VideoMode) {
        // Dedup by `same_mode` (width, height, scan, rate to the hertz, frame total). The first entry for a
        // resolution/rate is kept, except that a DTD takes over an entry from any other
        // source (an established, standard or VIC mode), as the alloc pipeline's
        // `decode_dtd_slot` does: the DTD carries the full timing, and DTDs often come
        // after those entries (base block, CTA block). An earlier DTD's entry is kept.
        // A mode with a timing also takes over an entry without one (an established or
        // standard timing known by its size and rate only), whatever the order they come
        // in, and a mode with a source one without where both have a timing; see
        // `takes_over`.
        for existing in self.supported_modes[..self.num_modes].iter_mut().flatten() {
            if same_mode(existing, &mode) {
                if takes_over(&mode, existing) {
                    *existing = mode;
                }
                return;
            }
        }
        if self.num_modes < MAX_MODES {
            self.supported_modes[self.num_modes] = Some(mode);
            self.num_modes += 1;
        } else {
            self.modes_dropped = self.modes_dropped.saturating_add(1);
        }
    }

    fn push_warning(&mut self, w: EdidWarning) {
        self.warnings.push(w);
    }
}
