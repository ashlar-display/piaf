use crate::model::diagnostics::EdidWarning;
use crate::model::manufacture::{ManufacturerId, MonitorString};
use crate::model::options::SvdZeroByte;
use crate::model::options::{DecodeEnv, DecodeOptions, EdidFacts};
use crate::model::warnings::InlineWarnings;

use core::cmp::Ordering;
pub use display_types::{
    CvtAlgorithm, ModeSource, RefreshRate, StereoMode, SyncDefinition, TypeIxStereoMode, VideoMode,
};
use display_types::{DISPLAYID_PREFERRED_CAPACITY, ModeOrder, OrderKind, SourceList};
// `ModeSource`'s parts, so a caller can build and match a source without naming display-types.
pub use display_types::DisplayCapabilities;
#[cfg(any(feature = "alloc", feature = "std"))]
pub use display_types::ExtensionData;
pub use display_types::{
    BaseTimingBits, CvtRate, CvtRates, DescriptorPlace, DisplayIdContainer, DisplayIdTiming, DmtId,
    DtdArea, EstablishedIiiTiming, EstablishedIiiTimings, EstablishedTiming, EstablishedTimings,
    HdmiVic, TimingCode, Vic,
};

/// Sink for mode and warning writes from extension handlers.
///
/// Implemented by [`DisplayCapabilities`] (alloc builds, writes to `Vec`) and
/// `OrderedSink` (`StaticDisplayCapabilities` in a [`ModeOrder`], every build, writes to a fixed
/// array). Both handler traits —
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
    /// Push a decoded video mode: one declaration. [`DisplayCapabilities`] and
    /// `StaticDisplayCapabilities` (through its `OrderedSink`) keep every declaration, a mode
    /// declared several times (a DTD repeating a standard timing, an SVD and a DisplayID
    /// timing) once per declaration, each with its own source and timing; nothing is merged.
    /// A full `StaticDisplayCapabilities` drops the declaration that ranks last in its order
    /// and counts it (`modes_dropped`). Which declarations are one mode is the caller's to
    /// decide (`mode_groups`).
    fn push_mode(&mut self, mode: VideoMode);
    /// Record that the DisplayID timing at `source` has its preferred bit set: a fact the sink
    /// declares, whether or not the timing gave a mode. Kept in `displayid_preferred`, in
    /// address order, with those that did not fit counted.
    fn push_displayid_preferred(&mut self, source: ModeSource);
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
    pub(crate) fn displayid_start(env: DecodeEnv) -> Self {
        let DecodeEnv { options, facts } = env;
        let skipped = match options.svd_zero_byte {
            SvdZeroByte::Skipped => facts.cta_extension_svd_zero_bytes,
            SvdZeroByte::KeepsPosition => 0,
        };
        Self {
            svds: usize::from(facts.cta_extension_svds.saturating_sub(skipped)),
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

    /// Pushes a decoded video mode, one declaration ([`ModeSink::push_mode`]).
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

    fn push_displayid_preferred(&mut self, source: ModeSource) {
        self.modes.push_displayid_preferred(source);
    }

    fn push_warning(&mut self, w: EdidWarning) {
        self.modes.push_warning(w);
    }
}

/// `ModeSink` implementation for `DisplayCapabilities` (alloc/std builds only).
///
/// `push_mode` appends the mode to `supported_modes`; the pipeline puts the list in its order
/// once every handler has run.
/// `push_warning` delegates to the inherent `push_warning` method from display-types.
#[cfg(any(feature = "alloc", feature = "std"))]
impl ModeSink for DisplayCapabilities {
    fn push_mode(&mut self, mode: VideoMode) {
        // The inherent method from display-types, as `push_warning` below.
        self.push_mode(mode);
    }

    fn push_displayid_preferred(&mut self, source: ModeSource) {
        self.displayid_preferred.push(source);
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
/// reasonable default for most displays (in a corpus of 166 real EDIDs, 47 declarations at
/// the 90th percentile and 58 at most). Declarations beyond the capacity are not stored but
/// counted in [`modes_dropped`][Self::modes_dropped]; which are kept is the pipeline's order
/// ([`modes_order`][Self::modes_order]), the first `MAX_MODES` by it. Warnings are capped at
/// [`MAX_STATIC_WARNINGS`]; those beyond it are counted in
/// [`warnings_dropped`][Self::warnings_dropped].
///
/// Produced by `capabilities_from_edid_static`.
///
/// # Stack size
///
/// Each mode slot takes 64 bytes, and the other fields about 616 bytes on a 32-bit target
/// (696 on a 64-bit one), [`timing_bits`][Self::timing_bits] 104 of them: at
/// `MAX_MODES = 64` this struct is about 4.6 KB (4,712 bytes on `thumbv7em-none-eabi`,
/// 4,792 on x86-64). On targets with very limited stack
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
    /// The base block's color bit depth, as `DisplayCapabilities::base_color_bit_depth` has it:
    /// the same as `color_bit_depth` here, as no handler that could replace that one runs.
    pub base_color_bit_depth: Option<crate::model::color::ColorBitDepth>,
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
    pub stereo_interface: Option<display_types::DisplayIdStereoInterface>,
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
    ///
    /// `None` when nothing declares it. In the base block's range limits, by default a byte
    /// of 0 declares none, for this and the three rates below
    /// (`DecodeOptions::range_limit_zero_rate`).
    pub min_v_rate: Option<u16>,
    /// Maximum supported vertical refresh rate in Hz.
    pub max_v_rate: Option<u16>,
    /// Minimum supported horizontal scan rate in kHz.
    pub min_h_rate_khz: Option<u16>,
    /// Maximum supported horizontal scan rate in kHz.
    pub max_h_rate_khz: Option<u16>,
    /// Maximum pixel clock in MHz.
    ///
    /// `None` when nothing declares it; in the base block's range limits, by default a byte
    /// of 0 declares none (`DecodeOptions::range_limit_zero_pixel_clock`).
    pub max_pixel_clock_mhz: Option<u16>,
    /// Image size of the preferred timing, in millimetres `(width_mm, height_mm)`: the size
    /// in the descriptor that [`preferred_timing`][Self::preferred_timing] is decoded from.
    ///
    /// More precise than [`screen_size`][Self::screen_size] (which is in cm from the base
    /// block header). `None` when the EDID has no preferred timing or that descriptor gives
    /// no size (either axis 0), or a size of 16 × 9 or 4 × 3 mm, which declares an aspect
    /// (`DecodeOptions::dtd_aspect_image_size`). As [`DisplayCapabilities::preferred_image_size_mm`], including
    /// its known gap: an EDID 1.3 or earlier without the preferred-timing feature bit reports
    /// no size here, even when its first timing descriptor gives one.
    pub preferred_image_size_mm: Option<(u16, u16)>,
    /// The preferred timing: the base block's first timing descriptor, with its full
    /// timing. EDID 1.4 and later always have one; EDID 1.3 and earlier only with the
    /// preferred-timing feature bit set. As [`DisplayCapabilities::preferred_timing`].
    ///
    /// Set even when [`supported_modes`][Self::supported_modes] is full.
    pub preferred_timing: Option<VideoMode>,
    /// The base block's timing bit sets as read, every bit included. As
    /// [`DisplayCapabilities::timing_bits`]; kept whatever is dropped from
    /// [`supported_modes`][Self::supported_modes].
    pub timing_bits: Option<BaseTimingBits>,
    /// Video timing formula reported in the display range limits descriptor (`0xFD`), byte 10.
    pub timing_formula: Option<crate::model::timing::TimingFormula>,
    /// DCM polynomial coefficients decoded from a Color Management Data descriptor (`0xF9`).
    pub color_management: Option<crate::model::color::ColorManagementData>,
    /// Video modes decoded from the base block and extension handlers, one per declaration,
    /// kept in the order [`modes_order`][Self::modes_order] names.
    ///
    /// Populated up to `MAX_MODES` entries. Use [`iter_modes`][Self::iter_modes] for a
    /// safe iterator that respects [`num_modes`][Self::num_modes].
    pub supported_modes: [Option<VideoMode>; MAX_MODES],
    /// Number of valid entries in [`supported_modes`][Self::supported_modes].
    pub num_modes: usize,
    /// The [`ModeSource`] of each DisplayID timing whose preferred bit is set, in address
    /// order. As [`DisplayCapabilities::displayid_preferred`]; a source is recorded whether or
    /// not its timing is in [`supported_modes`][Self::supported_modes] (undecodable, or
    /// dropped from a full list), and those past the capacity are counted in
    /// [`dropped`][SourceList::dropped].
    pub displayid_preferred: SourceList<DISPLAYID_PREFERRED_CAPACITY>,
    // Non-fatal conditions collected from the parser and all handlers.
    warnings: InlineWarnings<MAX_STATIC_WARNINGS>,
    // Modes that did not fit in `supported_modes` (saturating).
    modes_dropped: u16,
    // The order `supported_modes` is kept in.
    modes_order: OrderKind,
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
            base_color_bit_depth: None,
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
            timing_bits: None,
            timing_formula: None,
            color_management: None,
            // `Option<VideoMode>` is not `Copy` so array repeat syntax is unavailable;
            // `core::array::from_fn` constructs each slot individually.
            supported_modes: core::array::from_fn(|_| None),
            num_modes: 0,
            displayid_preferred: SourceList::new(),
            warnings: InlineWarnings::new(),
            modes_dropped: 0,
            modes_order: OrderKind::List,
        }
    }
}

impl<const MAX_MODES: usize> StaticDisplayCapabilities<MAX_MODES> {
    /// Returns an iterator over decoded video modes.
    pub fn iter_modes(&self) -> impl Iterator<Item = &VideoMode> + Clone {
        self.supported_modes[..self.num_modes].iter().flatten()
    }

    /// Groups the stored modes into modes by `rule`, with display-types'
    /// [`group_modes`][crate::group_modes], as `DisplayCapabilities::mode_groups` does with
    /// `alloc`: which declarations are one mode is the caller's rule
    /// ([`ExactTiming`][crate::ExactTiming] or its own), and each group's representative is
    /// chosen by an order when it is read ([`ModeGroup::representative`]).
    ///
    /// The groups follow the list's order ([`modes_order`][Self::modes_order]). The storage
    /// is an array of `MAX_MODES` [`GroupSlot`][crate::GroupSlot]s inside the returned value
    /// (2 bytes a slot), so every stored mode is grouped up to
    /// [`GroupSlot::MAX_CAPACITY`][crate::GroupSlot::MAX_CAPACITY]; declarations the list
    /// dropped ([`modes_dropped`][Self::modes_dropped]) are in no group.
    ///
    /// [`ModeGroup::representative`]: crate::ModeGroup::representative
    pub fn mode_groups<M: crate::ModeMatch + ?Sized>(
        &self,
        rule: &M,
    ) -> crate::ModeGroups<impl Iterator<Item = &VideoMode> + Clone, [crate::GroupSlot; MAX_MODES]>
    {
        crate::group_modes(
            self.iter_modes(),
            rule,
            [crate::GroupSlot::EMPTY; MAX_MODES],
        )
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

    /// The number of declarations that did not fit in the `MAX_MODES` slots of
    /// [`supported_modes`][Self::supported_modes] (saturating at `u16::MAX`); non-zero
    /// exactly when a declaration was lost. Every declaration is stored on its own, so a
    /// mode declared twice counts twice when both declarations are dropped.
    pub fn modes_dropped(&self) -> u16 {
        self.modes_dropped
    }

    /// Adds a non-fatal warning; one past [`MAX_STATIC_WARNINGS`] is counted in
    /// [`warnings_dropped`][Self::warnings_dropped].
    pub fn push_warning(&mut self, w: EdidWarning) {
        self.warnings.push(w);
    }

    // Counts warnings dropped upstream (by the parser) in `warnings_dropped`.
    pub(crate) fn add_warnings_dropped(&mut self, n: u16) {
        self.warnings.add_dropped(n);
    }

    /// The [`ModeOrder`] [`supported_modes`][Self::supported_modes] was kept in:
    /// [`OrderKind::List`] unless a pipeline, [`insert_mode`][Self::insert_mode] on an empty
    /// list or [`set_modes`][Self::set_modes] recorded another.
    pub fn modes_order(&self) -> OrderKind {
        self.modes_order
    }

    /// Records the order the modes are kept in.
    pub(crate) fn set_modes_order(&mut self, kind: OrderKind) {
        self.modes_order = kind;
    }

    /// Adds `mode` where `order` ranks it, as the pipeline stores each declaration: after
    /// every entry that ranks the same or before it, so modes that tie keep the order they
    /// arrive in; then by EDID block. When the list is full, the entry that ranks last makes
    /// room, or `mode` is dropped when it ranks last; either way
    /// [`modes_dropped`][Self::modes_dropped] counts it.
    ///
    /// `order` must be the order the list is kept in: its [`kind`][ModeOrder::kind] must be
    /// [`modes_order`][Self::modes_order], or the mode is refused with [`OrderMismatch`] and
    /// the list is unchanged. An empty list takes `order`'s kind. Two orders of the same kind
    /// cannot be told apart, so two unnamed closures (both `OrderKind::Custom(None)`) pass
    /// the check whatever they rank by; an order that names itself
    /// ([`PolicyName`][display_types::PolicyName]) is checked by its name.
    ///
    /// A list kept in an order of the caller's own making goes in with
    /// [`set_modes`][Self::set_modes]. Writing [`supported_modes`][Self::supported_modes]
    /// and [`num_modes`][Self::num_modes] directly bypasses the check: the list is then the
    /// caller's to keep in the order `modes_order` names.
    ///
    /// Never panics, whatever `order` returns: an order that is not a consistent total order
    /// gives a deterministic but unspecified list.
    pub fn insert_mode<O: ModeOrder + ?Sized>(
        &mut self,
        mode: VideoMode,
        order: &O,
    ) -> Result<(), OrderMismatch> {
        self.accept_order(order.kind())?;
        self.insert_ordered(mode, order);
        Ok(())
    }

    /// A [`ModeSink`] that adds each mode with [`insert_mode`][Self::insert_mode]'s rule, for
    /// a [`StaticContext`] driving a handler by hand: `order` is checked once, here, as
    /// `insert_mode` checks it.
    pub fn sink<'a, O: ModeOrder + ?Sized>(
        &'a mut self,
        order: &'a O,
    ) -> Result<OrderedSink<'a, MAX_MODES, O>, OrderMismatch> {
        self.accept_order(order.kind())?;
        Ok(OrderedSink::new(self, order))
    }

    /// Replaces the modes with `modes`, kept in the order given, and records `kind` as the
    /// order they are in: the path for a list the caller orders itself (a fixed panel's
    /// modes, a test fixture). `kind` is the caller's statement, not checked; name an order
    /// of the caller's own with `OrderKind::Custom(Some(name))`. The modes past `MAX_MODES`
    /// are dropped and counted: [`modes_dropped`][Self::modes_dropped] counts those of this
    /// list only.
    pub fn set_modes<I: IntoIterator<Item = VideoMode>>(&mut self, modes: I, kind: OrderKind) {
        self.supported_modes = [const { None }; MAX_MODES];
        self.num_modes = 0;
        self.modes_dropped = 0;
        for mode in modes {
            if self.num_modes == MAX_MODES {
                self.modes_dropped = self.modes_dropped.saturating_add(1);
            } else {
                self.supported_modes[self.num_modes] = Some(mode);
                self.num_modes += 1;
            }
        }
        self.modes_order = kind;
    }

    /// Accepts `kind` as the list's order: the one recorded, or any for an empty list, which
    /// then records it.
    fn accept_order(&mut self, kind: OrderKind) -> Result<(), OrderMismatch> {
        if self.num_modes == 0 {
            self.modes_order = kind;
        }
        if kind == self.modes_order {
            Ok(())
        } else {
            Err(OrderMismatch {
                kept: self.modes_order,
                given: kind,
            })
        }
    }

    /// Stores `mode` where `order` ranks it, then by its block ([`block_key`]): before the
    /// first entry it ranks strictly before, so after every entry that ranks the same, and
    /// modes that tie keep the order they arrive in (a stable insertion). When the list is
    /// full, the entry that ranks last makes room, or `mode` is dropped when it ranks last;
    /// either way [`modes_dropped`][Self::modes_dropped] counts it. Unchecked: the pipeline
    /// records its order before the first mode.
    ///
    /// Never panics, whatever `order` returns: an order that is not a consistent total order
    /// gives a deterministic but unspecified list.
    pub(crate) fn insert_ordered<O: ModeOrder + ?Sized>(&mut self, mode: VideoMode, order: &O) {
        let ranks_before = |entry: &VideoMode| {
            order
                .cmp(&mode, entry)
                .then_with(|| block_key(&mode).cmp(&block_key(entry)))
                == Ordering::Less
        };
        let at = self.supported_modes[..self.num_modes]
            .iter()
            .position(|entry| entry.as_ref().is_some_and(ranks_before))
            .unwrap_or(self.num_modes);
        if self.num_modes == MAX_MODES {
            self.modes_dropped = self.modes_dropped.saturating_add(1);
            if at == MAX_MODES {
                return;
            }
            // The last entry is overwritten below: it ranks last.
        } else {
            self.num_modes += 1;
        }
        self.supported_modes[at..self.num_modes].rotate_right(1);
        self.supported_modes[at] = Some(mode);
    }
}

/// Where a mode sits for address order: the EDID block holding its declaration
/// ([`ModeSource::block`]); a mode without one (no source, or a table lookup) after every
/// block. The alloc pipeline sorts its list by it, stably, once every handler has run
/// ([`sort_by_block`]); the static one inserts each mode by it within the caller's order
/// (`StaticDisplayCapabilities::insert_mode`). Each handler pushes its blocks' declarations
/// in address order, so the list is in address order whatever order the handlers run in and
/// however their tags interleave.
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

/// A mode refused by [`StaticDisplayCapabilities::insert_mode`] or
/// [`StaticDisplayCapabilities::sink`]: the order given is not the one the list is kept in,
/// so the mode would land where neither order puts it.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OrderMismatch {
    /// The order the list is kept in ([`StaticDisplayCapabilities::modes_order`]).
    pub kept: OrderKind,
    /// The order the mode was given with.
    pub given: OrderKind,
}

impl core::fmt::Display for OrderMismatch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "the modes are kept in {:?} order, not {:?}",
            self.kept, self.given
        )
    }
}

impl core::error::Error for OrderMismatch {}

/// The static output's [`ModeSink`]: stores each mode where its order ranks it (as
/// [`StaticDisplayCapabilities::insert_mode`] does), and passes warnings on. Made by
/// [`StaticDisplayCapabilities::sink`], which checks the order, for a [`StaticContext`];
/// the static pipeline stores every declaration through one.
pub struct OrderedSink<'a, const N: usize, O: ModeOrder + ?Sized> {
    caps: &'a mut StaticDisplayCapabilities<N>,
    order: &'a O,
}

impl<'a, const N: usize, O: ModeOrder + ?Sized> OrderedSink<'a, N, O> {
    /// A sink over `caps` in `order`, unchecked: the static pipeline records `order` first.
    pub(crate) fn new(caps: &'a mut StaticDisplayCapabilities<N>, order: &'a O) -> Self {
        Self { caps, order }
    }
}

impl<const N: usize, O: ModeOrder + ?Sized> ModeSink for OrderedSink<'_, N, O> {
    fn push_mode(&mut self, mode: VideoMode) {
        self.caps.insert_ordered(mode, self.order);
    }

    fn push_displayid_preferred(&mut self, source: ModeSource) {
        self.caps.displayid_preferred.push(source);
    }

    fn push_warning(&mut self, w: EdidWarning) {
        self.caps.push_warning(w);
    }
}
