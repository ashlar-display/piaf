mod base;
mod cea861;
mod displayid;

#[cfg(any(feature = "alloc", feature = "std"))]
pub use base::BaseBlockHandler;
pub use cea861::{Audio3dChannels, Audio3dSpeakerAllocation, Cea861Flags};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use cea861::{
    AudioFormat, AudioFormatInfo, AudioSampleRates, Cea861Capabilities, ColorimetryBlock,
    ColorimetryFlags, ContentTypes, DtcPointEncoding, HdmiAudioBlock, HdmiDscMaxSlices,
    HdmiForumDsc, HdmiForumFrl, HdmiForumSinkCap, HdmiVsdb, HdmiVsdbFlags,
    HdrDynamicMetadataDescriptor, HdrEotf, HdrStaticMetadata, InfoFrameDescriptor,
    RoomConfigurationBlock, ShortAudioDescriptor, SpeakerAllocation, SpeakerAllocationFlags,
    SpeakerAllocationFlags2, SpeakerAllocationFlags3, SpeakerLocationEntry, T7VtdbBlock,
    T8VtdbBlock, T10VtdbBlock, T10VtdbEntry, VendorSpecificBlock, VesaDisplayDeviceBlock,
    VesaTransferCharacteristic, VideoCapability, VideoCapabilityFlags, VtbExtBlock, infoframe_type,
};
pub use cea861::{CEA861_HANDLER, Cea861Handler};
pub use displayid::{DISPLAYID_HANDLER, DisplayIdHandler};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use displayid::{DisplayIdCapabilities, DisplayIdImageSize, ImageSizeUnit};

/// Pre-built static handler slice containing the standard built-in handlers
/// (CEA-861 and DisplayID).
///
/// Pass to [`parse_edid`][crate::parse_edid] and
/// [`capabilities_from_edid_static`] for the
/// common case where no custom extension handlers are needed:
///
/// ```no_run
/// use piaf::{parse_edid, capabilities_from_edid_static, StaticDisplayCapabilities, STANDARD_HANDLERS};
///
/// let bytes: &[u8] = &[/* raw EDID bytes */];
/// let parsed = parse_edid(bytes, STANDARD_HANDLERS).unwrap();
/// let caps: StaticDisplayCapabilities<64> =
///     capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);
/// ```
pub static STANDARD_HANDLERS: &[&dyn StaticExtensionHandler] = &[&Cea861Handler, &DisplayIdHandler];

use crate::model::capabilities::{
    DisplayCapabilities, ModeSink, OrderedSink, StaticDisplayCapabilities,
};
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::diagnostics::ParseWarning;
use crate::model::edid::EdidSource;
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::extension::HandlerContext;
use crate::model::extension::{ExtensionLibrary, StaticExtensionHandler};
#[cfg(not(any(feature = "alloc", feature = "std")))]
use crate::model::options::DecodeEnv;
use crate::model::options::{DecodeOptions, EdidFacts};
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::prelude::{Box, Vec};
use display_types::{ListOrder, ModeOrder};

/// A [`ModeSink`] that keeps no mode and holds the first warnings, counting the rest.
///
/// Used by [`capabilities_from_edid`] in bare `no_std` builds.
#[cfg(not(any(feature = "alloc", feature = "std")))]
#[derive(Default)]
struct HeldWarnings {
    warnings: [Option<crate::model::diagnostics::EdidWarning>; crate::MAX_STATIC_WARNINGS],
    dropped: u16,
}

#[cfg(not(any(feature = "alloc", feature = "std")))]
impl ModeSink for HeldWarnings {
    fn push_mode(&mut self, _: crate::model::capabilities::VideoMode) {}
    fn push_displayid_preferred(&mut self, _: crate::model::capabilities::ModeSource) {}
    fn push_warning(&mut self, warning: crate::model::diagnostics::EdidWarning) {
        match self.warnings.iter_mut().find(|held| held.is_none()) {
            Some(free) => *free = Some(warning),
            None => self.dropped = self.dropped.saturating_add(1),
        }
    }
}

#[cfg(any(feature = "alloc", feature = "std"))]
impl ExtensionLibrary {
    /// Creates a library pre-loaded with the built-in [`BaseBlockHandler`], [`Cea861Handler`]
    /// and [`DisplayIdHandler`], the extension handlers in that order.
    ///
    /// This is the recommended starting point for most consumers. Additional handlers can be
    /// added after construction via [`add_base_handler`][ExtensionLibrary::add_base_handler]
    /// and [`register`][ExtensionLibrary::register].
    pub fn with_standard_handlers() -> Self {
        let mut lib = Self::with_standard_extensions();
        lib.add_base_handler(BaseBlockHandler);
        if let Some(cea) = lib.extensions.iter_mut().find(|e| e.tag == 0x02) {
            cea.handler = Some(Box::new(Cea861Handler));
        }
        if let Some(did) = lib.extensions.iter_mut().find(|e| e.tag == 0x70) {
            did.handler = Some(Box::new(DisplayIdHandler));
        }
        lib
    }
}

/// Derives [`DisplayCapabilities`] from any [`EdidSource`] by running all registered handlers.
///
/// Base handlers are called first (in registration order), then extension block handlers are
/// called for each extension block whose tag matches a registered entry in `library`.
/// Warnings are collected in the order they occurred,
/// as [`capabilities_from_edid_static`] gives them: the parser's first, then each handler's,
/// a handler's `warnings` list after the warnings it pushed into `caps`.
///
/// Without `alloc` no handler runs. The parser's and the base block's warnings are counted in
/// `warnings_dropped`, unless another dependency turns display-types' `alloc` on: then
/// `DisplayCapabilities` keeps the parser's and the first [`MAX_STATIC_WARNINGS`] of the base
/// block's, and counts the rest.
///
/// [`MAX_STATIC_WARNINGS`]: crate::MAX_STATIC_WARNINGS
///
/// The modes come in address order, as [`capabilities_from_edid_static`] gives them: blocks
/// by number, each in byte order, however the extension tags interleave, a neutral order to
/// derive others from (`ModeOrder`). Once every handler has run, the list is sorted, stably,
/// by the block each mode's source names, modes without one last; each built-in handler
/// pushes its blocks' declarations in byte order. Every declaration is kept, a mode
/// declared several times once per declaration, each with its own source and timing.
///
/// Decodes with the default [`DecodeOptions`] and keeps the modes in address order
/// ([`ListOrder`]); see [`capabilities_from_edid_with_options`] to settle ambiguous readings
/// or keep another order.
pub fn capabilities_from_edid<T: EdidSource>(
    edid: &T,
    library: &ExtensionLibrary,
) -> DisplayCapabilities {
    capabilities_from_edid_with_options(edid, library, DecodeOptions::new(), &ListOrder)
}

/// [`capabilities_from_edid`] with the caller's [`DecodeOptions`] and [`ModeOrder`].
///
/// Every handler receives the options through `ExtensionHandler::process_in_context`
/// (`alloc`/`std`), so one setting covers the whole EDID. A handler that does not override
/// it ignores them.
///
/// The modes are kept in `order`, and in address order where it ranks them the same: once
/// the list is in address order it is sorted by `order` with display-types' stable
/// [`sort_modes`][crate::sort_modes], as [`capabilities_from_edid_static_with_options`] keeps
/// its list. `modes_order` records the order's kind. Without `alloc` the output holds no mode
/// list and the order is not used.
pub fn capabilities_from_edid_with_options<T: EdidSource, O: ModeOrder + ?Sized>(
    edid: &T,
    library: &ExtensionLibrary,
    options: DecodeOptions,
    order: &O,
) -> DisplayCapabilities {
    let mut caps = DisplayCapabilities::default();

    #[cfg(any(feature = "alloc", feature = "std"))]
    {
        // Warnings in the order they occurred, as the static pipeline gives them: the
        // parser's first, then each handler's. The built-in handlers push theirs into `caps`
        // where they find them; a handler's `warnings` list (a custom handler's) follows
        // that handler's own.
        edid.propagate_parse_warnings(&mut caps);
        let mut warnings: Vec<ParseWarning> = Vec::new();

        // 1. Process Base Block through all registered base handlers, in order.
        // Each handler receives a single-element slice containing the base block.
        let base = edid.base_block();
        let facts = edid_facts(edid);
        let base_ctx = HandlerContext::new(options, &[0]).with_facts(facts);
        for handler in &library.base_handlers {
            handler.process_in_context(&[base], &mut caps, &mut warnings, &base_ctx);
            caps.append_warnings(warnings.drain(..));
        }

        // 2. Dispatch extension blocks: for each registered handler, collect all
        // blocks with its tag in stream order and call the handler once with the
        // full slice. Handlers are responsible for any multi-block reassembly.
        for metadata in &library.extensions {
            if let Some(handler) = &metadata.handler {
                let (blocks, numbers) = blocks_with_tag(edid, metadata.tag);
                if !blocks.is_empty() {
                    let ctx = HandlerContext::new(options, &numbers).with_facts(facts);
                    handler.process_in_context(&blocks, &mut caps, &mut warnings, &ctx);
                    caps.append_warnings(warnings.drain(..));
                }
            }
        }

        // 3. Address order: each handler pushed its blocks' declarations in order, but the
        // handlers ran by tag, so their modes are put in block order. Then the caller's
        // order, stable, so address order stays inside its ties.
        let mut modes = caps.take_modes();
        crate::model::capabilities::sort_by_block(&mut modes);
        caps.set_modes(modes);
        caps.sort_modes(order);
    }

    #[cfg(not(any(feature = "alloc", feature = "std")))]
    {
        // No handlers without `alloc`: the base block is decoded directly. The options
        // reach the preferred timing, the one decoded mode this output holds; there is no
        // mode list to keep in `order`.
        let _ = (library, order);
        // The warnings the `alloc` build reports from the parser and the base block, each
        // counted in `warnings_dropped`. The base block's modes are decoded for the
        // preferred timing and for their warnings.
        for &warning in edid.parse_warnings() {
            caps.push_warning(warning);
        }
        caps.add_warnings_dropped(edid.parse_warnings_dropped());
        // The base block's warnings are held aside, then pushed: `caps` is written while they
        // are found. A display-types built with `alloc` keeps them, as it keeps the parser's.
        let mut held = HeldWarnings::default();
        base::decode_base_block(edid.base_block(), &mut caps, &mut held, &options);
        let env = DecodeEnv::new(options, edid_facts(edid));
        caps.preferred_timing = base::decode_base_modes(edid.base_block(), &mut held, env);
        if let (Some(mode), Some(size)) = (&caps.preferred_timing, caps.preferred_image_size_mm) {
            if let Some(warning) = base::preferred_image_shape_warning(mode, size) {
                held.push_warning(warning);
            }
        }
        for warning in held.warnings.into_iter().flatten() {
            caps.push_warning(warning);
        }
        caps.add_warnings_dropped(held.dropped);
    }

    caps
}

/// Derives [`StaticDisplayCapabilities`] from any [`EdidSource`] without heap allocation.
///
/// `N` is the maximum number of video modes the result can hold; 64 is a reasonable default
/// for most displays. Modes beyond `N` are counted in
/// [`modes_dropped`][StaticDisplayCapabilities::modes_dropped]; warnings beyond
/// [`MAX_STATIC_WARNINGS`][crate::MAX_STATIC_WARNINGS] are counted in
/// [`warnings_dropped`][StaticDisplayCapabilities::warnings_dropped].
///
/// Extension blocks are dispatched to the first handler in `handlers` whose
/// [`tag`][StaticExtensionHandler::tag] matches the block's tag byte. Only mode-producing
/// data (SVDs, DTDs, VTB-EXT timings) is extracted; rich metadata such as audio descriptors
/// and colorimetry blocks requires the alloc pipeline.
///
/// The modes come in address order, as [`capabilities_from_edid`] describes. When more than
/// `N` are declared, the last `N` in address order are dropped, however the handlers run and
/// the extension tags interleave: each mode is stored where it ranks as it arrives, and a
/// full list makes room by dropping the entry that ranks last.
/// [`capabilities_from_edid_static_with_options`] keeps them in another order, and so keeps
/// another `N` when more are declared.
///
/// The result's warnings are the parser's (from [`EdidSource::parse_warnings`]) first, then
/// the base block's, then the handlers'. Its
/// [`warnings_dropped`][StaticDisplayCapabilities::warnings_dropped] includes the warnings
/// the parser could not store ([`EdidSource::parse_warnings_dropped`]).
///
/// This function is a replacement for [`capabilities_from_edid`], not a complement —
/// calling both on the same EDID will process extension blocks twice.
///
/// Decodes with the default [`DecodeOptions`] and keeps the modes in address order
/// ([`ListOrder`]); see [`capabilities_from_edid_static_with_options`] to settle ambiguous
/// readings or keep another order.
pub fn capabilities_from_edid_static<const N: usize, T: EdidSource>(
    parsed: &T,
    handlers: &[&dyn StaticExtensionHandler],
) -> StaticDisplayCapabilities<N> {
    capabilities_from_edid_static_with_options(parsed, handlers, DecodeOptions::new(), &ListOrder)
}

/// [`capabilities_from_edid_static`] with the caller's [`DecodeOptions`] and [`ModeOrder`].
///
/// The options apply to the base block and reach every handler through
/// [`StaticContext::options`][crate::StaticContext::options], so one setting covers the whole EDID. A custom handler
/// applies them to the data it decodes.
///
/// The modes are kept in `order`, then in address order where it ranks them the same, a
/// stable order: [`ListOrder`] gives address order, [`EEdidOrder`][crate::EEdidOrder] E-EDID's
/// categories with address order inside each. When more than `N` are declared, the first `N`
/// in that order are kept: the order decides which are dropped, so a list kept in another order
/// cannot give back the address order of all the declarations. The result records the order's
/// kind ([`modes_order`][StaticDisplayCapabilities::modes_order]). An order that is not a
/// consistent total order gives a deterministic but unspecified list, never a panic.
pub fn capabilities_from_edid_static_with_options<
    const N: usize,
    T: EdidSource,
    O: ModeOrder + ?Sized,
>(
    parsed: &T,
    handlers: &[&dyn StaticExtensionHandler],
    options: DecodeOptions,
    order: &O,
) -> StaticDisplayCapabilities<N> {
    // Step 1 — Decode the base block into a temporary DisplayCapabilities.
    // This gives us all scalar fields and preferred_image_size_mm "for free" from the
    // existing base-block decoder, without duplicating its logic here.
    let mut base_caps = DisplayCapabilities::default();
    // Initialised early so it can serve as the warning sink in bare no_std builds.
    let mut caps = StaticDisplayCapabilities::<N>::default();
    // Every mode is kept in `order` as it arrives, through an `OrderedSink`.
    caps.set_modes_order(order.kind());

    let facts = edid_facts(parsed);

    // The parser's warnings first: they occurred before any block was decoded.
    for &warning in parsed.parse_warnings() {
        caps.push_warning(warning);
    }
    caps.add_warnings_dropped(parsed.parse_warnings_dropped());

    #[cfg(any(feature = "alloc", feature = "std"))]
    {
        use crate::model::extension::ExtensionHandler;
        let mut w: Vec<ParseWarning> = Vec::new();
        base::BaseBlockHandler.process_in_context(
            &[parsed.base_block()],
            &mut base_caps,
            &mut w,
            &HandlerContext::new(options, &[0]).with_facts(facts),
        );
        // base_caps now holds scalar fields, preferred_image_size_mm, and supported_modes.
        // The base block's warnings are `EdidWarning`s behind `Arc<dyn Error>`; copy them
        // into the static output, as the bare no_std path below records them directly. In
        // the same order as that path (header and preferred-timing warnings, collected in
        // `w`, before the DTDs'), so a full warning list keeps the same warnings in every
        // build.
        for warning in w.iter().chain(base_caps.warnings()) {
            if let Some(&edid_warning) =
                (**warning).downcast_ref::<crate::model::diagnostics::EdidWarning>()
            {
                caps.push_warning(edid_warning);
            }
        }
    }

    #[cfg(not(any(feature = "alloc", feature = "std")))]
    {
        // Route warnings directly into caps so they are preserved in the static output.
        base::decode_base_block(
            parsed.base_block(),
            &mut base_caps,
            &mut OrderedSink::new(&mut caps, order),
            &options,
        );
    }

    // The modes come out first: taking them needs the whole value, before fields move out.
    #[cfg(any(feature = "alloc", feature = "std"))]
    let base_modes = base_caps.take_modes();

    // Step 2 — Copy all scalar fields from the temporary into the static output.
    caps.manufacturer = base_caps.manufacturer;
    caps.manufacture_date = base_caps.manufacture_date;
    caps.edid_version = base_caps.edid_version;
    caps.product_code = base_caps.product_code;
    caps.serial_number = base_caps.serial_number;
    caps.serial_number_string = base_caps.serial_number_string;
    caps.display_name = base_caps.display_name;
    caps.unspecified_text = base_caps.unspecified_text;
    caps.white_points = base_caps.white_points;
    caps.digital = base_caps.digital;
    caps.color_bit_depth = base_caps.color_bit_depth;
    caps.base_color_bit_depth = base_caps.base_color_bit_depth;
    caps.chromaticity = base_caps.chromaticity;
    caps.gamma = base_caps.gamma;
    caps.display_features = base_caps.display_features;
    caps.digital_color_encoding = base_caps.digital_color_encoding;
    caps.analog_color_type = base_caps.analog_color_type;
    caps.video_interface = base_caps.video_interface;
    caps.analog_sync_level = base_caps.analog_sync_level;
    caps.screen_size = base_caps.screen_size;
    caps.min_v_rate = base_caps.min_v_rate;
    caps.max_v_rate = base_caps.max_v_rate;
    caps.min_h_rate_khz = base_caps.min_h_rate_khz;
    caps.max_h_rate_khz = base_caps.max_h_rate_khz;
    caps.max_pixel_clock_mhz = base_caps.max_pixel_clock_mhz;
    caps.preferred_image_size_mm = base_caps.preferred_image_size_mm;
    // Set by BaseBlockHandler with alloc; in bare no_std builds by decode_base_modes (step 3).
    caps.preferred_timing = base_caps.preferred_timing;
    caps.timing_bits = base_caps.timing_bits;
    caps.timing_formula = base_caps.timing_formula;
    caps.color_management = base_caps.color_management;

    // Step 3 — Populate modes.
    #[cfg(any(feature = "alloc", feature = "std"))]
    {
        // The base block's modes, as BaseBlockHandler pushed them above.
        let mut sink = OrderedSink::new(&mut caps, order);
        for mode in base_modes {
            sink.push_mode(mode);
        }
    }

    #[cfg(not(any(feature = "alloc", feature = "std")))]
    {
        // No supported_modes in bare no_std DisplayCapabilities; call ungated functions directly.
        caps.preferred_timing = base::decode_base_modes(
            parsed.base_block(),
            &mut OrderedSink::new(&mut caps, order),
            DecodeEnv::new(options, facts),
        );
        // After the DTDs' warnings, as BaseBlockHandler reports it with `alloc`.
        if let (Some(mode), Some(size)) = (&caps.preferred_timing, caps.preferred_image_size_mm) {
            if let Some(w) = base::preferred_image_shape_warning(mode, size) {
                caps.push_warning(w);
            }
        }
    }

    // Step 4 — Dispatch extension blocks to the static handler slice.
    //
    // In alloc/std builds, collect all blocks per handler first and call once with the
    // full slice, so multi-block formats (e.g. DisplayID) receive all their fragments
    // together for reassembly.
    //
    // In bare no_std builds there is no Vec, so each block is passed individually as a
    // single-element slice. Single-block formats (CEA-861) work correctly. Multi-block
    // formats receive one call per fragment and are responsible for handling that gracefully.
    #[cfg(any(feature = "alloc", feature = "std"))]
    {
        use crate::model::capabilities::{StaticContext, VicCounts};
        // The VIC counts go from each handler's context to the next: a handler that runs
        // twice (registered twice) numbers on, whatever the order (see `CtaVicCounts`).
        let mut vic_counts = VicCounts::default();
        for handler in handlers {
            let (blocks, numbers) = blocks_with_tag(parsed, handler.tag());
            if !blocks.is_empty() {
                let mut sink = OrderedSink::new(&mut caps, order);
                let mut ctx = StaticContext::new(&mut sink)
                    .with_options(options)
                    .with_facts(facts)
                    .with_block_numbers(&numbers)
                    .with_vic_counts(vic_counts);
                handler.process(&blocks, &mut ctx);
                vic_counts = ctx.vic_counts();
            }
        }
    }

    #[cfg(not(any(feature = "alloc", feature = "std")))]
    {
        use crate::model::capabilities::{StaticContext, VicCounts};
        // One call per block: the VIC counts go from each context to the next, so a VIC's
        // index counts the VICs of the blocks before it numbered from the same start (see
        // `CtaVicCounts`).
        let mut vic_counts = VicCounts::default();
        for (ext, number) in parsed.extension_blocks().zip(1..=u8::MAX) {
            if let Some(handler) = handlers.iter().find(|h| h.tag() == ext[0]) {
                let numbers = [number];
                let mut sink = OrderedSink::new(&mut caps, order);
                let mut ctx = StaticContext::new(&mut sink)
                    .with_options(options)
                    .with_facts(facts)
                    .with_block_numbers(&numbers)
                    .with_vic_counts(vic_counts);
                handler.process(&[ext], &mut ctx);
                vic_counts = ctx.vic_counts();
            }
        }
    }

    caps
}

/// Gathers the facts decoders need before they reach the block that carries them.
///
/// The decoding functions call it themselves; a caller that drives handlers by hand
#[cfg_attr(
    any(feature = "alloc", feature = "std"),
    doc = " ([`HandlerContext::with_facts`][crate::HandlerContext::with_facts],"
)]
#[cfg_attr(
    not(any(feature = "alloc", feature = "std")),
    doc = " (`HandlerContext::with_facts`,"
)]
/// [`StaticContext::with_facts`][crate::StaticContext::with_facts]) calls it once on the
/// whole EDID, as a context without facts reads every VIC 39 timing as unlisted.
///
/// `cta_lists_vic_39` is true when any CTA extension block (tag `0x02`) has, in its data
/// block collection (byte 4 up to the DTD offset in byte 2), a Video Data Block (tag code
/// 2) with an SVD byte equal to `0x27` or `0xA7`: VIC 39, with or without the native bit.
/// A DTD offset of 0 leaves the collection running to the end of the block, as piaf's CTA
/// decoder reads it; edid-decode scans nothing there (v4l-utils `d2e89246cefc`,
/// `utils/edid-decode/parse-cta-block.cpp:3030`–`:3056`), so for such a block piaf can
/// recognise VIC 39 where edid-decode does not.
///
/// `range_limits_cvt_reduced_blanking` is true when a Display Range Limits descriptor
/// declaring CVT reduced blanking is in one of the slots Linux DRM walks for it
/// (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:3173`–`:3200`): the base block's four, a
/// CTA-861 block's from its DTD offset (`:3146`–`:3158`) and a version 1 VTB-EXT block's
/// (`:3161`–`:3171`). A descriptor is one when its pixel clock and byte 2 are 0 and byte 3 is
/// `FDh` (`:3125`–`:3134`), byte 10 is `04h` (CVT support) and byte 15 has bit 4 (CVT
/// reduced blanking) (`:3203`–`:3216`).
///
/// `cta_extension_svds` and `cta_extension_y420_vics` count the VICs every CTA-861 extension
/// block's collection declares, as piaf's CTA decoder counts them, in all blocks with tag
/// `0x02`; `cta_extension_svd_zero_bytes` counts the 00h bytes among the SVDs. The VICs of the CTA blocks inside DisplayID extensions are numbered after them,
/// as Linux DRM numbers them: its VIC list holds every CTA-861 extension's Video Data Blocks, then the DisplayID
/// CTA blocks' (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:5183`–`:5223`, `parse_cta_vdb`
/// `:6073`–`:6100`), the list a YCbCr 4:2:0 Capability Map's bits index (`:6108`–`:6120`).
pub fn edid_facts(edid: &impl EdidSource) -> EdidFacts {
    let base = edid.base_block();
    let in_base = base[0x36..0x7E]
        .chunks_exact(18)
        .any(declares_cvt_reduced_blanking);
    let in_extensions = edid.extension_blocks().any(|ext| match ext[0] {
        0x02 => {
            let offset = ext[2] as usize;
            (4..=127).contains(&offset)
                && ext[offset..]
                    .chunks_exact(18)
                    .take((127 - offset) / 18)
                    .any(declares_cvt_reduced_blanking)
        }
        0x10 => {
            ext[1] == 1
                && ext[5..]
                    .chunks_exact(18)
                    .take(usize::from(ext[2].min(6)))
                    .any(declares_cvt_reduced_blanking)
        }
        _ => false,
    });
    // The VICs every CTA-861 extension declares, as its decoder counts them.
    let mut cta_vics = crate::model::capabilities::CtaVicCounts::default();
    for ext in edid.extension_blocks().filter(|ext| ext[0] == 0x02) {
        let counts = cea861::count_vics(ext);
        cta_vics.svds += counts.svds;
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            cta_vics.y420_vics += counts.y420_vics;
        }
    }
    let saturate = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let svd_zero_bytes = edid
        .extension_blocks()
        .filter(|ext| ext[0] == 0x02)
        .map(|ext| cta_svd_bytes(ext).filter(|&svd| svd == 0).count())
        .sum();
    EdidFacts {
        cta_lists_vic_39: edid
            .extension_blocks()
            .any(|ext| ext[0] == 0x02 && collection_lists_vic_39(ext)),
        range_limits_cvt_reduced_blanking: in_base || in_extensions,
        cta_extension_svds: saturate(cta_vics.svds),
        cta_extension_svd_zero_bytes: saturate(svd_zero_bytes),
        #[cfg(any(feature = "alloc", feature = "std"))]
        cta_extension_y420_vics: saturate(cta_vics.y420_vics),
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        cta_extension_y420_vics: 0,
    }
}

/// Whether an 18-byte descriptor is a Display Range Limits descriptor declaring CVT support
/// and CVT reduced blanking.
fn declares_cvt_reduced_blanking(descriptor: &[u8]) -> bool {
    descriptor[0..4] == [0x00, 0x00, 0x00, 0xFD]
        && descriptor[10] == 0x04
        && descriptor[15] & 0x10 != 0
}

/// The VIC of 1080i50 with 1250 lines, whose fields have equal blanking.
const VIC_39: u8 = 39;

fn collection_lists_vic_39(ext: &[u8; 128]) -> bool {
    cta_svd_bytes(ext).any(|svd| {
        matches!(
            cea861::SvdByte::from_byte(svd),
            cea861::SvdByte::Vic { vic: VIC_39, .. }
        )
    })
}

/// The bytes of a CTA-861 extension's Video Data Blocks, as the CTA decoder walks them.
fn cta_svd_bytes(ext: &[u8; 128]) -> impl Iterator<Item = u8> + '_ {
    let mut rest = cea861::data_block_collection(ext).unwrap_or(&[]);
    core::iter::from_fn(move || {
        loop {
            let (&header, after) = rest.split_first()?;
            // A zero header byte is padding.
            if header == 0 {
                return None;
            }
            let (block, next) = after.split_at_checked(usize::from(header & 0x1F))?;
            rest = next;
            if header >> 5 == 0x02 {
                return Some(block);
            }
        }
    })
    .flatten()
    .copied()
}

/// The extension blocks with `tag`, in stream order, and the EDID block number of each.
///
/// Extension `n` (from 1) is block `n`. An EDID's extension count is one byte, so its blocks
/// are numbered up to 255; a source yielding more extensions than that is cut off there.
#[cfg(any(feature = "alloc", feature = "std"))]
fn blocks_with_tag<T: EdidSource>(edid: &T, tag: u8) -> (Vec<&[u8; 128]>, Vec<u8>) {
    edid.extension_blocks()
        .zip(1..=u8::MAX)
        .filter(|(b, _)| b[0] == tag)
        .unzip()
}

#[cfg(test)]
#[cfg(any(feature = "alloc", feature = "std"))]
mod tests {
    use super::*;
    use crate::model::capabilities::{DtdArea, ModeSource, VideoMode};
    use crate::model::extension::{ExtensionHandler, ExtensionTagRegistry};
    use crate::parser::parse_edid;

    /// The modes with the 2-pixel borders of `static_tests::edid_with_bordered_dtds`, and
    /// the number of `DtdBordersAmbiguous` warnings.
    fn bordered_modes_and_ambiguous(
        caps: &DisplayCapabilities,
    ) -> (Vec<&crate::model::capabilities::VideoMode>, usize) {
        use crate::model::diagnostics::EdidWarning;
        let modes = caps
            .supported_modes()
            .iter()
            .filter(|m| m.h_border == 2)
            .collect();
        let ambiguous = caps
            .iter_warnings()
            .filter_map(|w| w.downcast_ref::<EdidWarning>())
            .filter(|w| matches!(w, EdidWarning::DtdBordersAmbiguous { .. }))
            .count();
        (modes, ambiguous)
    }

    /// An EDID with byte 126 = `declared` and the two CTA-861 revision 3 extensions
    /// `blocks`, each with an HF-EEODB as its first data block when its entry is
    /// `Some(count)`.
    fn edid_with_cta_blocks(declared: u8, blocks: [Option<u8>; 2]) -> [u8; 128 * 3] {
        let mut bytes = [0u8; 128 * 3];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = declared;
        for (i, block) in bytes.chunks_exact_mut(128).enumerate() {
            if let Some(hf_eeodb) = i.checked_sub(1).map(|n| blocks[n]) {
                block[0] = 0x02;
                block[1] = 3;
                block[2] = 4; // no data blocks
                if let Some(count) = hf_eeodb {
                    block[2] = 7;
                    block[4] = (7 << 5) | 2;
                    block[5] = 0x78;
                    block[6] = count;
                }
            }
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    fn hf_eeodb_of(bytes: &[u8]) -> Option<u8> {
        let library = ExtensionLibrary::with_standard_handlers();
        let parsed = parse_edid(bytes, &library).unwrap();
        let caps = capabilities_from_edid(&parsed, &library);
        caps.get_extension_data::<crate::capabilities::Cea861Capabilities>(0x02)
            .unwrap()
            .hf_eeodb_extension_count
    }

    /// The alloc pipeline gives an SVD and a Y420 VDB VIC the sources the static pipeline
    /// gives them, and each index is the VIC's position in `vics` or `y420_vics`.
    #[test]
    fn cta_vic_sources_are_positions_in_the_vic_lists() {
        use crate::model::capabilities::Vic;
        let bytes = static_tests::edid_with_two_cta_blocks();
        let library = ExtensionLibrary::with_standard_handlers();
        let caps = capabilities_from_edid(&parse_edid(&bytes, &library).unwrap(), &library);
        let cea = caps
            .get_extension_data::<crate::capabilities::Cea861Capabilities>(0x02)
            .unwrap();

        let svd = |block, index, vic| ModeSource::Svd {
            block,
            index,
            vic: Vic::new(vic),
        };
        let y420 = |block, index, vic| ModeSource::Y420Vdb {
            block,
            index,
            vic: Vic::new(vic),
        };
        let expected = [
            svd(1, 0, 16),
            svd(1, 1, 4),
            y420(1, 0, 96),
            y420(1, 1, 97),
            svd(2, 2, 31),
            svd(2, 3, 5),
            y420(2, 2, 101),
        ];
        assert!(
            caps.supported_modes()
                .iter()
                .map(|m| m.source)
                .eq(expected.map(Some))
        );
        for source in expected {
            let vic = source.vic().map(|v| v.get());
            let listed = match source {
                ModeSource::Svd { index, .. } => cea.vics.get(usize::from(index)).map(|v| v.0),
                ModeSource::Y420Vdb { index, .. } => cea.y420_vics.get(usize::from(index)).copied(),
                _ => unreachable!(),
            };
            assert_eq!(listed.map(u16::from), vic, "{source:?}");
        }
    }

    /// Without block numbers (a handler called through `process`), an SVD or a Y420 VDB VIC
    /// has no source, as a DTD has none.
    #[test]
    fn cta_vics_have_no_source_without_block_numbers() {
        let bytes = static_tests::edid_with_two_cta_blocks();
        let block: &[u8; 128] = bytes[128..256].try_into().unwrap();
        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[block], &mut caps, &mut Vec::new());

        assert_eq!(caps.supported_modes().len(), 4);
        assert!(caps.supported_modes().iter().all(|m| m.source.is_none()));
    }

    #[test]
    fn test_capabilities_take_hf_eeodb_from_block_1_only() {
        assert_eq!(
            hf_eeodb_of(&edid_with_cta_blocks(1, [Some(2), None])),
            Some(2)
        );
        // An HF-EEODB in block 2 declares nothing, as for `parse_edid`.
        assert_eq!(hf_eeodb_of(&edid_with_cta_blocks(2, [None, Some(2)])), None);
    }

    /// The `HfEeodbMisplaced` warnings capability parsing reports for `bytes`.
    fn misplaced(bytes: &[u8]) -> Vec<Option<u8>> {
        use crate::model::diagnostics::EdidWarning;
        let library = ExtensionLibrary::with_standard_handlers();
        let parsed = parse_edid(bytes, &library).unwrap();
        let caps = capabilities_from_edid(&parsed, &library);
        caps.iter_warnings()
            .filter_map(|w| match w.downcast_ref::<EdidWarning>() {
                Some(EdidWarning::HfEeodbMisplaced { block }) => Some(*block),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_a_misplaced_hf_eeodb_is_reported() {
        // In its place: nothing to report.
        assert_eq!(misplaced(&edid_with_cta_blocks(1, [Some(2), None])), []);
        // In block 2.
        assert_eq!(
            misplaced(&edid_with_cta_blocks(2, [None, Some(2)])),
            [Some(2)]
        );
        // In block 1, after another data block.
        let mut bytes = edid_with_cta_blocks(1, [None, None]);
        let block1 = &mut bytes[128..256];
        block1[2] = 9;
        block1[4..9].copy_from_slice(&[(2 << 5) | 1, 0x10, (7 << 5) | 2, 0x78, 2]);
        let sum = block1[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        block1[127] = 0u8.wrapping_sub(sum);
        assert_eq!(misplaced(&bytes), [Some(1)]);
        assert_eq!(hf_eeodb_of(&bytes), None);
    }

    #[test]
    fn test_default_options_leave_border_reading_unsettled() {
        let bytes = super::static_tests::edid_with_bordered_dtds();
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let caps = capabilities_from_edid(&parsed, &ExtensionLibrary::with_standard_handlers());

        let (modes, ambiguous) = bordered_modes_and_ambiguous(&caps);
        assert_eq!(modes.len(), 3);
        assert!(modes.iter().all(|m| m.dtd_border_reading.is_none()));
        assert_eq!(ambiguous, 3);
    }

    #[test]
    fn test_options_reach_every_dtd() {
        use crate::model::options::{DtdBorderPolicy, DtdBorderReading};

        let bytes = super::static_tests::edid_with_bordered_dtds();
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let options = DecodeOptions::new()
            .with_dtd_border_policy(DtdBorderPolicy::Fixed(DtdBorderReading::Edid14));
        let caps = capabilities_from_edid_with_options(
            &parsed,
            &ExtensionLibrary::with_standard_handlers(),
            options,
            &crate::ListOrder,
        );

        // The base block, the extension's DTD and its VTB-EXT DTB all read 1.4.
        let (modes, ambiguous) = bordered_modes_and_ambiguous(&caps);
        assert_eq!(modes.len(), 3);
        for mode in &modes {
            assert_eq!(mode.dtd_border_reading, Some(DtdBorderReading::Edid14));
        }
        let mode_1440 = modes.iter().find(|m| m.height == 1440).unwrap();
        assert_eq!(mode_1440.h_blank, Some(160));
        assert_eq!(ambiguous, 0);
    }

    // Verifies that with_standard_handlers() wires BaseBlockHandler into the pipeline.
    // Handler-level assertions live in base.rs and cea861.rs.
    /// Pushes a mode `n` pixels wide for each block, `n` being the block's number, or a
    /// mode 0 pixels high when the context has none.
    #[derive(Debug)]
    struct BlockNumberRecorder;

    impl ExtensionHandler for BlockNumberRecorder {
        fn process(
            &self,
            _: &[&[u8; 128]],
            _: &mut DisplayCapabilities,
            _: &mut Vec<ParseWarning>,
        ) {
        }

        fn process_in_context(
            &self,
            blocks: &[&[u8; 128]],
            caps: &mut DisplayCapabilities,
            _: &mut Vec<ParseWarning>,
            ctx: &HandlerContext<'_>,
        ) {
            for i in 0..blocks.len() {
                let mode = match ctx.block_number(i) {
                    Some(n) => VideoMode::new(n.into(), 1, 60u32, false),
                    None => VideoMode::new(0, 0, 60u32, false),
                };
                caps.push_mode(mode);
            }
        }
    }

    #[test]
    fn test_dispatch_numbers_blocks() {
        use crate::model::extension::ExtensionMetadata;

        let mut library = ExtensionLibrary::new();
        library.add_base_handler(BlockNumberRecorder);
        library.register(ExtensionMetadata {
            tag: 0x55,
            display_name: "Recorder".into(),
            handler: Some(Box::new(BlockNumberRecorder)),
        });
        let bytes = super::static_tests::edid_with_tagged_extensions();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid(&parsed, &library);

        let numbers: Vec<(u16, u16)> = caps
            .supported_modes()
            .iter()
            .map(|m| (m.width, m.height))
            .collect();
        assert_eq!(numbers, [(0, 1), (1, 1), (3, 1)]);
    }

    /// The DTD sources, with each mode's width and horizontal border.
    fn dtd_sources(caps: &DisplayCapabilities) -> Vec<(u16, u8, Option<ModeSource>)> {
        caps.supported_modes()
            .iter()
            .filter(|m| m.source.is_none() || matches!(m.source, Some(ModeSource::Dtd { .. })))
            .map(|m| (m.width, m.h_border, m.source))
            .collect()
    }

    #[test]
    fn test_dtd_sources_name_their_block() {
        let bytes = super::static_tests::edid_with_repeated_preferred_dtd();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid(&parsed, &ExtensionLibrary::with_standard_handlers());

        // The extension's repeat of the preferred timing is a declaration of its own, beside
        // the base block's, each with its borders and source.
        assert_eq!(
            dtd_sources(&caps),
            [
                (
                    1920,
                    2,
                    Some(ModeSource::Dtd {
                        block: 0,
                        area: DtdArea::Descriptors,
                        index: 0
                    })
                ),
                (
                    1920,
                    0,
                    Some(ModeSource::Dtd {
                        block: 1,
                        area: DtdArea::Descriptors,
                        index: 0
                    })
                ),
                (
                    2560,
                    2,
                    Some(ModeSource::Dtd {
                        block: 1,
                        area: DtdArea::Descriptors,
                        index: 1
                    })
                ),
            ]
        );
    }

    #[test]
    fn test_dtd_without_block_number_has_no_source() {
        use crate::capabilities::cea861::Cea861Handler;

        let bytes = super::static_tests::edid_with_repeated_preferred_dtd();
        let ext: &[u8; 128] = bytes[128..].try_into().unwrap();
        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[ext], &mut caps, &mut Vec::new());

        assert_eq!(dtd_sources(&caps), [(1920, 0, None), (2560, 2, None)]);
    }

    #[test]
    fn test_default_context_has_no_block_numbers() {
        let ctx = HandlerContext::default();
        assert_eq!(ctx.block_number(0), None);
        assert_eq!(ctx.options(), &DecodeOptions::new());

        let ctx = HandlerContext::new(DecodeOptions::new(), &[1, 3]);
        assert_eq!((ctx.block_number(1), ctx.block_number(2)), (Some(3), None));
    }

    #[test]
    fn test_standard_handlers_are_wired() {
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x
        bytes[0x14] = 0x80; // Digital input flag

        let mut sum = 0u8;
        for &b in bytes[..127].iter() {
            sum = sum.wrapping_add(b);
        }
        bytes[127] = 0u8.wrapping_sub(sum);

        let registry = ExtensionTagRegistry::new();
        let parsed = parse_edid(&bytes, &registry).unwrap();
        let caps = capabilities_from_edid(&parsed, &ExtensionLibrary::with_standard_handlers());

        assert!(caps.digital);
    }

    /// The static pipeline keeps the base block's warnings in alloc builds too (it used to
    /// drop them there, while bare no_std builds kept them).
    #[test]
    fn test_static_pipeline_keeps_base_block_warnings() {
        use crate::model::diagnostics::EdidWarning;
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x
        bytes[0x14] = 0x80;
        // DTD at 0x36: 1920×1080, 148.50 MHz, blanking 280 × 45, borders 8 / 2.
        bytes[0x36..0x48].copy_from_slice(&[
            0x02, 0x3A, 0x80, 0x18, 0x71, 0x38, 0x2D, 0x40, 88, 44, 0x45, 0x00, 0, 0, 0, 8, 2, 0x1E,
        ]);
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);

        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);
        assert!(caps.iter_warnings().any(|w| matches!(
            w,
            EdidWarning::DtdBordersAmbiguous {
                h_border: 8,
                v_border: 2
            }
        )));
        let dynamic = capabilities_from_edid(&parsed, &ExtensionLibrary::with_standard_handlers());
        assert_eq!(
            caps.iter_warnings().count(),
            dynamic.iter_warnings().count()
        );
    }
}

// Builds in every configuration, so the bare no_std path is covered too.
#[cfg(test)]
mod static_tests {
    use super::*;
    use crate::model::capabilities::{
        DisplayIdContainer, DisplayIdTiming, DtdArea, ModeSource, StaticContext, Vic, VideoMode,
    };
    use crate::model::diagnostics::EdidWarning;
    use crate::model::extension::ExtensionTagRegistry;
    use crate::model::options::{
        DisplayIdShortPreferred, DisplayIdTypeIBit7, DisplayIdTypeViiBit7,
    };
    use crate::parser::parse_edid;
    use display_types::DISPLAYID_PREFERRED_CAPACITY;

    // With the size mismatch, more parse warnings than `ParsedEdidRef` holds in bare no_std.
    const EXTENSIONS: usize = 10;

    /// A base block with an all-zero (invalid) manufacturer ID and `EXTENSIONS` blocks with
    /// the unknown tag `0x55`, followed by one stray byte.
    fn edid_with_unknown_extensions() -> [u8; 128 * (1 + EXTENSIONS) + 1] {
        let mut bytes = [0u8; 128 * (1 + EXTENSIONS) + 1];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x
        bytes[126] = EXTENSIONS as u8;
        for (i, block) in bytes.chunks_exact_mut(128).enumerate() {
            if i > 0 {
                block[0] = 0x55;
            }
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    /// A base block and three extensions tagged `0x55`, `0x66`, `0x55`: blocks 1 and 3 are
    /// `0x55`.
    pub(super) fn edid_with_tagged_extensions() -> [u8; 512] {
        let mut bytes = [0u8; 512];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x
        bytes[126] = 3;
        for (i, block) in bytes.chunks_exact_mut(128).enumerate() {
            block[0] = match i {
                0 => block[0],
                2 => 0x66,
                _ => 0x55,
            };
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    /// Pushes a mode `n` pixels wide for each block, `n` being the block's number.
    struct StaticBlockNumberRecorder;

    impl StaticExtensionHandler for StaticBlockNumberRecorder {
        fn tag(&self) -> u8 {
            0x55
        }

        fn process(&self, blocks: &[&[u8; 128]], ctx: &mut StaticContext<'_>) {
            for i in 0..blocks.len() {
                let n = ctx
                    .block_number(i)
                    .expect("the dispatch numbers every block");
                ctx.push_mode(VideoMode::new(n.into(), 1, 60u32, false));
            }
        }
    }

    #[test]
    fn test_static_pipeline_numbers_extension_blocks() {
        let bytes = edid_with_tagged_extensions();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[&StaticBlockNumberRecorder]);

        assert!(caps.iter_modes().map(|m| m.width).eq([1, 3]));
    }

    /// A base block and two CTA-861 extensions, each with a Video Data Block and a YCbCr
    /// 4:2:0 Video Data Block: block 1 declares SVDs 16, 4 and Y420 VICs 96, 97; block 2
    /// SVDs 31, 5 and Y420 VIC 101. Every VIC names a different mode.
    pub(super) fn edid_with_two_cta_blocks() -> [u8; 384] {
        let mut bytes = [0u8; 384];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x
        bytes[126] = 2;
        let declared: [(&[u8], &[u8]); 2] = [(&[16, 4], &[96, 97]), (&[31, 5], &[101])];
        for (block, (svds, y420)) in bytes[128..].chunks_exact_mut(128).zip(declared) {
            block[0] = 0x02; // CTA-861
            block[1] = 0x03;
            let mut at = 4;
            block[at] = (0x02 << 5) | svds.len() as u8; // Video Data Block
            block[at + 1..at + 1 + svds.len()].copy_from_slice(svds);
            at += 1 + svds.len();
            block[at] = (0x07 << 5) | (1 + y420.len() as u8); // Extended Tag Data Block
            block[at + 1] = 0x0E; // YCbCr 4:2:0 Video Data Block
            block[at + 2..at + 2 + y420.len()].copy_from_slice(y420);
            at += 2 + y420.len();
            block[2] = at as u8; // DTDs (none) start after the collection
        }
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    fn svd(block: u8, index: u8, vic: u16) -> Option<ModeSource> {
        Some(ModeSource::Svd {
            block,
            index,
            vic: Vic::new(vic),
        })
    }

    #[cfg(any(feature = "alloc", feature = "std"))]
    fn y420(block: u8, index: u8, vic: u16) -> Option<ModeSource> {
        Some(ModeSource::Y420Vdb {
            block,
            index,
            vic: Vic::new(vic),
        })
    }

    /// An SVD's index counts the SVDs of the CTA-861 blocks before its own, and a Y420 VDB
    /// VIC's the Y420 VDB VICs, as positions in `vics` and `y420_vics`. Without `alloc` the
    /// dispatch calls the handler once per block (with a new context each time); Y420 VDBs
    /// are decoded with `alloc` only.
    #[test]
    fn static_cta_vic_sources_count_across_blocks() {
        let bytes = edid_with_two_cta_blocks();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<16, _>(&parsed, STANDARD_HANDLERS);

        #[cfg(not(any(feature = "alloc", feature = "std")))]
        let expected = [svd(1, 0, 16), svd(1, 1, 4), svd(2, 2, 31), svd(2, 3, 5)];
        #[cfg(any(feature = "alloc", feature = "std"))]
        let expected = [
            svd(1, 0, 16),
            svd(1, 1, 4),
            y420(1, 0, 96),
            y420(1, 1, 97),
            svd(2, 2, 31),
            svd(2, 3, 5),
            y420(2, 2, 101),
        ];
        assert!(caps.iter_modes().map(|m| m.source).eq(expected));
    }

    /// The range limits offset setting and its warning reach the static pipeline, which
    /// decodes the base block by another path without `alloc`.
    #[test]
    fn static_pipeline_applies_the_range_limit_offset_setting() {
        use crate::model::options::RangeLimitOffsets;

        // EDID 1.3 with a range limits descriptor that sets the maximum vertical offset.
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[18..20].copy_from_slice(&[1, 3]);
        bytes[0x36..0x3B].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD, 0x02]);
        bytes[0x3B..0x3F].copy_from_slice(&[50, 75, 30, 80]);
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let warning = EdidWarning::RangeLimitOffsetsBeforeEdid14;

        for (setting, max_v_rate, warned) in [
            (RangeLimitOffsets::FromEdid14, 75, true),
            (RangeLimitOffsets::AnyVersion, 330, false),
        ] {
            let caps = capabilities_from_edid_static_with_options::<8, _, _>(
                &parsed,
                &[],
                DecodeOptions::new().with_range_limit_offsets(setting),
                &ListOrder,
            );
            assert_eq!(caps.max_v_rate, Some(max_v_rate), "{setting:?}");
            assert_eq!(caps.warnings().contains(&warning), warned, "{setting:?}");
        }
    }

    #[test]
    fn test_static_pipeline_keeps_parse_warnings_first() {
        let bytes = edid_with_unknown_extensions();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);

        let mut expected = [EdidWarning::UnknownExtension(0x55); 8];
        expected[0] = EdidWarning::SizeMismatch {
            expected: 128 * (1 + EXTENSIONS),
            actual: bytes.len(),
        };
        assert_eq!(caps.warnings(), expected);
        // 3 unknown extensions and the base block's `InvalidManufacturerId` did not fit,
        // whether the parser (bare no_std) or the static output (alloc) dropped them.
        assert_eq!(caps.warnings_dropped(), 4);
    }

    /// An 18-byte DTD with 2-pixel horizontal borders, V front porch 4 and V sync 5.
    fn bordered_dtd(clk: u16, h: (u16, u16), v: (u16, u16), fp: u8, sync: u8) -> [u8; 18] {
        let mut d = [0u8; 18];
        d[..2].copy_from_slice(&clk.to_le_bytes());
        d[2] = h.0 as u8;
        d[3] = h.1 as u8;
        d[4] = ((h.0 >> 8) as u8) << 4 | (h.1 >> 8) as u8;
        d[5] = v.0 as u8;
        d[6] = v.1 as u8;
        d[7] = ((v.0 >> 8) as u8) << 4 | (v.1 >> 8) as u8;
        d[8] = fp;
        d[9] = sync;
        d[10] = 0x45;
        d[15] = 2;
        d[17] = 0x1E;
        d
    }

    /// A bordered DTD in the base block (1920×1080), in a CTA-861 extension's VTB-EXT data
    /// block (1280×720) and in its DTD area (2560×1440).
    pub(super) fn edid_with_bordered_dtds() -> [u8; 256] {
        let mut bytes = [0u8; 256];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x
        bytes[0x36..0x48].copy_from_slice(&bordered_dtd(14850, (1920, 280), (1080, 45), 88, 44));
        bytes[126] = 1;
        let ext = &mut bytes[128..];
        ext[..4].copy_from_slice(&[0x02, 0x03, 28, 0]); // DTDs from byte 28
        // Extended tag data block (tag 7, 23 bytes): VTB-EXT, version 1, one DTB.
        ext[4..10].copy_from_slice(&[0xE0 | 23, 0x03, 0x01, 0x01, 0x00, 0x00]);
        ext[10..28].copy_from_slice(&bordered_dtd(7425, (1280, 370), (720, 30), 110, 40));
        ext[28..46].copy_from_slice(&bordered_dtd(24150, (2560, 160), (1440, 41), 48, 32));
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    /// A bordered 1920×1080 DTD in the base block, and a CTA-861 extension (block 1) whose
    /// DTDs are the same timing without borders, then a bordered 2560×1440.
    pub(super) fn edid_with_repeated_preferred_dtd() -> [u8; 256] {
        let mut bytes = [0u8; 256];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12..0x14].copy_from_slice(&[1, 4]); // EDID 1.4: base DTD 0 is preferred
        let preferred = bordered_dtd(14850, (1920, 280), (1080, 45), 88, 44);
        bytes[0x36..0x48].copy_from_slice(&preferred);
        bytes[126] = 1;
        let ext = &mut bytes[128..];
        ext[..4].copy_from_slice(&[0x02, 0x03, 4, 0]); // DTDs from byte 4
        ext[4..22].copy_from_slice(&preferred);
        ext[4 + 15] = 0; // no borders
        ext[22..40].copy_from_slice(&bordered_dtd(24150, (2560, 160), (1440, 41), 48, 32));
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    #[test]
    fn test_static_pipeline_reports_the_preferred_image_size() {
        let mut bytes = edid_with_repeated_preferred_dtd();
        bytes[0x36 + 12..0x36 + 15].copy_from_slice(&[0x3F, 0x43, 0x21]); // 575 × 323 mm
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);

        assert_eq!(caps.preferred_image_size_mm, Some((575, 323)));
    }

    #[test]
    fn test_static_pipeline_dtd_sources_name_their_block() {
        let bytes = edid_with_repeated_preferred_dtd();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(
            &parsed,
            &[crate::capabilities::cea861::CEA861_HANDLER],
        );

        let dtds = caps
            .iter_modes()
            .filter(|m| matches!(m.source, Some(ModeSource::Dtd { .. })))
            .map(|m| (m.width, m.h_border, m.source));
        assert!(dtds.eq([
            (
                1920,
                2,
                Some(ModeSource::Dtd {
                    block: 0,
                    area: DtdArea::Descriptors,
                    index: 0
                })
            ),
            (
                1920,
                0,
                Some(ModeSource::Dtd {
                    block: 1,
                    area: DtdArea::Descriptors,
                    index: 0
                })
            ),
            (
                2560,
                2,
                Some(ModeSource::Dtd {
                    block: 1,
                    area: DtdArea::Descriptors,
                    index: 1
                })
            ),
        ]));
    }

    fn with_checksums(mut bytes: [u8; 256]) -> [u8; 256] {
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    // The preferred timing in the static pipeline: these run in every build, bare `no_std`
    // included, where it comes from `decode_base_modes` rather than `BaseBlockHandler`.

    #[test]
    fn test_static_pipeline_sets_the_preferred_timing() {
        let bytes = edid_with_repeated_preferred_dtd();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);

        let preferred = caps.preferred_timing.as_ref().unwrap();
        assert_eq!((preferred.width, preferred.h_border), (1920, 2));
        assert_eq!(
            preferred.source,
            Some(ModeSource::Dtd {
                block: 0,
                area: DtdArea::Descriptors,
                index: 0
            })
        );
        assert!(caps.iter_modes().any(|m| m == preferred));
        // Its border warning is reported once, not once per use.
        assert_eq!(ambiguous_warnings(&caps), 1);
    }

    #[test]
    fn test_static_pipeline_no_preferred_timing_in_edid_1_3_without_the_bit() {
        let mut bytes = edid_with_repeated_preferred_dtd();
        bytes[0x13] = 3;
        bytes[0x36 + 12..0x36 + 15].copy_from_slice(&[0x3F, 0x43, 0x21]); // 575 × 323 mm
        let bytes = with_checksums(bytes);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);

        assert_eq!(caps.preferred_timing, None);
        assert_eq!(caps.preferred_image_size_mm, None);
        assert!(caps.iter_modes().any(|m| m.width == 1920)); // still decoded as a mode
    }

    #[test]
    fn test_static_pipeline_keeps_the_preferred_timing_when_the_mode_list_is_full() {
        let mut bytes = edid_with_repeated_preferred_dtd();
        bytes[0x23] = 0b0000_0001; // established 800×600 @ 60 Hz, decoded before the DTD
        let bytes = with_checksums(bytes);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<1, _>(&parsed, &[]);

        assert_eq!(caps.num_modes, 1);
        assert!(caps.iter_modes().all(|m| m.width == 800));
        assert_eq!(caps.preferred_timing.map(|m| m.width), Some(1920));
    }

    /// A base block of the given EDID revision and feature byte, with a 1920×1080 timing in
    /// `timing_slot` (if any) and a monitor name in every other slot before it.
    fn base_with_timing_in(revision: u8, features: u8, timing_slot: Option<usize>) -> [u8; 128] {
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12..0x14].copy_from_slice(&[1, revision]);
        bytes[0x18] = features;
        let slots = timing_slot.unwrap_or(4);
        for slot in 0..slots {
            let o = 0x36 + slot * 18;
            bytes[o..o + 5].copy_from_slice(&[0, 0, 0, 0xFC, 0]); // monitor name
            bytes[o + 5] = b'\n';
        }
        if let Some(slot) = timing_slot {
            let o = 0x36 + slot * 18;
            bytes[o..o + 18].copy_from_slice(&bordered_dtd(14850, (1920, 280), (1080, 45), 88, 44));
            bytes[o + 15] = 0; // no borders
        }
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        bytes
    }

    /// The preferred-timing warnings the static pipeline reports for `bytes`.
    fn preferred_timing_warnings(bytes: &[u8; 128]) -> ([Option<EdidWarning>; 2], usize) {
        let parsed = parse_edid(bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);
        let mut found = [None; 2];
        let mut n = 0;
        for w in caps.iter_warnings().filter(|w| {
            matches!(
                w,
                EdidWarning::PreferredTimingNotInFirstSlot { .. }
                    | EdidWarning::PreferredTimingBitClear
            )
        }) {
            if n < 2 {
                found[n] = Some(*w);
            }
            n += 1;
        }
        (found, n)
    }

    #[test]
    fn test_static_pipeline_reports_an_undecodable_preferred_timing() {
        let mut bytes = base_with_timing_in(4, 0, Some(0));
        bytes[0x3B] = 0; // V active 0 (low byte) …
        bytes[0x3D] &= 0x0F; // … and high nibble
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);

        assert_eq!(caps.preferred_timing, None);
        let expected = EdidWarning::DtdGeometryInvalid {
            h_active: 1920,
            h_blank: 280,
            v_active: 0,
            v_blank: 45,
        };
        assert_eq!(caps.iter_warnings().filter(|w| **w == expected).count(), 1);
    }

    /// The base block's warnings come in the same order with and without `alloc`, so a
    /// full warning list keeps the same ones in every build.
    #[test]
    fn test_static_pipeline_orders_base_warnings_the_same_in_every_build() {
        // Manufacturer ID all zero (invalid), timing in slot 1, with a 2-pixel border.
        let mut bytes = base_with_timing_in(4, 0, Some(1));
        bytes[0x48 + 15] = 2;
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);

        let expected = [
            EdidWarning::InvalidManufacturerId,
            EdidWarning::PreferredTimingNotInFirstSlot {
                timing_slot: Some(1),
            },
            EdidWarning::DtdBordersAmbiguous {
                h_border: 2,
                v_border: 0,
            },
        ];
        assert_eq!(caps.warnings(), expected);
        #[cfg(any(feature = "alloc", feature = "std"))]
        assert_eq!(alloc_warnings(&parsed), expected);
    }

    #[cfg(not(any(feature = "alloc", feature = "std")))]
    #[test]
    fn test_held_warnings_beyond_capacity_are_counted() {
        let mut held = HeldWarnings::default();
        for tag in 0..crate::MAX_STATIC_WARNINGS as u8 + 2 {
            held.push_warning(EdidWarning::UnknownExtension(tag));
        }
        let tags = held.warnings.iter().zip(0u8..);
        assert!(
            tags.map(|(w, tag)| *w == Some(EdidWarning::UnknownExtension(tag)))
                .eq([true; crate::MAX_STATIC_WARNINGS])
        );
        assert_eq!(held.dropped, 2);
    }

    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn test_a_sources_dropped_parse_warnings_are_counted() {
        struct Source([u8; 128]);
        impl EdidSource for Source {
            fn base_block(&self) -> &[u8; 128] {
                &self.0
            }
            fn extension_blocks(&self) -> impl Iterator<Item = &[u8; 128]> {
                core::iter::empty()
            }
            fn parse_warnings_dropped(&self) -> u16 {
                5
            }
        }
        let source = Source(base_with_timing_in(4, 0x02, Some(0)));
        let caps = capabilities_from_edid(&source, &ExtensionLibrary::new());
        assert_eq!(caps.warnings_dropped(), 5);
    }

    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn test_warnings_a_handler_puts_in_its_list_are_kept() {
        // A custom handler may use the `warnings` argument instead of `caps.push_warning`.
        use crate::model::extension::{ExtensionHandler, ExtensionMetadata};
        use crate::model::prelude::Arc;

        #[derive(Debug)]
        struct Listing(u8);
        impl ExtensionHandler for Listing {
            fn process(
                &self,
                _: &[&[u8; 128]],
                _: &mut DisplayCapabilities,
                warnings: &mut Vec<ParseWarning>,
            ) {
                warnings.push(Arc::new(EdidWarning::UnknownExtension(self.0)));
            }
        }
        let mut bytes = [0u8; 256];
        let mut base = base_with_timing_in(4, 0x02, Some(0));
        base[126] = 1;
        bytes[..128].copy_from_slice(&with_checksum(base));
        let mut extension = [0u8; 128];
        extension[0] = 0x02;
        bytes[128..].copy_from_slice(&with_checksum(extension));

        let mut library = ExtensionLibrary::new();
        library.add_base_handler(Listing(1));
        library.register(ExtensionMetadata {
            tag: 0x02,
            display_name: "listing".into(),
            handler: Some(Box::new(Listing(2))),
        });
        let parsed = parse_edid(&bytes, &library).unwrap();
        let caps = capabilities_from_edid(&parsed, &library);
        let tags: Vec<_> = caps
            .iter_warnings()
            .filter_map(|w| match w.downcast_ref::<EdidWarning>() {
                Some(EdidWarning::UnknownExtension(tag)) => Some(*tag),
                _ => None,
            })
            .collect();
        assert_eq!(tags, [1, 2]);
    }

    #[test]
    fn test_the_base_blocks_color_depth_is_kept_in_both_pipelines() {
        let mut bytes = base_with_timing_in(4, 0x02, Some(0));
        bytes[0x14] = 0xB0; // digital, 10 bits per color
        let bytes = with_checksum(bytes);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let depth = Some(crate::model::color::ColorBitDepth::Depth10);
        #[cfg(any(feature = "alloc", feature = "std"))]
        let library = ExtensionLibrary::with_standard_handlers();
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        let library = ExtensionLibrary::new();
        let caps = capabilities_from_edid(&parsed, &library);
        assert_eq!(caps.base_color_bit_depth, depth);
        let fixed = capabilities_from_edid_static::<4, _>(&parsed, &[]);
        assert_eq!(fixed.base_color_bit_depth, depth);

        // A DisplayID Display Parameters block that states 8 bits replaces one depth only.
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let mut params = [0u8; 29];
            params[27] = 2;
            let mut two = [0u8; 256];
            two[..128].copy_from_slice(&bytes);
            two[126] = 1;
            two[127] = two[127].wrapping_sub(1);
            let extension = displayid_extension(0x20, &[(0x21, 0, &params)]);
            two[128..].copy_from_slice(&with_checksum(extension));
            let parsed = parse_edid(&two, &library).unwrap();
            let caps = capabilities_from_edid(&parsed, &library);
            let replaced = Some(crate::model::color::ColorBitDepth::Depth8);
            assert_eq!(caps.color_bit_depth, replaced);
            assert_eq!(caps.base_color_bit_depth, depth);
        }
    }

    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn test_the_cta_extensions_revision_is_kept() {
        use crate::capabilities::cea861::{Cea861Capabilities, Cea861Flags};
        use crate::model::extension::ExtensionHandler;

        // As a DisplayID block that came first leaves it: CTA data with no revision.
        #[derive(Debug)]
        struct Earlier;
        impl ExtensionHandler for Earlier {
            fn process(
                &self,
                _: &[&[u8; 128]],
                caps: &mut DisplayCapabilities,
                _: &mut Vec<ParseWarning>,
            ) {
                caps.set_extension_data(0x02, Cea861Capabilities::new(Cea861Flags::empty()));
            }
        }

        let mut bytes = [0u8; 256];
        let mut base = base_with_timing_in(4, 0x02, Some(0));
        base[126] = 1;
        bytes[..128].copy_from_slice(&with_checksum(base));
        let mut extension = [0u8; 128];
        extension[..4].copy_from_slice(&[0x02, 3, 4, 0x30]);
        bytes[128..].copy_from_slice(&with_checksum(extension));

        for earlier in [false, true] {
            let mut library = ExtensionLibrary::with_standard_handlers();
            if earlier {
                library.add_base_handler(Earlier);
            }
            let parsed = parse_edid(&bytes, &library).unwrap();
            let caps = capabilities_from_edid(&parsed, &library);
            let cta = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
            assert_eq!(cta.revision, Some(3));
            assert_eq!(cta.flags.bits(), 0x30);
        }
    }

    /// How many warnings `capabilities_from_edid` reports for `bytes`, which have no
    /// extension a handler reads: those `DisplayCapabilities` holds, as display-types'
    /// `alloc` decides, and those it counts.
    fn reported_warnings(bytes: &[u8]) -> usize {
        let parsed = parse_edid(bytes, &ExtensionTagRegistry::new()).unwrap();
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let caps = capabilities_from_edid(&parsed, &library);
            caps.iter_warnings().count() + usize::from(caps.warnings_dropped())
        }
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        {
            let caps = capabilities_from_edid(&parsed, &ExtensionLibrary::new());
            caps.iter_warnings().count() + usize::from(caps.warnings_dropped())
        }
    }

    fn with_checksum(mut block: [u8; 128]) -> [u8; 128] {
        block[127] = 0;
        block[127] = 0u8.wrapping_sub(block.iter().fold(0u8, |a, &b| a.wrapping_add(b)));
        block
    }

    #[test]
    fn test_capabilities_from_edid_reports_as_many_warnings_in_every_build() {
        // The header's, the preferred timing's slot and its borders.
        let mut bytes = base_with_timing_in(4, 0, Some(1));
        bytes[0x48 + 15] = 2;
        assert_eq!(reported_warnings(&with_checksum(bytes)), 3);

        // An image size whose shape is not the preferred timing's, beside the header's.
        let mut bytes = base_with_timing_in(4, 0x02, Some(0));
        bytes[0x36 + 12..0x36 + 15].copy_from_slice(&[0xF4, 0xF4, 0x11]); // 500 x 500 mm
        assert_eq!(reported_warnings(&with_checksum(bytes)), 2);

        // More base block warnings than are held without `alloc`: the header's, and four CVT
        // codes with the reserved lines byte in each of three descriptors.
        let mut bytes = base_with_timing_in(4, 0x02, Some(0));
        for slot in 1..4 {
            let o = 0x36 + slot * 18;
            bytes[o..o + 6].copy_from_slice(&[0, 0, 0, 0xF8, 0, 0x01]);
            for code in bytes[o + 6..o + 18].chunks_exact_mut(3) {
                code.copy_from_slice(&[0x00, 0x10, 0x08]);
            }
        }
        assert_eq!(reported_warnings(&with_checksum(bytes)), 13);

        // Ten unknown extensions: more than the parser keeps without `alloc`.
        const EXTENSIONS: usize = crate::parser::MAX_PARSE_WARNINGS + 2;
        let mut bytes = [0u8; 128 * (1 + EXTENSIONS)];
        let mut base = base_with_timing_in(4, 0x02, Some(0));
        base[126] = EXTENSIONS as u8;
        bytes[..128].copy_from_slice(&with_checksum(base));
        for (i, block) in bytes.chunks_exact_mut(128).enumerate().skip(1) {
            let mut extension = [0u8; 128];
            extension[0] = i as u8; // unknown tags 0x01..
            block.copy_from_slice(&with_checksum(extension));
        }
        // Tag 2 is CTA-861's, which the registry here does not know either; its block is
        // empty, so the standard handler reports nothing for it.
        assert_eq!(reported_warnings(&bytes), EXTENSIONS + 1);
    }

    /// The warnings `capabilities_from_edid` reports with the standard handlers, in order.
    #[cfg(any(feature = "alloc", feature = "std"))]
    fn alloc_warnings(parsed: &impl EdidSource) -> Vec<EdidWarning> {
        let caps = capabilities_from_edid(parsed, &ExtensionLibrary::with_standard_handlers());
        caps.iter_warnings()
            .map(|w| *w.downcast_ref::<EdidWarning>().unwrap())
            .collect()
    }

    /// Warnings from the parser, the base block and a CTA-861 block come in the order they
    /// occurred, in both pipelines: the parser's first, then the base block's, then the CTA
    /// block's in byte order (an unknown VIC before the malformed data block after it).
    #[test]
    fn test_warnings_come_in_the_order_found_in_every_pipeline() {
        let mut bytes = [0u8; 257];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x; manufacturer ID all zero (invalid)
        bytes[126] = 1;
        let ext = &mut bytes[128..256];
        // The data block collection is bytes 4–9: a VDB with the reserved bytes `80h` and
        // `FFh`, which name no timing, then an Audio Data Block header claiming 8 bytes
        // where 2 are left.
        ext[..4].copy_from_slice(&[0x02, 0x03, 10, 0]);
        ext[4..8].copy_from_slice(&[(2 << 5) | 2, 0x80, 0xFF, (1 << 5) | 8]);
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();

        let unknown = |index, vic| EdidWarning::UnknownTimingCode {
            code: crate::model::capabilities::TimingCode::Vic(Vic::new(vic)),
            mode_source: Some(ModeSource::Svd {
                block: 1,
                index,
                vic: Vic::new(vic),
            }),
        };
        let expected = [
            EdidWarning::SizeMismatch {
                expected: 256,
                actual: 257,
            },
            EdidWarning::InvalidManufacturerId,
            unknown(0, 128),
            unknown(1, 255),
            EdidWarning::MalformedDataBlock,
        ];
        let caps = capabilities_from_edid_static::<8, _>(&parsed, STANDARD_HANDLERS);
        assert_eq!(caps.warnings(), expected);
        #[cfg(any(feature = "alloc", feature = "std"))]
        assert_eq!(alloc_warnings(&parsed), expected);
    }

    /// DisplayID timings carried in CTA data blocks are sourced `DisplayId { container:
    /// CtaDataBlock, .. }` by the CTA block and their position among the block's timings of
    /// their type, in both pipelines (alloc builds only: these data blocks are not decoded in
    /// bare `no_std`). A null T7VTDB descriptor takes its position; an unknown T8VTDB code is
    /// reported with its source.
    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn cta_borne_displayid_timings_are_sourced_in_both_pipelines() {
        use crate::model::capabilities::{DisplayIdContainer, DisplayIdTiming, DmtId, TimingCode};
        // A Type VII descriptor, 1920×1080 @ 60 Hz, every field stored as value − 1.
        let mut t7 = [0u8; 20];
        t7[0..3].copy_from_slice(&(148_500u32 - 1).to_le_bytes()[..3]);
        for (at, value) in [(4, 1920u16), (6, 280), (8, 88), (10, 44)] {
            t7[at..at + 2].copy_from_slice(&(value - 1).to_le_bytes());
        }
        for (at, value) in [(12, 1080u16), (14, 45), (16, 4), (18, 5)] {
            t7[at..at + 2].copy_from_slice(&(value - 1).to_le_bytes());
        }
        let ext_tag = |tag: u8, length: u8| [(7 << 5) | length, tag];
        let mut collection = Vec::new();
        // T7VTDB: the extended tag, the revision byte, one 20-byte descriptor.
        collection.extend_from_slice(&ext_tag(0x22, 22)); // T7VTDB, null descriptor
        collection.extend_from_slice(&[0; 21]);
        collection.extend_from_slice(&ext_tag(0x22, 22)); // T7VTDB, 1080p60
        collection.extend_from_slice(&[0]);
        collection.extend_from_slice(&t7);
        collection.extend_from_slice(&ext_tag(0x23, 4)); // T8VTDB: DMT 23h, then FFh
        collection.extend_from_slice(&[0x00, 0x23, 0xFF]);
        collection.extend_from_slice(&ext_tag(0x2A, 8)); // T10VTDB: 1280×720 @ 60 Hz
        collection.extend_from_slice(&[0x00, 0x00, 0xFF, 0x04, 0xCF, 0x02, 59]);

        let mut bytes = [0u8; 256];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = 1;
        let dtd_offset = 4 + collection.len() as u8;
        bytes[128..132].copy_from_slice(&[0x02, 0x03, dtd_offset, 0]);
        bytes[132..132 + collection.len()].copy_from_slice(&collection);
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();

        let source = |timing, index, code| {
            Some(ModeSource::DisplayId {
                block: 1,
                container: DisplayIdContainer::CtaDataBlock,
                timing,
                index,
                code,
            })
        };
        let dmt = |id| Some(TimingCode::Dmt(DmtId::new(id)));
        let expected = [
            source(DisplayIdTiming::TypeVII, 1, None),
            source(DisplayIdTiming::TypeVIII, 0, dmt(0x23)),
            source(DisplayIdTiming::TypeX, 0, None),
        ];
        let unknown = EdidWarning::UnknownTimingCode {
            code: TimingCode::Dmt(DmtId::new(0xFF)),
            mode_source: source(DisplayIdTiming::TypeVIII, 1, dmt(0xFF)),
        };
        let is_displayid = |m: &&VideoMode| matches!(m.source, Some(ModeSource::DisplayId { .. }));

        let library = ExtensionLibrary::with_standard_handlers();
        let alloc = capabilities_from_edid(&parsed, &library);
        let sources: Vec<_> = alloc
            .supported_modes()
            .iter()
            .filter(is_displayid)
            .map(|m| m.source)
            .collect();
        assert_eq!(sources, expected);
        assert!(alloc_warnings(&parsed).contains(&unknown));
        // The data blocks' own lists carry the sources too.
        let cea = alloc
            .get_extension_data::<crate::capabilities::cea861::Cea861Capabilities>(0x02)
            .unwrap();
        assert_eq!(cea.t7_vtdb[0].mode.source, expected[0]);
        assert_eq!(cea.t8_vtdb[0].timings[0].source, expected[1]);

        let stat = capabilities_from_edid_static::<64, _>(&parsed, STANDARD_HANDLERS);
        let sources: Vec<_> = stat
            .iter_modes()
            .filter(is_displayid)
            .map(|m| m.source)
            .collect();
        assert_eq!(sources, expected);
        assert!(stat.warnings().contains(&unknown));
    }

    // -----------------------------------------------------------------------
    // The DisplayID preferred bit, recorded in both pipelines
    // -----------------------------------------------------------------------

    /// The section header version bytes of DisplayID 1.3 (§4.1) and DisplayID 2.0.
    const DISPLAYID_1_3: u8 = 0x13;
    const DISPLAYID_2_0: u8 = 0x20;
    /// Data block tags: DisplayID 1.3 Table 4-1 (Types I, II, III, V, VI) and 2.1a Table
    /// 4-1 (Type VII).
    const TAG_I: u8 = 0x03;
    const TAG_II: u8 = 0x04;
    const TAG_III: u8 = 0x05;
    const TAG_V: u8 = 0x11;
    const TAG_VI: u8 = 0x13;
    const TAG_VII: u8 = 0x22;
    /// The preferred bit of every type: bit 7 of its byte.
    const PREFERRED: u8 = 0x80;

    /// A DisplayID extension block (tag 70h) holding `blocks`, each `(tag, revision,
    /// payload)`.
    fn displayid_extension(version: u8, blocks: &[(u8, u8, &[u8])]) -> [u8; 128] {
        let mut ext = [0u8; 128];
        ext[0] = 0x70;
        ext[1] = version;
        let mut end = 5;
        for &(tag, revision, payload) in blocks {
            ext[end..end + 3].copy_from_slice(&[tag, revision, payload.len() as u8]);
            ext[end + 3..end + 3 + payload.len()].copy_from_slice(payload);
            end += 3 + payload.len();
        }
        ext[2] = (end - 5) as u8;
        let sum = ext[1..end].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        ext[end] = 0u8.wrapping_sub(sum);
        ext
    }

    /// An EDID 1.4 base block (all zero but the header, the version and the extension
    /// count) followed by `extensions`, checksummed.
    fn edid_with_extensions(extensions: &[[u8; 128]]) -> [u8; 512] {
        let mut bytes = [0u8; 512];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = extensions.len() as u8;
        for (i, ext) in extensions.iter().enumerate() {
            bytes[128 * (i + 1)..128 * (i + 2)].copy_from_slice(ext);
        }
        for block in bytes[..128 * (extensions.len() + 1)].chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    /// A Type I or Type VII descriptor (DisplayID 1.3 Table 4-18, 2.1a Table 4-18): a raw
    /// pixel clock, 1920×1080 with its blanking, and `options` in byte 3.
    fn detailed_20(raw_clock: u32, options: u8) -> [u8; 20] {
        let mut d = [0u8; 20];
        d[0..3].copy_from_slice(&raw_clock.to_le_bytes()[..3]);
        d[3] = options;
        for (at, value) in [(4, 1920u16), (6, 280), (8, 88), (10, 44)] {
            d[at..at + 2].copy_from_slice(&(value - 1).to_le_bytes());
        }
        for (at, value) in [(12, 1080u16), (14, 45), (16, 4), (18, 5)] {
            d[at..at + 2].copy_from_slice(&(value - 1).to_le_bytes());
        }
        d
    }

    /// The source of the DisplayID timing at `index` among its type in the section of EDID
    /// block `block`.
    fn section_timing(block: u8, timing: DisplayIdTiming, index: u8) -> ModeSource {
        ModeSource::DisplayId {
            block,
            container: DisplayIdContainer::Section,
            timing,
            index,
            code: None,
        }
    }

    /// What each pipeline recorded as preferred: the sources in order, and the number dropped.
    fn recorded_preferred(
        bytes: &[u8],
        options: DecodeOptions,
    ) -> (
        [Option<ModeSource>; DISPLAYID_PREFERRED_CAPACITY],
        u16,
        [Option<ModeSource>; DISPLAYID_PREFERRED_CAPACITY],
        u16,
    ) {
        let parsed = parse_edid(bytes, STANDARD_HANDLERS).unwrap();
        let stat = capabilities_from_edid_static_with_options::<64, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &ListOrder,
        );
        let list = |l: &display_types::SourceList<DISPLAYID_PREFERRED_CAPACITY>| {
            let mut out = [None; DISPLAYID_PREFERRED_CAPACITY];
            for (slot, source) in out.iter_mut().zip(l.iter()) {
                *slot = Some(*source);
            }
            out
        };
        let (alloc, alloc_dropped);
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let caps = capabilities_from_edid_with_options(&parsed, &library, options, &ListOrder);
            alloc = list(&caps.displayid_preferred);
            alloc_dropped = caps.displayid_preferred.dropped();
        }
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        {
            alloc = list(&stat.displayid_preferred);
            alloc_dropped = stat.displayid_preferred.dropped();
        }
        (
            alloc,
            alloc_dropped,
            list(&stat.displayid_preferred),
            stat.displayid_preferred.dropped(),
        )
    }

    /// Asserts both pipelines recorded exactly `expected`, and dropped `dropped`.
    fn assert_preferred(bytes: &[u8], expected: &[ModeSource], dropped: u16) {
        assert_preferred_with(bytes, DecodeOptions::new(), expected, dropped);
    }

    /// [`assert_preferred`] under `options`.
    fn assert_preferred_with(
        bytes: &[u8],
        options: DecodeOptions,
        expected: &[ModeSource],
        dropped: u16,
    ) {
        let mut want = [None; DISPLAYID_PREFERRED_CAPACITY];
        for (slot, source) in want.iter_mut().zip(expected) {
            *slot = Some(*source);
        }
        let (alloc, alloc_dropped, stat, stat_dropped) = recorded_preferred(bytes, options);
        assert_eq!((alloc, alloc_dropped), (want, dropped), "alloc pipeline");
        assert_eq!((stat, stat_dropped), (want, dropped), "static pipeline");
    }

    /// Each DisplayID 1.3 type that carries a preferred bit records the timing that sets it,
    /// and only that: a Type I with the bit clear, a null Type I with it set and a Type VI
    /// with a zero clock are not recorded. A Type II is recorded though it decodes to nothing.
    /// The DisplayID 2 Type VII is recorded in revision 0 and not in revision 2. Two blocks
    /// come out in address order.
    #[test]
    fn displayid_preferred_bits_are_recorded_in_both_pipelines() {
        let type_i = [
            detailed_20(14_849, PREFERRED),
            detailed_20(14_849, 0),
            detailed_20(0, PREFERRED),
        ]
        .concat_20();
        // Type II (11 bytes): only byte 3 matters here.
        let mut type_ii = [0u8; 11];
        type_ii[3] = PREFERRED;
        // Type III (3 bytes): byte 0 bit 7; the second is the preferred one.
        let type_iii = [0x00, 0x00, 0x00, PREFERRED | 0x12, 0x00, 0x00];
        // Type V (7 bytes).
        let type_v = [PREFERRED, 0, 0, 0, 0, 0, 0];
        // Type VI (14 bytes): a clock of 148,500 kHz with bit 23 set, then a zero clock with
        // bit 23 set.
        let mut type_vi = [0u8; 28];
        type_vi[0..2].copy_from_slice(&148_500u32.to_le_bytes()[..2]);
        type_vi[2] = (148_500u32 >> 16) as u8 | PREFERRED;
        type_vi[14 + 2] = PREFERRED;
        let v1_first = displayid_extension(
            DISPLAYID_1_3,
            &[
                (TAG_I, 0, &type_i),
                (TAG_II, 0, &type_ii),
                (TAG_III, 0, &type_iii),
            ],
        );
        let v1_second =
            displayid_extension(DISPLAYID_1_3, &[(TAG_V, 0, &type_v), (TAG_VI, 0, &type_vi)]);

        // Preferred, not preferred, and a null descriptor (clock 0) with the bit set.
        let type_vii = [
            detailed_20(148_499, PREFERRED),
            detailed_20(148_499, 0),
            detailed_20(0, PREFERRED),
        ]
        .concat_20();
        let type_vii_rev2 = detailed_20(148_499, PREFERRED);
        // One section in two blocks: the handlers read the blocks as its fragments.
        let bytes = edid_with_extensions(&[v1_first, v1_second]);
        assert_preferred(
            &bytes,
            &[
                section_timing(1, DisplayIdTiming::TypeI, 0),
                section_timing(1, DisplayIdTiming::TypeII, 0),
                section_timing(1, DisplayIdTiming::TypeIII, 1),
                section_timing(2, DisplayIdTiming::TypeV, 0),
                section_timing(2, DisplayIdTiming::TypeVI, 0),
            ],
            0,
        );

        // A DisplayID 2 section: Type VII is recorded in revision 0 and not in revision 2.
        let v2 = displayid_extension(
            DISPLAYID_2_0,
            &[(TAG_VII, 0, &type_vii), (TAG_VII, 2, &type_vii_rev2)],
        );
        assert_preferred(
            &edid_with_extensions(&[v2]),
            &[section_timing(1, DisplayIdTiming::TypeVII, 0)],
            0,
        );
    }

    /// A Type VI descriptor is padding when its 22-bit pixel clock is zero, whatever the two
    /// flags above it say: here bit 22 (an aspect ratio and size follow: 17 bytes) and bit 23
    /// (preferred) are both set. It is skipped whole, the descriptor after it is read from the
    /// right byte, and only that one is recorded, at index 1 (a descriptor counts whether or
    /// not it is padding).
    #[test]
    fn displayid_type_vi_padding_is_judged_by_the_clock_alone() {
        /// Byte 2 bit 6, bit 22 of the first three bytes (DisplayID 1.3 Table 4-28).
        const ASPECT_PRESENT: u8 = 0x40;
        let mut type_vi = [0u8; 17 + 14];
        type_vi[2] = ASPECT_PRESENT | PREFERRED;
        type_vi[17..19].copy_from_slice(&148_500u32.to_le_bytes()[..2]);
        type_vi[17 + 2] = (148_500u32 >> 16) as u8 | PREFERRED;
        let ext = displayid_extension(DISPLAYID_1_3, &[(TAG_VI, 0, &type_vi)]);
        assert_preferred(
            &edid_with_extensions(&[ext]),
            &[section_timing(1, DisplayIdTiming::TypeVI, 1)],
            0,
        );
    }

    /// More timings marked preferred than the list holds: the first eight (in address order)
    /// stay and the rest are counted, in both pipelines.
    #[test]
    fn displayid_preferred_overflow_is_counted_in_both_pipelines() {
        // Ten Type III descriptors, every one with the bit set.
        let mut type_iii = [0u8; 30];
        for descriptor in type_iii.chunks_exact_mut(3) {
            descriptor[0] = PREFERRED;
        }
        let ext = displayid_extension(DISPLAYID_1_3, &[(TAG_III, 0, &type_iii)]);
        let bytes = edid_with_extensions(&[ext]);
        let mut expected =
            [section_timing(1, DisplayIdTiming::TypeIII, 0); DISPLAYID_PREFERRED_CAPACITY];
        for (i, source) in expected.iter_mut().enumerate() {
            *source = section_timing(1, DisplayIdTiming::TypeIII, i as u8);
        }
        assert_preferred(&bytes, &expected, 2);
    }

    /// A CTA-861 extension block (revision 3) holding the data block collection `collection`.
    fn cta_extension(collection: &[u8]) -> [u8; 128] {
        let mut ext = [0u8; 128];
        ext[..4].copy_from_slice(&[0x02, 0x03, 4 + collection.len() as u8, 0]);
        ext[4..4 + collection.len()].copy_from_slice(collection);
        ext
    }

    /// A T7VTDB (extended tag 22h, DisplayID 2.1a §4.3.1 packed in a CTA data block): the
    /// revision byte, then one 20-byte descriptor with `options` in its byte 3.
    fn t7vtdb(options: u8) -> [u8; 23] {
        t7vtdb_at(148_499, options)
    }

    /// [`t7vtdb`] with the descriptor's raw pixel clock `raw_clock` (the clock is one more, in
    /// kHz).
    fn t7vtdb_at(raw_clock: u32, options: u8) -> [u8; 23] {
        let mut block = [0u8; 23];
        // The extended tag data block header: tag 7, length 22 (extended tag, revision,
        // 20 bytes).
        block[..3].copy_from_slice(&[(7 << 5) | 22, 0x22, 0x00]);
        block[3..].copy_from_slice(&detailed_20(raw_clock, options));
        block
    }

    /// The source of a T7VTDB's timing, carried in a CTA data block of EDID block `block`.
    fn t7vtdb_source(block: u8) -> ModeSource {
        ModeSource::DisplayId {
            block,
            container: DisplayIdContainer::CtaDataBlock,
            timing: DisplayIdTiming::TypeVII,
            index: 0,
            code: None,
        }
    }

    /// A T7VTDB's descriptor byte 3 bit 7: 4:2:0 support by default (edid-decode, NVIDIA),
    /// preferred under `Preferred` (libdisplay-info), with no `y420` then. A T7VTDB with the
    /// bit clear is neither, under both. The same in a CTA extension and in a DisplayID CTA
    /// block (`81h`).
    /// Alloc builds only: the static pipeline decodes extended-tag timing blocks with `alloc`.
    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn t7vtdb_bit_7_setting() {
        use crate::model::options::T7vtdbBit7;
        // DisplayID 2 CTA DisplayID block (tag 81h), in a 2.0 section.
        const TAG_CTA_DISPLAYID: u8 = 0x81;
        let in_cta = |options| edid_with_extensions(&[cta_extension(&t7vtdb(options))]);
        let in_displayid = |options| {
            edid_with_extensions(&[displayid_extension(
                DISPLAYID_2_0,
                &[(TAG_CTA_DISPLAYID, 0, &t7vtdb(options))],
            )])
        };
        let as_preferred = DecodeOptions::new().with_t7vtdb_bit_7(T7vtdbBit7::Preferred);
        let default = DecodeOptions::new();

        for edid in [in_cta as fn(u8) -> [u8; 512], in_displayid] {
            let marked = edid(PREFERRED);
            assert_preferred_with(&marked, default, &[], 0);
            assert_eq!(y420_modes(&marked, default), (1, 1));
            assert_preferred_with(&marked, as_preferred, &[t7vtdb_source(1)], 0);
            assert_eq!(y420_modes(&marked, as_preferred), (0, 0));

            let unmarked = edid(0);
            for options in [default, as_preferred] {
                assert_preferred_with(&unmarked, options, &[], 0);
                assert_eq!(y420_modes(&unmarked, options), (0, 0));
            }
        }
    }

    /// A T7VTDB's byte 3 bit 7 under `Ycbcr420AboveMinimumPixelClock` (NVIDIA): 4:2:0 support
    /// only above 590,000 kHz, strictly. At 590,000 kHz and below it is neither 4:2:0 nor
    /// preferred; `Ycbcr420` reads it at every clock. Nothing is recorded as preferred under
    /// any of the three but `Preferred`.
    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn t7vtdb_ycbcr420_above_the_minimum_pixel_clock() {
        use crate::model::options::T7vtdbBit7;
        let gated =
            DecodeOptions::new().with_t7vtdb_bit_7(T7vtdbBit7::Ycbcr420AboveMinimumPixelClock);
        let any_clock = DecodeOptions::new();
        let preferred = DecodeOptions::new().with_t7vtdb_bit_7(T7vtdbBit7::Preferred);
        let in_cta =
            |raw_clock, bits| edid_with_extensions(&[cta_extension(&t7vtdb_at(raw_clock, bits))]);
        // The clock is the raw value plus one kHz.
        const BELOW: u32 = 589_998; // 589,999 kHz
        const AT: u32 = 589_999; // 590,000 kHz
        const ABOVE: u32 = 590_000; // 590,001 kHz

        for (raw_clock, gated_y420) in [(BELOW, 0), (AT, 0), (ABOVE, 1)] {
            let marked = in_cta(raw_clock, PREFERRED);
            assert_eq!(
                y420_modes(&marked, gated),
                (gated_y420, gated_y420),
                "clock {raw_clock}"
            );
            assert_eq!(y420_modes(&marked, any_clock), (1, 1), "clock {raw_clock}");
            assert_eq!(y420_modes(&marked, preferred), (0, 0), "clock {raw_clock}");
            assert_preferred_with(&marked, gated, &[], 0);
            assert_preferred_with(&marked, any_clock, &[], 0);
            // The bit clear is never 4:2:0.
            assert_eq!(y420_modes(&in_cta(raw_clock, 0), gated), (0, 0));
        }
    }

    /// A T7VTDB's preferred bit is recorded whether or not its timing decodes, as in a
    /// DisplayID section: a descriptor whose h_active is `FFFFh` decodes to no mode and is
    /// recorded; a null descriptor (zero pixel clock) with the bit set is padding and is not;
    /// nor is a payload of the wrong length. In every build: bare `no_std` decodes no T7VTDB
    /// timing and still records the bit.
    #[test]
    fn t7vtdb_preferred_does_not_depend_on_the_timing_decoding() {
        use crate::model::options::T7vtdbBit7;
        let as_preferred = DecodeOptions::new().with_t7vtdb_bit_7(T7vtdbBit7::Preferred);
        let in_cta = |block: &[u8]| edid_with_extensions(&[cta_extension(block)]);

        // A decodable descriptor with the bit set: recorded under `Preferred` only.
        assert_preferred_with(
            &in_cta(&t7vtdb(PREFERRED)),
            as_preferred,
            &[t7vtdb_source(1)],
            0,
        );
        assert_preferred_with(&in_cta(&t7vtdb(PREFERRED)), DecodeOptions::new(), &[], 0);

        // The block's bytes 3..23 are the descriptor; its h_active is bytes 4..6 of that.
        let mut undecodable = t7vtdb(PREFERRED);
        undecodable[7..9].copy_from_slice(&[0xFF, 0xFF]);
        let bytes = in_cta(&undecodable);
        assert_preferred_with(&bytes, as_preferred, &[t7vtdb_source(1)], 0);

        let mut null = t7vtdb(PREFERRED);
        null[3..6].fill(0);
        assert_preferred_with(&in_cta(&null), as_preferred, &[], 0);

        // One byte too many for M = 0: the payload is not a T7VTDB.
        let mut long = [0u8; 24];
        long[..23].copy_from_slice(&t7vtdb(PREFERRED));
        long[0] += 1;
        assert_preferred_with(&in_cta(&long), as_preferred, &[], 0);
    }

    /// How many modes of each pipeline's list set `y420`, under `options`.
    fn y420_modes(bytes: &[u8], options: DecodeOptions) -> (usize, usize) {
        let parsed = parse_edid(bytes, STANDARD_HANDLERS).unwrap();
        let stat = capabilities_from_edid_static_with_options::<64, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &ListOrder,
        );
        let stat_count = stat.iter_modes().filter(|m| m.y420).count();
        #[cfg(any(feature = "alloc", feature = "std"))]
        let alloc_count = {
            let library = ExtensionLibrary::with_standard_handlers();
            capabilities_from_edid_with_options(&parsed, &library, options, &ListOrder)
                .supported_modes()
                .iter()
                .filter(|m| m.y420)
                .count()
        };
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        let alloc_count = stat_count;
        (alloc_count, stat_count)
    }

    /// DisplayID 1.3 Type I byte 3 bit 7 from block revision 2: preferred by default, as the
    /// standard and three implementations read it; `Ycbcr420FromRevision2` reads it as 4:2:0
    /// support (edid-decode), recording nothing and setting `y420`. Revisions 0 and 1 are
    /// preferred under both.
    #[test]
    fn displayid_type_i_bit_7_setting() {
        // The second timing does not set the bit, and takes no `y420` from any revision.
        let descriptor = [detailed_20(14_849, PREFERRED), detailed_20(22_199, 0)].concat_20();
        let ext = |revision| {
            edid_with_extensions(&[displayid_extension(
                DISPLAYID_1_3,
                &[(TAG_I, revision, &descriptor)],
            )])
        };
        let source = [section_timing(1, DisplayIdTiming::TypeI, 0)];
        let as_420 = DecodeOptions::new()
            .with_displayid_type_i_bit_7(DisplayIdTypeIBit7::Ycbcr420FromRevision2);

        let default = DecodeOptions::new();
        assert_preferred_with(&ext(2), default, &source, 0);
        assert_eq!(y420_modes(&ext(2), default), (0, 0));
        assert_preferred_with(&ext(2), as_420, &[], 0);
        assert_eq!(y420_modes(&ext(2), as_420), (1, 1));
        for revision in [0, 1] {
            assert_preferred_with(&ext(revision), as_420, &source, 0);
            assert_eq!(y420_modes(&ext(revision), as_420), (0, 0));
        }
    }

    /// DisplayID 1.3 Type III and Type V: the preferred bit is read by default and, under
    /// `Ignore`, not (NVIDIA's reading) for both types.
    #[test]
    fn displayid_short_preferred_setting() {
        let type_iii = [PREFERRED | 0x12, 0, 0];
        let type_v = [PREFERRED, 0, 0, 0, 0, 0, 0];
        let bytes = edid_with_extensions(&[displayid_extension(
            DISPLAYID_1_3,
            &[(TAG_III, 0, &type_iii), (TAG_V, 0, &type_v)],
        )]);
        assert_preferred_with(
            &bytes,
            DecodeOptions::new(),
            &[
                section_timing(1, DisplayIdTiming::TypeIII, 0),
                section_timing(1, DisplayIdTiming::TypeV, 0),
            ],
            0,
        );
        let ignore =
            DecodeOptions::new().with_displayid_short_preferred(DisplayIdShortPreferred::Ignore);
        assert_preferred_with(&bytes, ignore, &[], 0);
    }

    /// DisplayID 2 Type VII byte 3 bit 7 in revision 2: 4:2:0 by default (the standard,
    /// edid-decode, NVIDIA), preferred under `AlwaysPreferred` (Linux), with no `y420`.
    /// Revision 0 is preferred under both.
    #[test]
    fn displayid_type_vii_bit_7_setting() {
        let descriptor = detailed_20(148_499, PREFERRED);
        let ext = |revision| {
            edid_with_extensions(&[displayid_extension(
                DISPLAYID_2_0,
                &[(TAG_VII, revision, &descriptor)],
            )])
        };
        let source = [section_timing(1, DisplayIdTiming::TypeVII, 0)];
        let always = DecodeOptions::new()
            .with_displayid_type_vii_bit_7(DisplayIdTypeViiBit7::AlwaysPreferred);

        let default = DecodeOptions::new();
        assert_preferred_with(&ext(2), default, &[], 0);
        assert_eq!(y420_modes(&ext(2), default), (1, 1));
        assert_preferred_with(&ext(2), always, &source, 0);
        assert_eq!(y420_modes(&ext(2), always), (0, 0));
        assert_preferred_with(&ext(0), default, &source, 0);
        assert_preferred_with(&ext(0), always, &source, 0);
    }

    /// The block revision is bits 2:0 of a data block's second byte; the bits above are other
    /// fields (DisplayID 2.1a Table 4-17: bit 3 is Type VII's DSC pass-through flag from
    /// revision 1; DisplayID 1.3's Type I Detailed Timing Data Block, Table 4-17: bits 7:3 of
    /// Type I's are reserved). A Type VII in
    /// revision 1, with or without DSC pass-through, is preferred with no `y420`; in revision 2
    /// with it, 4:2:0. A Type I with reserved bits set is revision 0 under
    /// `Ycbcr420FromRevision2`.
    #[test]
    fn displayid_block_revision_is_bits_2_0() {
        /// Type VII byte 1 bit 3, DSC pass-through (DisplayID 2.1a Table 4-17).
        const DSC_PASS_THROUGH: u8 = 0x08;
        let type_vii = detailed_20(148_499, PREFERRED);
        let vii = |byte_1| {
            edid_with_extensions(&[displayid_extension(
                DISPLAYID_2_0,
                &[(TAG_VII, byte_1, &type_vii)],
            )])
        };
        let vii_source = [section_timing(1, DisplayIdTiming::TypeVII, 0)];
        let default = DecodeOptions::new();
        for byte_1 in [1, 1 | DSC_PASS_THROUGH] {
            assert_preferred_with(&vii(byte_1), default, &vii_source, 0);
            assert_eq!(
                y420_modes(&vii(byte_1), default),
                (0, 0),
                "byte 1 {byte_1:#04x}"
            );
        }
        assert_preferred_with(&vii(2 | DSC_PASS_THROUGH), default, &[], 0);
        assert_eq!(y420_modes(&vii(2 | DSC_PASS_THROUGH), default), (1, 1));

        let type_i = detailed_20(14_849, PREFERRED);
        let i = |byte_1| {
            edid_with_extensions(&[displayid_extension(
                DISPLAYID_1_3,
                &[(TAG_I, byte_1, &type_i)],
            )])
        };
        let as_420 = DecodeOptions::new()
            .with_displayid_type_i_bit_7(DisplayIdTypeIBit7::Ycbcr420FromRevision2);
        for byte_1 in [0x08, 0x40] {
            assert_preferred_with(
                &i(byte_1),
                as_420,
                &[section_timing(1, DisplayIdTiming::TypeI, 0)],
                0,
            );
            assert_eq!(
                y420_modes(&i(byte_1), as_420),
                (0, 0),
                "byte 1 {byte_1:#04x}"
            );
        }
    }

    /// Concatenation of equal-sized descriptors, without `alloc`.
    trait Concat20<const N: usize> {
        fn concat_20(self) -> [u8; N];
    }

    impl Concat20<40> for [[u8; 20]; 2] {
        fn concat_20(self) -> [u8; 40] {
            let mut out = [0u8; 40];
            for (chunk, d) in out.chunks_exact_mut(20).zip(self) {
                chunk.copy_from_slice(&d);
            }
            out
        }
    }

    impl Concat20<60> for [[u8; 20]; 3] {
        fn concat_20(self) -> [u8; 60] {
            let mut out = [0u8; 60];
            for (chunk, d) in out.chunks_exact_mut(20).zip(self) {
                chunk.copy_from_slice(&d);
            }
            out
        }
    }

    /// An EDID with a CTA-861 extension in block 1, its Video Data Block declaring VICs 16
    /// and 4, and a DisplayID 2 extension in block 2 holding a CTA DisplayID block whose
    /// data block collection is `collection`.
    fn edid_with_a_displayid_cta_block(collection: &[u8]) -> [u8; 384] {
        let mut bytes = [0u8; 384];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = 2;
        bytes[128..135].copy_from_slice(&[0x02, 0x03, 7, 0, (2 << 5) | 2, 16, 4]);
        let section = &mut bytes[256..384];
        section[..5].copy_from_slice(&[0x70, 0x20, 3 + collection.len() as u8, 0, 0]);
        section[5..8].copy_from_slice(&[0x81, 0x00, collection.len() as u8]);
        section[8..8 + collection.len()].copy_from_slice(collection);
        let end = 8 + collection.len();
        let sum = section[1..end].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        section[end] = 0u8.wrapping_sub(sum);
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    /// Runs in every build: the CTA-861 extensions' VICs are numbered first, then the
    /// DisplayID CTA blocks', as Linux DRM lists them, though here the DisplayID extension
    /// comes first and whichever order the handlers run in; the modes still come in block
    /// order. Block 1 is DisplayID with a CTA block holding VICs 1 and 5 and a YCbCr 4:2:0
    /// Video Data Block with VIC 96; block 2 is CTA-861 with VICs 16 and 4 and a 4:2:0 Video
    /// Data Block with VIC 97 (the 4:2:0 blocks decoded with `alloc` only).
    #[test]
    fn cta_extension_vics_are_numbered_first_whatever_the_order() {
        let mut bytes = [0u8; 384];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = 2;
        let collection = [(2 << 5) | 2, 1, 5, (7 << 5) | 2, 0x0E, 96];
        let section = &mut bytes[128..256];
        section[..5].copy_from_slice(&[0x70, 0x20, 3 + collection.len() as u8, 0, 0]);
        section[5..8].copy_from_slice(&[0x81, 0x00, collection.len() as u8]);
        section[8..14].copy_from_slice(&collection);
        let sum = section[1..14].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        section[14] = 0u8.wrapping_sub(sum);
        let cta = [
            0x02,
            0x03,
            10,
            0,
            (2 << 5) | 2,
            16,
            4,
            (7 << 5) | 2,
            0x0E,
            97,
        ];
        bytes[256..266].copy_from_slice(&cta);
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        #[cfg(any(feature = "alloc", feature = "std"))]
        let y420 = |block, index, vic| {
            Some(ModeSource::Y420Vdb {
                block,
                index,
                vic: Vic::new(vic),
            })
        };
        #[cfg(any(feature = "alloc", feature = "std"))]
        let expected = [
            svd(1, 2, 1),
            svd(1, 3, 5),
            y420(1, 1, 96),
            svd(2, 0, 16),
            svd(2, 1, 4),
            y420(2, 0, 97),
        ];
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        let expected = [svd(1, 2, 1), svd(1, 3, 5), svd(2, 0, 16), svd(2, 1, 4)];

        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let reversed: &[&dyn crate::model::extension::StaticExtensionHandler] =
            &[crate::DISPLAYID_HANDLER, crate::CEA861_HANDLER];
        for handlers in [STANDARD_HANDLERS, reversed] {
            let caps = capabilities_from_edid_static::<16, _>(&parsed, handlers);
            assert!(caps.iter_modes().map(|m| m.source).eq(expected));
        }

        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            use crate::model::extension::{ExtensionHandler, ExtensionMetadata};
            use crate::model::prelude::{Box, String, Vec};
            let mut reversed = ExtensionLibrary::new();
            reversed.add_base_handler(base::BaseBlockHandler);
            for (tag, handler) in [
                (
                    0x70,
                    Box::new(DisplayIdHandler) as Box<dyn ExtensionHandler>,
                ),
                (0x02, Box::new(Cea861Handler)),
            ] {
                reversed.register(ExtensionMetadata {
                    tag,
                    display_name: String::new(),
                    handler: Some(handler),
                });
            }
            for library in [ExtensionLibrary::with_standard_handlers(), reversed] {
                let caps = capabilities_from_edid(&parsed, &library);
                let sources: Vec<_> = caps.supported_modes().iter().map(|m| m.source).collect();
                assert_eq!(sources, expected);
                let cea = caps
                    .get_extension_data::<crate::capabilities::cea861::Cea861Capabilities>(0x02)
                    .unwrap();
                let vics: Vec<_> = cea.vics.iter().map(|&(vic, _)| vic).collect();
                assert_eq!(vics, [16, 4, 1, 5]);
                assert_eq!(cea.y420_vics, [97, 96]);
            }
        }
    }

    /// Runs in every build: the VICs of CTA blocks in two DisplayID extensions are numbered
    /// on from one to the next: CTA-861 (VIC 16), then DisplayID with VIC 1, then DisplayID
    /// with VIC 5.
    #[test]
    fn displayid_cta_vics_are_numbered_on_across_displayid_extensions() {
        let mut bytes = [0u8; 512];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = 3;
        bytes[128..134].copy_from_slice(&[0x02, 0x03, 6, 0, (2 << 5) | 1, 16]);
        for (start, vic) in [(256, 1), (384, 5)] {
            let section = &mut bytes[start..start + 128];
            section[..10].copy_from_slice(&[0x70, 0x20, 5, 0, 0, 0x81, 0x00, 2, (2 << 5) | 1, vic]);
            let sum = section[1..10].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            section[10] = 0u8.wrapping_sub(sum);
        }
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        let expected = [svd(1, 0, 16), svd(2, 1, 1), svd(3, 2, 5)];

        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let caps = capabilities_from_edid_static::<16, _>(&parsed, STANDARD_HANDLERS);
        assert!(caps.iter_modes().map(|m| m.source).eq(expected));
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let caps = capabilities_from_edid(&parsed, &ExtensionLibrary::with_standard_handlers());
            assert!(caps.supported_modes().iter().map(|m| m.source).eq(expected));
            let cea = caps
                .get_extension_data::<crate::capabilities::cea861::Cea861Capabilities>(0x02)
                .unwrap();
            assert!(cea.vics.iter().map(|&(vic, _)| vic).eq([16, 1, 5]));
        }
    }

    /// Runs in every build: extension modes come in block order in both pipelines when tags
    /// interleave, though the alloc builds run each handler once over all its blocks: a CTA
    /// extension (VIC 16), a DisplayID extension whose CTA block holds VIC 4, and a second CTA
    /// extension (VIC 2). The CTA handler's run had listed blocks 1 and 3 before block 2.
    #[test]
    fn extension_modes_come_in_block_order_when_tags_interleave() {
        let bytes = edid_with_interleaved_tags();

        let place = |m: &VideoMode| match m.source {
            Some(ModeSource::Svd { block, vic, .. }) => Some((block, vic.get())),
            _ => None,
        };
        let expected = [Some((1, 16)), Some((2, 4)), Some((3, 2))];
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<16, _>(&parsed, STANDARD_HANDLERS);
        assert!(caps.iter_modes().map(place).eq(expected));
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let parsed = parse_edid(&bytes, &library).unwrap();
            let caps = capabilities_from_edid(&parsed, &library);
            assert!(caps.supported_modes().iter().map(place).eq(expected));
        }
    }

    /// A CTA-861 extension (block 1, VIC 16), a DisplayID extension whose CTA block holds
    /// VIC 4 (block 2), and a second CTA-861 extension (block 3, VIC 2): tags that interleave.
    fn edid_with_interleaved_tags() -> [u8; 512] {
        let mut bytes = [0u8; 512];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = 3;
        bytes[128..134].copy_from_slice(&[0x02, 0x03, 6, 0, (2 << 5) | 1, 16]);
        let collection = [(2 << 5) | 1, 4];
        let section = &mut bytes[256..384];
        section[..5].copy_from_slice(&[0x70, 0x20, 3 + collection.len() as u8, 0, 0]);
        section[5..8].copy_from_slice(&[0x81, 0x00, collection.len() as u8]);
        section[8..10].copy_from_slice(&collection);
        let sum = section[1..10].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        section[10] = 0u8.wrapping_sub(sum);
        bytes[384..390].copy_from_slice(&[0x02, 0x03, 6, 0, (2 << 5) | 1, 2]);
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    /// Each SVD's block and VIC.
    fn svd_place(m: &VideoMode) -> Option<(u8, u8)> {
        match m.source {
            Some(ModeSource::Svd { block, vic, .. }) => Some((block, vic.get() as u8)),
            _ => None,
        }
    }

    /// Runs in every build: a full static list keeps the first `N` declarations in address
    /// order and drops the rest, whichever order the handlers run in (with `alloc` they run
    /// by tag, so block 3's VIC arrives before block 2's) and whichever block a mode comes
    /// from.
    #[test]
    fn a_full_static_list_drops_the_last_in_address_order() {
        use crate::capabilities::{cea861::CEA861_HANDLER, displayid::DISPLAYID_HANDLER};
        let bytes = edid_with_interleaved_tags();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        for handlers in [
            &[CEA861_HANDLER, DISPLAYID_HANDLER][..],
            &[DISPLAYID_HANDLER, CEA861_HANDLER][..],
        ] {
            let one = capabilities_from_edid_static::<1, _>(&parsed, handlers);
            assert!(one.iter_modes().map(svd_place).eq([Some((1, 16))]));
            assert_eq!(one.modes_dropped(), 2);
            let two = capabilities_from_edid_static::<2, _>(&parsed, handlers);
            assert!(
                two.iter_modes()
                    .map(svd_place)
                    .eq([Some((1, 16)), Some((2, 4))])
            );
            assert_eq!(two.modes_dropped(), 1);
            let none = capabilities_from_edid_static::<0, _>(&parsed, handlers);
            assert_eq!((none.num_modes, none.modes_dropped()), (0, 3));
        }
    }

    /// Runs in every build: the static pipeline keeps the caller's order, address order
    /// inside its ties, records its kind, and keeps the first `N` by it; an order that is not
    /// consistent gives some list without a panic.
    #[test]
    fn the_static_pipeline_keeps_the_callers_order() {
        use crate::{OrderKind, PolicyName};
        use core::cmp::Ordering;
        let bytes = edid_with_interleaved_tags();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let options = DecodeOptions::new();

        // Lowest VIC first, against address order: a caller's order with a name.
        struct ByVic;
        impl ModeOrder for ByVic {
            fn cmp(&self, a: &VideoMode, b: &VideoMode) -> Ordering {
                svd_place(a).map(|p| p.1).cmp(&svd_place(b).map(|p| p.1))
            }
            fn kind(&self) -> OrderKind {
                OrderKind::Custom(Some(PolicyName::new("by-vic")))
            }
        }
        let caps = capabilities_from_edid_static_with_options::<4, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &ByVic,
        );
        let by_vic = [Some((3, 2)), Some((2, 4)), Some((1, 16))];
        assert!(caps.iter_modes().map(svd_place).eq(by_vic));
        assert_eq!(caps.modes_order(), ByVic.kind());
        let short = capabilities_from_edid_static_with_options::<2, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &ByVic,
        );
        assert!(
            short
                .iter_modes()
                .map(svd_place)
                .eq(by_vic[..2].iter().copied())
        );
        assert_eq!(short.modes_dropped(), 1);

        // Every pair equal: address order, as `ListOrder` gives it, under the closure's kind.
        let expected = [Some((1, 16)), Some((2, 4)), Some((3, 2))];
        let tie = |_: &VideoMode, _: &VideoMode| Ordering::Equal;
        let caps = capabilities_from_edid_static_with_options::<4, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &tie,
        );
        assert!(caps.iter_modes().map(svd_place).eq(expected));
        assert_eq!(caps.modes_order(), OrderKind::Custom(None));
        assert_eq!(
            capabilities_from_edid_static::<4, _>(&parsed, STANDARD_HANDLERS).modes_order(),
            OrderKind::List
        );

        // Not a consistent order: no panic, every declaration kept or counted.
        let never_equal = |_: &VideoMode, _: &VideoMode| Ordering::Less;
        for_two_sizes(&parsed, &never_equal);
        let by_parity = |a: &VideoMode, b: &VideoMode| (a.width % 3).cmp(&(b.width % 2));
        for_two_sizes(&parsed, &by_parity);
    }

    /// A mode added after an ordered parse goes where the list's order ranks it; one given
    /// with another order is refused, and the list is unchanged.
    #[test]
    fn a_mode_added_after_the_parse_keeps_the_lists_order() {
        use crate::{DetailOrder, EEdidOrder, OrderKind, OrderMismatch};
        let bytes = edid_with_interleaved_tags();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let widest_first = |a: &VideoMode, b: &VideoMode| b.width.cmp(&a.width);
        let mut caps = capabilities_from_edid_static_with_options::<8, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            DecodeOptions::new(),
            &widest_first,
        );
        let before: [Option<VideoMode>; 8] = caps.supported_modes.clone();
        let wide = VideoMode::new(9999, 1080, 60u32, false);

        // Another order is refused, whether it is a preset or a sink's.
        let mismatch = OrderMismatch {
            kept: OrderKind::Custom(None),
            given: OrderKind::List,
        };
        assert_eq!(caps.insert_mode(wide.clone(), &ListOrder), Err(mismatch));
        assert_eq!(
            caps.sink(&EEdidOrder).err().map(|m| m.given),
            Some(OrderKind::EEdid)
        );
        assert_eq!(caps.supported_modes, before);

        // The list's own order puts the widest mode first.
        caps.insert_mode(wide.clone(), &widest_first).unwrap();
        assert_eq!(caps.supported_modes[0].as_ref(), Some(&wide));
        assert_eq!(caps.modes_order(), OrderKind::Custom(None));

        // An empty list takes the order it is first given.
        let mut empty = StaticDisplayCapabilities::<2>::default();
        empty.insert_mode(wide.clone(), &DetailOrder).unwrap();
        assert_eq!(empty.modes_order(), OrderKind::Detail);
        let mut sink = empty.sink(&DetailOrder).unwrap();
        sink.push_mode(wide);
        assert_eq!(empty.num_modes, 2);
    }

    /// `set_modes` takes the caller's list in the order given, records the kind the caller
    /// states and counts only that list's overflow.
    #[test]
    fn set_modes_takes_the_callers_list() {
        use crate::{OrderKind, PolicyName};
        let kind = OrderKind::Custom(Some(PolicyName::new("panel")));
        let modes = [
            VideoMode::new(640, 480, 60u32, false),
            VideoMode::new(1920, 1080, 60u32, false),
            VideoMode::new(800, 600, 60u32, false),
        ];
        let mut caps = StaticDisplayCapabilities::<2>::default();
        for mode in &modes {
            caps.insert_mode(mode.clone(), &ListOrder).unwrap();
        }
        assert_eq!(caps.modes_dropped(), 1);

        caps.set_modes(modes[1..].iter().cloned(), kind);
        assert!(caps.iter_modes().eq(modes[1..].iter()));
        assert_eq!((caps.modes_dropped(), caps.modes_order()), (0, kind));
        caps.set_modes(modes.iter().rev().cloned(), kind);
        assert!(caps.iter_modes().eq(modes.iter().rev().take(2)));
        assert_eq!(caps.modes_dropped(), 1);
        assert!(caps.supported_modes.iter().all(Option::is_some));
    }

    fn for_two_sizes<T: EdidSource>(parsed: &T, order: &dyn ModeOrder) {
        let options = DecodeOptions::new();
        let full = capabilities_from_edid_static_with_options::<4, _, _>(
            parsed,
            STANDARD_HANDLERS,
            options,
            order,
        );
        assert_eq!((full.num_modes, full.modes_dropped()), (3, 0));
        let short = capabilities_from_edid_static_with_options::<2, _, _>(
            parsed,
            STANDARD_HANDLERS,
            options,
            order,
        );
        assert_eq!((short.num_modes, short.modes_dropped()), (2, 1));
    }

    /// Runs in every build: the base block's modes come in byte order, in both pipelines:
    /// the established timings, the standard timings, then the descriptors by slot
    /// (Established Timings III, a DTD, CVT and standard timing descriptors). Every mode
    /// differs, so the modes alone tell the order.
    #[test]
    fn base_block_modes_come_in_byte_order_in_every_pipeline() {
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        (bytes[0x12], bytes[0x13]) = (1, 4);
        bytes[0x23] = 0x20; // 640×480 @ 60 Hz
        bytes[0x26..0x36].fill(0x01);
        bytes[0x26..0x28].copy_from_slice(&[129, 0x80]); // 1280×1024 @ 60 Hz
        // Slot 0: Established Timings III, 1024×768 @ 85 Hz.
        bytes[0x36..0x3D].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00, 0x0A, 0x02]);
        // Slot 1: a DTD, 1920×1080 @ 60 Hz.
        bytes[0x48..0x5A].copy_from_slice(&[
            0x02, 0x3A, 0x80, 0x18, 0x71, 0x38, 0x2D, 0x40, 0x58, 0x2C, 0x45, 0x00, 0x0F, 0x28,
            0x21, 0x00, 0x00, 0x1E,
        ]);
        // Slot 2: a CVT 3-byte code, 1280×720 @ 50 Hz.
        bytes[0x5A..0x63].copy_from_slice(&[0x00, 0x00, 0x00, 0xF8, 0x00, 0x01, 0x67, 0x14, 0x10]);
        // Slot 3: a standard timing descriptor, 1600×1200 @ 60 Hz, the other codes unused.
        bytes[0x6C..0x71].copy_from_slice(&[0x00, 0x00, 0x00, 0xFA, 0x00]);
        bytes[0x71..0x7D].fill(0x01);
        bytes[0x71..0x73].copy_from_slice(&[169, 0x40]);
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();

        let kind = |m: &VideoMode| match m.source {
            Some(ModeSource::Established { .. }) => "established",
            Some(ModeSource::Standard { place: None, .. }) => "standard",
            Some(ModeSource::Dtd { .. }) => "dtd",
            Some(ModeSource::EstablishedIii { .. }) => "established III",
            Some(ModeSource::Cvt3Byte { .. }) => "cvt",
            Some(ModeSource::Standard { place: Some(_), .. }) => "standard descriptor",
            _ => "other",
        };
        let expected = [
            "established",
            "standard",
            "established III",
            "dtd",
            "cvt",
            "standard descriptor",
        ];
        let caps = capabilities_from_edid_static::<16, _>(&parsed, STANDARD_HANDLERS);
        assert!(caps.iter_modes().map(kind).eq(expected));
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let caps = capabilities_from_edid(&parsed, &ExtensionLibrary::with_standard_handlers());
            assert!(caps.supported_modes().iter().map(kind).eq(expected));
        }
    }

    /// Runs in every build: the static pipeline numbers the VICs of a DisplayID CTA block on
    /// from the CTA-861 extension's, and sources them by the DisplayID extension's block.
    #[test]
    fn displayid_cta_block_vics_are_numbered_on_in_every_build() {
        // A Video Data Block with VICs 1 and 5.
        let bytes = edid_with_a_displayid_cta_block(&[(2 << 5) | 2, 1, 5]);
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let caps = capabilities_from_edid_static::<16, _>(&parsed, STANDARD_HANDLERS);
        let expected = [svd(1, 0, 16), svd(1, 1, 4), svd(2, 2, 1), svd(2, 3, 5)];
        assert!(caps.iter_modes().map(|m| m.source).eq(expected));
    }

    /// A DisplayID CTA block's (`0x81`) declarations are sourced by the DisplayID extension's
    /// block, and its VICs numbered after the CTA-861 extension's in `vics`, the same in
    /// both pipelines.
    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn displayid_cta_block_declarations_are_sourced_in_both_pipelines() {
        use crate::model::capabilities::{DisplayIdContainer, DisplayIdTiming, DmtId, TimingCode};
        // The CTA DisplayID block: a Video Data Block with VICs 1 and 5, and a T8VTDB with
        // DMT 23h.
        let collection = [(2 << 5) | 2, 1, 5, (7 << 5) | 3, 0x23, 0x00, 0x23];
        let bytes = edid_with_a_displayid_cta_block(&collection);
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();

        let expected = [
            svd(1, 0, 16),
            svd(1, 1, 4),
            svd(2, 2, 1),
            svd(2, 3, 5),
            Some(ModeSource::DisplayId {
                block: 2,
                container: DisplayIdContainer::CtaDataBlock,
                timing: DisplayIdTiming::TypeVIII,
                index: 0,
                code: Some(TimingCode::Dmt(DmtId::new(0x23))),
            }),
        ];

        let alloc = capabilities_from_edid(&parsed, &ExtensionLibrary::with_standard_handlers());
        let sources: Vec<_> = alloc.supported_modes().iter().map(|m| m.source).collect();
        assert_eq!(sources, expected);
        let cea = alloc
            .get_extension_data::<crate::capabilities::cea861::Cea861Capabilities>(0x02)
            .unwrap();
        let vics: Vec<_> = cea.vics.iter().map(|&(vic, _)| vic).collect();
        assert_eq!(vics, [16, 4, 1, 5]);

        let stat = capabilities_from_edid_static::<16, _>(&parsed, STANDARD_HANDLERS);
        let sources: Vec<_> = stat.iter_modes().map(|m| m.source).collect();
        assert_eq!(sources, expected);
    }

    /// Runs in every build: `capabilities_from_edid` reports the preferred timing too, in
    /// bare `no_std` decoded on its own, with the caller's options.
    #[test]
    fn test_capabilities_from_edid_sets_the_preferred_timing_in_every_build() {
        use crate::model::options::{DtdBorderPolicy, DtdBorderReading};

        let bytes = edid_with_repeated_preferred_dtd();
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        #[cfg(any(feature = "alloc", feature = "std"))]
        let library = ExtensionLibrary::with_standard_handlers();
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        let library = ExtensionLibrary::new();

        let caps = capabilities_from_edid(&parsed, &library);
        let preferred = caps.preferred_timing.as_ref().unwrap();
        assert_eq!((preferred.width, preferred.h_border), (1920, 2));
        assert_eq!(
            preferred.source,
            Some(ModeSource::Dtd {
                block: 0,
                area: DtdArea::Descriptors,
                index: 0
            })
        );
        let from_static = capabilities_from_edid_static::<8, _>(&parsed, &[]).preferred_timing;
        assert_eq!(caps.preferred_timing, from_static);

        let options = DecodeOptions::new()
            .with_dtd_border_policy(DtdBorderPolicy::Fixed(DtdBorderReading::Edid14));
        let caps =
            capabilities_from_edid_with_options(&parsed, &library, options, &crate::ListOrder);
        let reading = caps.preferred_timing.and_then(|m| m.dtd_border_reading);
        assert_eq!(reading, Some(DtdBorderReading::Edid14));
    }

    /// Runs in every build: the shape warning comes after the DTDs' warnings.
    #[test]
    fn test_static_pipeline_reports_an_image_size_of_the_wrong_shape() {
        let mut bytes = base_with_timing_in(4, 0, Some(0));
        bytes[0x36 + 12..0x36 + 15].copy_from_slice(&[0x0F, 0x90, 0x21]); // 527 × 400 mm
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);

        assert_eq!(
            caps.warnings(),
            [
                EdidWarning::InvalidManufacturerId,
                EdidWarning::PreferredImageSizeShapeMismatch {
                    width_mm: 527,
                    height_mm: 400,
                    expected_width_mm: 527,
                    expected_height_mm: 296,
                },
            ]
        );
    }

    #[test]
    fn test_warns_when_the_preferred_timing_is_not_in_slot_0() {
        let (found, n) = preferred_timing_warnings(&base_with_timing_in(4, 0, Some(1)));
        assert_eq!(n, 1);
        let expected = EdidWarning::PreferredTimingNotInFirstSlot {
            timing_slot: Some(1),
        };
        assert_eq!(found[0], Some(expected));

        let (found, n) = preferred_timing_warnings(&base_with_timing_in(4, 0, None));
        assert_eq!(n, 1);
        let expected = EdidWarning::PreferredTimingNotInFirstSlot { timing_slot: None };
        assert_eq!(found[0], Some(expected));
    }

    #[test]
    fn test_warns_for_edid_1_3_without_the_preferred_timing_bit() {
        let (found, n) = preferred_timing_warnings(&base_with_timing_in(3, 0, Some(0)));
        assert_eq!(
            (found[0], n),
            (Some(EdidWarning::PreferredTimingBitClear), 1)
        );
        // Only once, not also for the slot: without the bit there is no preferred timing.
        let (_, n) = preferred_timing_warnings(&base_with_timing_in(3, 0, Some(1)));
        assert_eq!(n, 1);
    }

    #[test]
    fn test_no_preferred_timing_warning_where_none_is_due() {
        for (revision, features) in [(4, 0x00), (4, 0x02), (3, 0x02), (2, 0x00)] {
            let (_, n) =
                preferred_timing_warnings(&base_with_timing_in(revision, features, Some(0)));
            assert_eq!(n, 0, "1.{revision} {features:#x}");
        }
    }

    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn test_preferred_timing_warnings_reach_display_capabilities() {
        let bytes = base_with_timing_in(4, 0, Some(2));
        let library = ExtensionLibrary::with_standard_handlers();
        let caps = capabilities_from_edid(&parse_edid(&bytes, &library).unwrap(), &library);
        let expected = EdidWarning::PreferredTimingNotInFirstSlot {
            timing_slot: Some(2),
        };
        let found: Vec<_> = caps
            .iter_warnings()
            .filter_map(|w| w.downcast_ref::<EdidWarning>().copied())
            .filter(|w| *w == expected)
            .collect();
        assert_eq!(found, [expected]);
        assert_eq!(caps.preferred_timing.map(|m| m.width), Some(1920));
    }

    /// Runs in every build, bare `no_std` included, where the base block's modes go
    /// through `StaticDisplayCapabilities`' own sink rather than `BaseBlockHandler`.
    #[test]
    fn test_static_pipeline_keeps_a_base_dtd_beside_its_standard_timing() {
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x
        bytes[0x26..0x28].copy_from_slice(&[209, 0xC0]); // standard timing 1920×1080 @ 60 Hz
        bytes[0x36..0x48].copy_from_slice(&[
            0x02, 0x3A, 0x80, 0x18, 0x71, 0x38, 0x2D, 0x40, 88, 44, 0x45, 0x00, 0, 0, 0, 0, 0, 0x1E,
        ]); // the same mode as a DTD, 148.5 MHz
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);

        let mut entries = caps
            .iter_modes()
            .filter(|m| m.width == 1920 && m.height == 1080);
        let standard = entries.next().unwrap();
        assert!(matches!(standard.source, Some(ModeSource::Standard { .. })));
        let entry = entries.next().unwrap();
        assert!(entries.next().is_none());
        assert_eq!(entry.pixel_clock_khz, Some(148_500));
        assert_eq!(
            entry.source,
            Some(ModeSource::Dtd {
                block: 0,
                area: DtdArea::Descriptors,
                index: 0
            })
        );
    }

    /// Runs in every build: the static output groups its modes by the caller's rule. QEMU's
    /// native mode is one DisplayID Type I declaration, so it is a group of one, represented
    /// by that declaration. On the LG TV the groups keep the grouping rule (every two
    /// members match, every stored mode in one group), and a
    /// list too short for every declaration groups those it holds.
    #[test]
    fn the_static_output_groups_its_modes_in_every_build() {
        use crate::{DetailOrder, DisplayIdContainer, DisplayIdTiming, ExactTiming, ModeMatchExt};
        let qemu = include_bytes!("../../testdata/valid/qemu_monitor_rht_7680x4320.bin");
        let parsed = parse_edid(qemu, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<64, _>(&parsed, STANDARD_HANDLERS);
        let groups = caps.mode_groups(&ExactTiming);
        assert_eq!((groups.grouped(), groups.ungrouped()), (caps.num_modes, 0));
        let mut native = groups
            .iter()
            .filter(|g| (g.leader().width, g.leader().height) == (7680, 4320));
        let group = native.next().unwrap();
        assert!(native.next().is_none());
        assert_eq!(group.len(), 1);
        assert_eq!(
            group.representative(&DetailOrder).source,
            Some(ModeSource::DisplayId {
                block: 2,
                container: DisplayIdContainer::Section,
                timing: DisplayIdTiming::TypeI,
                index: 0,
                code: None,
            })
        );

        let lg = include_bytes!("../../testdata/edge/lg_tv_sscr2_gsm.bin");
        let parsed = parse_edid(lg, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<64, _>(&parsed, STANDARD_HANDLERS);
        assert_eq!(caps.modes_dropped(), 0);
        let groups = caps.mode_groups(&ExactTiming);
        assert!(groups.len() < caps.num_modes, "some mode declared twice");
        let mut members = 0;
        for group in &groups {
            assert!(
                group
                    .members()
                    .all(|a| group.members().all(|b| ExactTiming.same(a, b)))
            );
            members += group.len();
        }
        assert_eq!(members, caps.num_modes);
        let short = capabilities_from_edid_static::<8, _>(&parsed, STANDARD_HANDLERS);
        let groups = short.mode_groups(&ExactTiming);
        assert_eq!((groups.grouped(), groups.ungrouped()), (8, 0));
        assert!(short.modes_dropped() > 0);
    }

    /// Runs in every build: the base block's timing bit sets are recorded as read, the bits
    /// that declare no mode included, by both pipelines, whatever the options decode into
    /// modes.
    #[test]
    fn the_base_blocks_timing_bits_are_recorded_as_read_in_every_pipeline() {
        use crate::model::capabilities::{
            BaseTimingBits, CvtRates, EstablishedIiiTimings, EstablishedTimings,
        };
        use crate::model::options::EstablishedIiiVersion;
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12..0x14].copy_from_slice(&[1, 3]); // EDID 1.3
        bytes[0x23..0x26].copy_from_slice(&[0x20, 0x00, 0x01]); // 640×480 @ 60, a manufacturer bit
        // Slot 2: Established Timings III (F7h, revision 0Ah), bytes 6–11, a reserved bit set.
        let et3 = [0x00, 0x40, 0x00, 0x00, 0x00, 0x01];
        bytes[0x5A..0x5A + 6].copy_from_slice(&[0, 0, 0, 0xF7, 0, 0x0A]);
        bytes[0x5A + 6..0x5A + 12].copy_from_slice(&et3);
        // Slot 3: CVT 3 Byte Codes (F8h, version 01h): code 0 1080 lines at 16:9 with 60 Hz
        // preferred and 60 Hz and 60 Hz RB supported, codes 1–3 unused (`00 00 00`).
        bytes[0x6C..0x6C + 6].copy_from_slice(&[0, 0, 0, 0xF8, 0, 0x01]);
        bytes[0x6C + 6..0x6C + 9].copy_from_slice(&[0x1B, 0x24, 0x29]);
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);

        let mut expected = BaseTimingBits::new(EstablishedTimings::from_bytes([0x20, 0x00, 0x01]));
        expected.established_iii[2] = Some(EstablishedIiiTimings::from_bytes(et3));
        expected.cvt[3][0] = Some(CvtRates::from_byte(0x29));
        assert!(
            expected
                .established
                .contains(EstablishedTimings::MANUFACTURER_0)
        );
        assert_eq!(expected.cvt[3][0].unwrap().preferred_rate_hz(), 60);

        // EDID 1.3 with Established Timings III read from 1.4 only: its bits decode into no
        // mode, and the record keeps them.
        let options =
            DecodeOptions::new().with_established_iii_version(EstablishedIiiVersion::FromEdid14);
        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static_with_options::<16, _, _>(
            &parsed,
            &[],
            options,
            &ListOrder,
        );
        assert_eq!(caps.timing_bits, Some(expected));
        assert!(
            !caps
                .iter_modes()
                .any(|m| matches!(m.source, Some(ModeSource::EstablishedIii { .. })))
        );
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let parsed = parse_edid(&bytes, &library).unwrap();
            let caps =
                capabilities_from_edid_with_options(&parsed, &library, options, &crate::ListOrder);
            assert_eq!(caps.timing_bits, Some(expected));
        }
    }

    /// A display descriptor before the base block's first timing does not shift its
    /// index: `Dtd { index }` counts timing descriptors, as edid-decode numbers them.
    #[test]
    fn test_dtd_index_counts_timing_descriptors_only() {
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1; // EDID 1.x
        bytes[0x36..0x3D].copy_from_slice(&[0, 0, 0, 0xFC, 0, b'P', b'A']); // monitor name
        bytes[0x3D] = b'\n';
        bytes[0x48..0x5A].copy_from_slice(&[
            0x02, 0x3A, 0x80, 0x18, 0x71, 0x38, 0x2D, 0x40, 88, 44, 0x45, 0x00, 0, 0, 0, 0, 0, 0x1E,
        ]); // 1920×1080 @ 60 Hz in slot 1
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let first_dtd = Some(ModeSource::Dtd {
            block: 0,
            area: DtdArea::Descriptors,
            index: 0,
        });

        let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, &[]);
        let mut dtds = caps.iter_modes().filter(|m| m.width == 1920);
        assert_eq!(dtds.next().unwrap().source, first_dtd);
        assert!(dtds.next().is_none());

        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let caps = capabilities_from_edid(&parse_edid(&bytes, &library).unwrap(), &library);
            let sources: Vec<_> = caps
                .supported_modes()
                .iter()
                .filter(|m| m.width == 1920)
                .map(|m| m.source)
                .collect();
            assert_eq!(sources, [first_dtd]);
        }
    }

    /// `BaseBlockHandler` sets the preferred timing every time: a base handler registered
    /// after it can correct it (a quirk fix), one registered before it is overwritten.
    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn test_a_later_base_handler_can_correct_the_preferred_timing() {
        use crate::model::extension::ExtensionHandler;
        #[derive(Debug)]
        struct Quirk;
        impl ExtensionHandler for Quirk {
            fn process(
                &self,
                _: &[&[u8; 128]],
                caps: &mut DisplayCapabilities,
                _: &mut Vec<ParseWarning>,
            ) {
                caps.preferred_timing = Some(VideoMode::new(640, 480, 60u32, false));
            }
        }
        let bytes = edid_with_repeated_preferred_dtd();
        let width = |library: &ExtensionLibrary| {
            let parsed = parse_edid(&bytes, library).unwrap();
            capabilities_from_edid(&parsed, library)
                .preferred_timing
                .map(|m| m.width)
        };

        let mut after = ExtensionLibrary::with_standard_handlers();
        after.add_base_handler(Quirk);
        assert_eq!(width(&after), Some(640));

        let mut before = ExtensionLibrary::new();
        before.add_base_handler(Quirk);
        before.add_base_handler(base::BaseBlockHandler);
        assert_eq!(width(&before), Some(1920));
    }

    /// PinReady's DMD panel: 1280×800 in the base block, 1280×720 in the CTA block. Only
    /// the base block's timing is the preferred timing, and no extension DTD stands in for
    /// a missing one.
    #[cfg(any(feature = "alloc", feature = "std"))]
    #[test]
    fn test_preferred_timing_comes_from_the_base_block_only() {
        let mut bytes = [0u8; 256];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12..0x14].copy_from_slice(&[1, 3]);
        bytes[0x18] = 0x0A; // preferred-timing bit set
        bytes[0x36..0x48].copy_from_slice(&bordered_dtd(7100, (1280, 160), (800, 23), 48, 32));
        bytes[0x36 + 15] = 0;
        bytes[126] = 1;
        bytes[128..132].copy_from_slice(&[0x02, 0x03, 4, 0]); // DTDs from byte 4
        bytes[132..150].copy_from_slice(&bordered_dtd(7425, (1280, 370), (720, 30), 110, 40));
        bytes[132 + 15] = 0;
        let checksum = |bytes: &mut [u8; 256]| {
            for block in bytes.chunks_exact_mut(128) {
                let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
                block[127] = 0u8.wrapping_sub(sum);
            }
        };
        checksum(&mut bytes);
        let library = ExtensionLibrary::with_standard_handlers();
        let decode =
            |bytes: &[u8]| capabilities_from_edid(&parse_edid(bytes, &library).unwrap(), &library);

        let preferred = decode(&bytes).preferred_timing.unwrap();
        assert_eq!((preferred.width, preferred.height), (1280, 800));

        bytes[0x36..0x48].fill(0); // no base timing: the CTA DTD does not stand in
        checksum(&mut bytes);
        let caps = decode(&bytes);
        assert_eq!(caps.preferred_timing, None);
        assert!(caps.supported_modes().iter().any(|m| m.height == 720));
    }

    // VTB-EXT is decoded in alloc builds only.
    const BORDERED_MODES: usize = if cfg!(any(feature = "alloc", feature = "std")) {
        3
    } else {
        2
    };

    fn ambiguous_warnings<const N: usize>(caps: &StaticDisplayCapabilities<N>) -> usize {
        caps.iter_warnings()
            .filter(|w| matches!(w, EdidWarning::DtdBordersAmbiguous { .. }))
            .count()
    }

    #[test]
    fn test_static_pipeline_default_options_leave_border_reading_unsettled() {
        let bytes = edid_with_bordered_dtds();
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let caps = capabilities_from_edid_static::<16, _>(&parsed, STANDARD_HANDLERS);

        let bordered: usize = caps.iter_modes().filter(|m| m.h_border == 2).count();
        assert_eq!(bordered, BORDERED_MODES);
        assert!(caps.iter_modes().all(|m| m.dtd_border_reading.is_none()));
        assert_eq!(ambiguous_warnings(&caps), BORDERED_MODES);
    }

    #[test]
    fn test_static_pipeline_options_reach_every_dtd() {
        use crate::model::options::{DtdBorderPolicy, DtdBorderReading};

        let bytes = edid_with_bordered_dtds();
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let options = DecodeOptions::new()
            .with_dtd_border_policy(DtdBorderPolicy::Fixed(DtdBorderReading::Edid14));
        let caps = capabilities_from_edid_static_with_options::<16, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &ListOrder,
        );

        // The base block, the extension's DTD and (alloc) its VTB-EXT DTB all read 1.4.
        let settled = caps
            .iter_modes()
            .filter(|m| m.h_border == 2)
            .inspect(|m| assert_eq!(m.dtd_border_reading, Some(DtdBorderReading::Edid14)))
            .count();
        assert_eq!(settled, BORDERED_MODES);
        let mode_1440 = caps.iter_modes().find(|m| m.height == 1440).unwrap();
        assert_eq!(mode_1440.h_blank, Some(160));
        assert_eq!(ambiguous_warnings(&caps), 0);
    }
}

#[cfg(test)]
mod facts_tests {
    use super::merge_tests::seal;
    use super::*;
    use crate::parser::parse_edid;

    /// A base block and one CTA-861 extension whose data block collection holds a Video
    /// Data Block (tag 2) with `svds`.
    fn edid_with_vdb(svds: &[u8]) -> [u8; 256] {
        let mut bytes = [0u8; 256];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = 1;
        let ext = &mut bytes[128..];
        let end = 5 + svds.len();
        ext[..4].copy_from_slice(&[0x02, 0x03, end as u8, 0]);
        ext[4] = 0x40 | svds.len() as u8; // tag 2: Video Data Block
        ext[5..end].copy_from_slice(svds);
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        bytes
    }

    fn lists_vic_39(svds: &[u8]) -> bool {
        let bytes = edid_with_vdb(svds);
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        edid_facts(&parsed).cta_lists_vic_39
    }

    #[test]
    fn vic_39_is_found_with_and_without_the_native_bit() {
        assert!(lists_vic_39(&[0x10, 0x27]));
        assert!(lists_vic_39(&[0xA7]));
    }

    #[test]
    fn vic_39_is_not_found_in_other_svds() {
        assert!(!lists_vic_39(&[0x14]));
        assert!(!lists_vic_39(&[0x10, 0x05]));
    }

    #[test]
    fn an_edid_without_extensions_has_no_facts() {
        let mut bytes = [0u8; 128];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        let sum = bytes[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        bytes[127] = 0u8.wrapping_sub(sum);
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        assert_eq!(edid_facts(&parsed), EdidFacts::default());
    }

    /// The VIC pre-count takes every CTA-861 extension, and nothing from a DisplayID
    /// extension's CTA block: block 1 has a Video Data Block with VICs 16 and 4 and the reserved
    /// byte 00h between them, which is an SVD too, and a YCbCr 4:2:0 Video Data Block with VICs
    /// 96 and 97; block 2 is DisplayID with a CTA block holding VIC 1; block 3 has DTD offset
    /// 0, so its collection runs to the end of the block, with VIC 2.
    #[test]
    fn the_cta_extensions_vics_are_counted() {
        let mut bytes = [0u8; 512];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = 3;
        let block_1 = [0x02, 0x03, 12, 0, 0x43, 16, 0x00, 4, 0xE3, 0x0E, 96, 97];
        bytes[128..140].copy_from_slice(&block_1);
        let did = &mut bytes[256..384];
        did[..10].copy_from_slice(&[0x70, 0x20, 5, 0, 0, 0x81, 0x00, 2, 0x41, 1]);
        let sum = did[1..10].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        did[10] = 0u8.wrapping_sub(sum);
        bytes[384..390].copy_from_slice(&[0x02, 0x03, 0, 0, 0x41, 2]);
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let facts = edid_facts(&parsed);
        assert_eq!(facts.cta_extension_svds, 4);
        let y420 = if cfg!(any(feature = "alloc", feature = "std")) {
            2
        } else {
            0
        };
        assert_eq!(facts.cta_extension_y420_vics, y420);
    }

    /// Under `SvdZeroByte::Skipped` a 00h byte takes no position, in the CTA-861
    /// extensions and in the numbering of the DisplayID CTA block's SVDs after them, and is
    /// reported without a source; in both pipelines. No other reserved byte is affected. Block 1
    /// holds two Video Data Blocks, 16 00h 80h 4 and 00h, then padding followed by bytes
    /// that would be a third; block 2 is DisplayID with a CTA block holding VIC 1; block 3
    /// is a CTA extension with VIC 2.
    #[test]
    fn a_skipped_svd_zero_byte_takes_no_position() {
        use crate::model::capabilities::{ModeSource, TimingCode, Vic};
        use crate::model::diagnostics::EdidWarning;
        use crate::model::options::{DecodeOptions, SvdZeroByte};
        let mut bytes = [0u8; 512];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[126] = 3;
        bytes[128..142].copy_from_slice(&[
            0x02, 0x03, 14, 0, // DTDs from byte 14
            0x44, 16, 0x00, 0x80, 4, // Video Data Block
            0x41, 0x00, // Video Data Block
            0x00, // padding: the collection ends here
            0x41, 0x00,
        ]);
        let did = &mut bytes[256..384];
        did[..10].copy_from_slice(&[0x70, 0x20, 5, 0, 0, 0x81, 0x00, 2, 0x41, 1]);
        let sum = did[1..10].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        did[10] = 0u8.wrapping_sub(sum);
        bytes[384..390].copy_from_slice(&[0x02, 0x03, 0, 0, 0x41, 2]);
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();

        let facts = edid_facts(&parsed);
        assert_eq!(facts.cta_extension_svds, 6);
        assert_eq!(facts.cta_extension_svd_zero_bytes, 2);

        // (VIC, index) of each SVD's mode: VICs 16, 4 and 2 in blocks 1 and 3, then 1.
        for (setting, expected) in [
            (
                SvdZeroByte::KeepsPosition,
                [(16, 0), (4, 3), (2, 5), (1, 6)],
            ),
            (SvdZeroByte::Skipped, [(16, 0), (4, 2), (2, 3), (1, 4)]),
        ] {
            let options = DecodeOptions::new().with_svd_zero_byte(setting);
            let declared = |source: Option<ModeSource>| match source {
                Some(ModeSource::Svd { index, vic, .. }) => Some((vic, index)),
                _ => None,
            };
            let expected = expected.map(|(vic, index)| (Vic::new(vic), index));
            // Each warning's code, and whether it has a source: the two 00h bytes have one
            // only when they keep their positions, the 80h byte always.
            let warned = |w: &EdidWarning| match w {
                EdidWarning::UnknownTimingCode {
                    code, mode_source, ..
                } => Some((*code, mode_source.is_some())),
                _ => None,
            };
            let zero = TimingCode::Vic(Vic::new(0));
            let kept = setting == SvdZeroByte::KeepsPosition;
            let warnings = [
                (zero, kept),
                (TimingCode::Vic(Vic::new(128)), true),
                (zero, kept),
            ];

            let caps = capabilities_from_edid_static_with_options::<16, _, _>(
                &parsed,
                STANDARD_HANDLERS,
                options,
                &display_types::ListOrder,
            );
            let found = || caps.iter_modes().filter_map(|m| declared(m.source));
            assert_eq!(found().count(), expected.len());
            assert!(expected.iter().all(|&svd| found().any(|f| f == svd)));
            assert!(caps.warnings().iter().filter_map(warned).eq(warnings));

            #[cfg(any(feature = "alloc", feature = "std"))]
            {
                let caps = capabilities_from_edid_with_options(
                    &parsed,
                    &ExtensionLibrary::with_standard_handlers(),
                    options,
                    &display_types::ListOrder,
                );
                let modes = &caps.supported_modes();
                let found = || modes.iter().filter_map(|m| declared(m.source));
                assert_eq!(found().count(), expected.len());
                assert!(expected.iter().all(|&svd| found().any(|f| f == svd)));
                assert!(
                    caps.iter_warnings()
                        .filter_map(|w| w.downcast_ref::<EdidWarning>())
                        .filter_map(warned)
                        .eq(warnings)
                );
            }
        }
    }

    /// A Display Range Limits descriptor declaring CVT support (byte 10 `04h`) and CVT
    /// reduced blanking (byte 15 bit 4).
    pub(super) const RANGE_CVT_RB: [u8; 18] = {
        let mut d = [0u8; 18];
        d[3] = 0xFD;
        d[10] = 0x04;
        d[15] = 0x10;
        d
    };

    /// An EDID 1.4 whose base block holds `base_slot` in its second descriptor slot and, if
    /// `ext` is given, one extension block.
    fn rb_fact(base_slot: [u8; 18], ext: Option<[u8; 128]>) -> bool {
        let mut bytes = [0u8; 256];
        bytes[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        bytes[0x12] = 1;
        bytes[0x13] = 4;
        bytes[0x48..0x5A].copy_from_slice(&base_slot);
        let len = match ext {
            Some(ext) => {
                bytes[126] = 1;
                bytes[128..].copy_from_slice(&ext);
                256
            }
            None => 128,
        };
        seal(&mut bytes[..len]);
        let parsed = parse_edid(&bytes[..len], STANDARD_HANDLERS).unwrap();
        edid_facts(&parsed).range_limits_cvt_reduced_blanking
    }

    #[test]
    fn the_reduced_blanking_fact_is_found_in_the_base_block() {
        assert!(rb_fact(RANGE_CVT_RB, None));
        let mut no_cvt = RANGE_CVT_RB;
        no_cvt[10] = 0x01; // range limits only
        assert!(!rb_fact(no_cvt, None));
        let mut no_rb = RANGE_CVT_RB;
        no_rb[15] = 0x08; // standard CVT blanking only
        assert!(!rb_fact(no_rb, None));
        let mut timing = RANGE_CVT_RB;
        timing[0] = 0x01; // a pixel clock: a detailed timing, not a descriptor
        assert!(!rb_fact(timing, None));
    }

    #[test]
    fn the_reduced_blanking_fact_is_found_in_cta_and_vtb_slots() {
        let none = [0u8; 18];
        let mut cta = [0u8; 128];
        cta[..4].copy_from_slice(&[0x02, 0x03, 4, 0]);
        cta[4..22].copy_from_slice(&RANGE_CVT_RB);
        assert!(rb_fact(none, Some(cta)));
        // A DTD offset of 0 leaves no detailed timing slots.
        cta[2] = 0;
        assert!(!rb_fact(none, Some(cta)));
        // Nor does one inside the header (Linux reads only from 4): from offset 3, a
        // descriptor starting in the header is not read.
        let mut in_header = [0u8; 128];
        in_header[..3].copy_from_slice(&[0x02, 0x03, 3]);
        in_header[3..21].copy_from_slice(&RANGE_CVT_RB);
        assert!(!rb_fact(none, Some(in_header)));
        // From offset 110 a slot would end on the checksum byte; Linux counts
        // (127 - offset) / 18 slots, none here.
        let mut late = [0u8; 128];
        late[..4].copy_from_slice(&[0x02, 0x03, 110, 0]);
        late[110..128].copy_from_slice(&RANGE_CVT_RB);
        assert!(!rb_fact(none, Some(late)));
        let mut vtb = [0u8; 128];
        vtb[..3].copy_from_slice(&[0x10, 1, 1]);
        vtb[5..23].copy_from_slice(&RANGE_CVT_RB);
        assert!(rb_fact(none, Some(vtb)));
        // Only a version 1 VTB-EXT block, and only its counted slots.
        vtb[1] = 2;
        assert!(!rb_fact(none, Some(vtb)));
        vtb[1] = 1;
        vtb[2] = 0;
        assert!(!rb_fact(none, Some(vtb)));
        // A count above 6 reads the six slots the block has, and no further.
        let mut sixth = [0u8; 128];
        sixth[..3].copy_from_slice(&[0x10, 1, 0xFF]);
        sixth[95..113].copy_from_slice(&RANGE_CVT_RB);
        assert!(rb_fact(none, Some(sixth)));
    }
}

// Builds in every configuration, so the bare no_std path is covered too.
#[cfg(test)]
mod merge_tests {
    use super::*;
    use crate::model::capabilities::{
        DmtId, DtdArea, EstablishedTiming, ModeSource, Vic, VideoMode,
    };
    use crate::parser::parse_edid;

    /// The source of the established `timing`'s bit.
    fn established(timing: EstablishedTiming) -> ModeSource {
        ModeSource::Established { timing }
    }

    /// 1920×1080 progressive, 148.5 MHz, 2200 × 1125 total, front porch 4, sync 5.
    const DTD_1080P60: [u8; 18] = [
        0x02, 0x3A, 0x80, 0x18, 0x71, 0x38, 0x2D, 0x40, 0x58, 0x2C, 0x45, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x1E,
    ];
    /// 1024×768, 65 MHz, 1344 × 806 total (60.004 Hz).
    const DTD_1024X768: [u8; 18] = [
        0x64, 0x19, 0x00, 0x40, 0x41, 0x00, 0x26, 0x30, 0x18, 0x88, 0x36, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x18,
    ];

    pub(super) fn seal(bytes: &mut [u8]) {
        for block in bytes.chunks_exact_mut(128) {
            let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            block[127] = 0u8.wrapping_sub(sum);
        }
    }

    fn base_block_with_dtd(dtd: &[u8; 18]) -> [u8; 128] {
        let mut base = [0u8; 128];
        base[0..8].copy_from_slice(&crate::parser::EDID_HEADER);
        base[0x12] = 1;
        base[0x36..0x48].copy_from_slice(dtd);
        base
    }

    /// Runs `check` on the modes each pipeline decodes from `bytes`: the static one in every
    /// build, the alloc one where it exists.
    fn for_each_pipeline(bytes: &[u8], check: impl Fn(&mut dyn Iterator<Item = &VideoMode>)) {
        let parsed = parse_edid(bytes, STANDARD_HANDLERS).unwrap();
        let static_caps = capabilities_from_edid_static::<32, _>(&parsed, STANDARD_HANDLERS);
        check(&mut static_caps.iter_modes());
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let parsed = parse_edid(bytes, &library).unwrap();
            let caps = capabilities_from_edid(&parsed, &library);
            check(&mut caps.supported_modes().iter());
        }
    }

    /// The number of modes matching `keep`, and the first of them.
    fn matching<'a>(
        modes: &mut dyn Iterator<Item = &'a VideoMode>,
        keep: impl Fn(&VideoMode) -> bool,
    ) -> (usize, Option<&'a VideoMode>) {
        let (mut count, mut first) = (0, None);
        for mode in modes {
            if keep(mode) {
                count += 1;
                first = first.or(Some(mode));
            }
        }
        (count, first)
    }

    #[test]
    fn a_progressive_dtd_has_an_exact_rate_and_v_blank() {
        let mut bytes = base_block_with_dtd(&DTD_1080P60);
        seal(&mut bytes);
        for_each_pipeline(&bytes, |modes| {
            let mode = matching(modes, |m| m.height == 1080).1.unwrap();
            assert_eq!(mode.refresh_rate, Some(crate::RefreshRate::integral(60)));
            assert_eq!(mode.v_blank, Some(45));
            assert_eq!(mode.frame_total_lines(), Some(1125));
        });
    }

    #[test]
    fn a_dtd_and_its_established_timing_are_two_declarations() {
        let mut bytes = base_block_with_dtd(&DTD_1024X768);
        bytes[0x24] = 0x08; // established: 1024 × 768 @ 60 Hz
        seal(&mut bytes);
        for_each_pipeline(&bytes, |modes| {
            let kept: [Option<&VideoMode>; 3] = {
                let mut it = modes.filter(|m| m.width == 1024);
                [it.next(), it.next(), it.next()]
            };
            let [Some(established_mode), Some(dtd), None] = kept else {
                panic!("both declarations are kept, and only they: {kept:?}");
            };
            // In address order, each with its source and its own rate: the table's 60 Hz,
            // the DTD's exact 60.004 Hz.
            assert_eq!(
                established_mode.source,
                Some(established(EstablishedTiming::M1024x768At60))
            );
            assert_eq!(
                established_mode.refresh_rate,
                Some(crate::RefreshRate::integral(60))
            );
            assert!(matches!(dtd.source, Some(ModeSource::Dtd { .. })));
            assert_eq!(
                dtd.refresh_rate.map(crate::RefreshRate::rounded_hz),
                Some(60)
            );
            assert_ne!(dtd.refresh_rate, Some(crate::RefreshRate::integral(60)));
        });
    }

    #[test]
    fn vic_20_and_vic_39_stay_apart() {
        let mut bytes = [0u8; 256];
        bytes[..128].copy_from_slice(&base_block_with_dtd(&[0u8; 18]));
        bytes[126] = 1;
        let ext = &mut bytes[128..];
        ext[..4].copy_from_slice(&[0x02, 0x03, 7, 0]);
        ext[4..7].copy_from_slice(&[0x40 | 2, 20, 39]); // Video Data Block: VIC 20, VIC 39
        seal(&mut bytes);
        for_each_pipeline(&bytes, |modes| {
            let (mut vic_20, mut vic_39) = (0, 0);
            for mode in modes {
                match mode.source.and_then(|s| s.vic()).map(Vic::get) {
                    Some(20) => vic_20 += 1,
                    Some(39) => vic_39 += 1,
                    _ => {}
                }
            }
            assert_eq!((vic_20, vic_39), (1, 1));
        });
    }

    #[test]
    fn a_dtd_whose_vertical_blanking_cannot_hold_its_porch_leaves_v_blank_unset() {
        use crate::model::diagnostics::EdidWarning;
        // 1080p60 with a vertical blanking of 8 lines but a front porch of 4 and sync of 5.
        let mut dtd = DTD_1080P60;
        dtd[6] = 8;
        let mut bytes = base_block_with_dtd(&dtd);
        seal(&mut bytes);
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let caps = capabilities_from_edid_static::<8, _>(&parsed, STANDARD_HANDLERS);
        let mode = caps.iter_modes().find(|m| m.height == 1080).unwrap();
        assert_eq!(mode.v_blank, None);
        assert!(caps.iter_warnings().any(|w| matches!(
            w,
            EdidWarning::DtdVerticalBlankingInconsistent {
                blanking: 8,
                v_border: 0,
                v_front_porch: 4,
                v_sync_width: 5
            }
        )));
    }

    // ---- Interlaced DTDs ----

    use crate::capabilities::base::timings::build_dtd_mode;
    use crate::model::diagnostics::EdidWarning;
    use crate::model::options::{
        DtdInterlacePolicy, DtdInterlaceReading, InterlacedRateHalfLine, Vic39Dtd,
    };
    use crate::{FieldRule, InterlaceDecoding, InterlaceReading, RefreshRate, Scan};

    /// 1080i60: 1920 × 1080, 74.25 MHz, 2200 × 1125 total, field lines 540 + 22 + 2 + 5.
    const DTD_1080I60: [u8; 18] = [
        0x01, 0x1D, 0x80, 0x18, 0x71, 0x1C, 0x16, 0x20, 0x58, 0x2C, 0x25, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x9E,
    ];
    /// VIC 39: 1080i50 with 1250 lines, 72 MHz, 2304 × 1250 total.
    const DTD_VIC39: [u8; 18] = [
        0x20, 0x1C, 0x80, 0x80, 0x71, 0x1C, 0x55, 0x20, 0x20, 0xA8, 0x75, 0x04, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x9A,
    ];
    /// 1024 × 768i coded in field lines: 44.9 MHz, 1264 total pixels.
    const DTD_1024X768I: [u8; 18] = [
        0x8A, 0x11, 0x00, 0xF0, 0x40, 0x80, 0x18, 0x10, 0x08, 0xB0, 0x04, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x9E,
    ];

    fn env(options: DecodeOptions, cta_lists_vic_39: bool) -> crate::model::options::DecodeEnv {
        crate::model::options::DecodeEnv::new(
            options,
            EdidFacts {
                cta_lists_vic_39,
                ..EdidFacts::new()
            },
        )
    }

    /// Decodes `dtd`, returning the mode and the warnings, which are collected in a fixed
    /// array so the test builds without `alloc`.
    fn decode(
        dtd: &[u8; 18],
        env: crate::model::options::DecodeEnv,
    ) -> (VideoMode, [Option<EdidWarning>; 8]) {
        let mut warnings = [None; 8];
        let mut n = 0;
        let mode = build_dtd_mode(dtd, env, &mut |w| {
            warnings[n] = Some(w);
            n += 1;
        })
        .unwrap()
        .unwrap();
        (mode, warnings)
    }

    fn no_warnings(w: &[Option<EdidWarning>; 8]) -> bool {
        w.iter().all(Option::is_none)
    }

    #[test]
    fn a_1080i60_dtd_is_a_frame_of_1080_lines_at_the_field_rate() {
        let (mode, warnings) = decode(&DTD_1080I60, env(DecodeOptions::new(), false));
        assert_eq!((mode.width, mode.height), (1920, 1080));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(148_500_000, 2_475_000)
        );
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(60)));
        assert_eq!((mode.v_front_porch, mode.v_sync_width), (2, 5));
        assert_eq!(mode.v_blank, Some(22));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::SecondFieldLonger));
        assert_eq!(mode.frame_total_lines(), Some(1125));
        assert!(no_warnings(&warnings));
        assert_eq!(
            mode.interlace_reading,
            Some(InterlaceReading::Agreed(InterlaceDecoding::Dtd(
                DtdInterlaceReading::FieldLines
            )))
        );
    }

    #[test]
    fn omitting_the_half_line_gives_fbdevs_rate() {
        let options =
            DecodeOptions::new().with_interlaced_rate_half_line(InterlacedRateHalfLine::Omit);
        let (mode, _) = decode(&DTD_1080I60, env(options, false));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(74_250_000, 2200 * 562)
        );
    }

    #[test]
    fn vic_39_timing_has_equal_fields_when_the_edid_lists_vic_39() {
        let (mode, warnings) = decode(&DTD_VIC39, env(DecodeOptions::new(), true));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::FieldsEqual));
        assert_eq!(mode.refresh_rate, Some(RefreshRate::integral(50)));
        assert_eq!(mode.frame_total_lines(), Some(1250));
        assert!(no_warnings(&warnings));
    }

    #[test]
    fn vic_39_timing_without_vic_39_has_1251_lines_and_warns() {
        let (mode, warnings) = decode(&DTD_VIC39, env(DecodeOptions::new(), false));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::SecondFieldLonger));
        assert_eq!(mode.frame_total_lines(), Some(1251));
        assert_eq!(warnings[0], Some(EdidWarning::Vic39TimingWithoutVic39));
        assert_eq!(warnings[1], None);
    }

    #[test]
    fn never_recognising_vic_39_reads_it_as_any_interlaced_timing() {
        let options = DecodeOptions::new().with_vic39_dtd(Vic39Dtd::Never);
        let (mode, warnings) = decode(&DTD_VIC39, env(options, true));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::SecondFieldLonger));
        assert_eq!(mode.frame_total_lines(), Some(1251));
        assert!(no_warnings(&warnings));
    }

    #[test]
    fn an_interlaced_dtd_outside_the_cea_sizes_is_assumed_to_hold_field_lines() {
        let (mode, warnings) = decode(&DTD_1024X768I, env(DecodeOptions::new(), false));
        assert_eq!(mode.height, 768);
        assert_eq!(mode.v_blank, Some(24));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::SecondFieldLonger));
        assert_eq!(mode.frame_total_lines(), Some(817));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(89_800_000, 1264 * 817)
        );
        assert_eq!(
            warnings[0],
            Some(EdidWarning::InterlacedDtdOutsideCeaSizes {
                width: 1024,
                field_height: 384
            })
        );
        assert_eq!(
            mode.interlace_reading,
            Some(InterlaceReading::Assumed(InterlaceDecoding::Dtd(
                DtdInterlaceReading::FieldLines
            )))
        );
    }

    #[test]
    fn a_chosen_frame_line_reading_halves_the_values() {
        let options = DecodeOptions::new().with_dtd_interlace_policy(DtdInterlacePolicy::Fixed(
            DtdInterlaceReading::FieldLinesAtCeaSizes,
        ));
        let (mode, warnings) = decode(&DTD_1024X768I, env(options, false));
        assert_eq!(mode.height, 384);
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::FieldsEqual));
        assert_eq!(mode.v_blank, Some(12));
        assert_eq!((mode.v_front_porch, mode.v_sync_width), (0, 2));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(89_800_000, 1264 * 408)
        );
        assert!(no_warnings(&warnings));
        assert_eq!(
            mode.interlace_reading,
            Some(InterlaceReading::Chosen(InterlaceDecoding::Dtd(
                DtdInterlaceReading::FieldLinesAtCeaSizes
            )))
        );
    }

    fn frame_line_options() -> DecodeOptions {
        DecodeOptions::new().with_dtd_interlace_policy(DtdInterlacePolicy::Fixed(
            DtdInterlaceReading::FieldLinesAtCeaSizes,
        ))
    }

    #[test]
    fn the_frame_line_reading_warns_when_the_dtd_has_borders() {
        // 1024 × 768i: va 384, vfp 0 and vsw 4 are even, so only the borders can warn.
        let (_, warnings) = decode(&DTD_1024X768I, env(frame_line_options(), false));
        assert!(no_warnings(&warnings));
        for (h_border, v_border) in [(0, 1), (2, 0)] {
            let mut bordered = DTD_1024X768I;
            bordered[15] = h_border;
            bordered[16] = v_border;
            let (_, warnings) = decode(&bordered, env(frame_line_options(), false));
            let expected =
                Some(EdidWarning::InterlacedFrameLineDtdHasBorders { h_border, v_border });
            assert!(warnings.contains(&expected), "{warnings:?}");
            // No value was halved from an odd one.
            assert!(!warnings.contains(&Some(EdidWarning::InterlacedHalfLineDropped)));
        }
    }

    #[test]
    fn the_frame_line_reading_warns_of_a_dropped_half_line_for_an_odd_value() {
        // Every odd value on its own: active 385 (byte 5), front porch 1, sync 5 (byte 10).
        for (index, value) in [(5, 0x81u8), (10, 0x14), (10, 0x05)] {
            let mut odd = DTD_1024X768I;
            odd[index] = value;
            let (_, warnings) = decode(&odd, env(frame_line_options(), false));
            assert!(
                warnings.contains(&Some(EdidWarning::InterlacedHalfLineDropped)),
                "byte {index} = {value:#04x}: {warnings:?}"
            );
            assert!(
                !warnings
                    .iter()
                    .flatten()
                    .any(|w| matches!(w, EdidWarning::InterlacedFrameLineDtdHasBorders { .. }))
            );
        }
    }

    #[test]
    fn a_chosen_field_line_reading_at_a_non_cea_size_is_chosen_and_silent() {
        let options = DecodeOptions::new()
            .with_dtd_interlace_policy(DtdInterlacePolicy::Fixed(DtdInterlaceReading::FieldLines));
        let (mode, warnings) = decode(&DTD_1024X768I, env(options, false));
        assert_eq!(mode.height, 768);
        assert!(no_warnings(&warnings));
        assert_eq!(
            mode.interlace_reading,
            Some(InterlaceReading::Chosen(InterlaceDecoding::Dtd(
                DtdInterlaceReading::FieldLines
            )))
        );
    }

    /// The frame total of an interlaced mode reproduces the rate the decoder computed.
    fn assert_total_reproduces_rate(mode: &VideoMode, clock_hz: u64, h_total: u64) {
        let total = u64::from(mode.frame_total_lines().expect("a frame total"));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(2 * clock_hz, h_total * total),
            "frame total {total}: {mode:?}"
        );
    }

    #[test]
    fn every_interlaced_reading_has_a_frame_total_that_reproduces_the_rate() {
        use crate::model::options::{DtdBorderPolicy, DtdBorderReading};
        for reading in [
            DtdInterlaceReading::FieldLines,
            DtdInterlaceReading::FieldLinesAtCeaSizes,
        ] {
            for border_reading in [DtdBorderReading::Edid13, DtdBorderReading::Edid14] {
                for (dtd, clock_hz, h_total) in [
                    (DTD_1024X768I, 44_900_000, 1264),
                    (DTD_1080I60, 74_250_000, 2200),
                ] {
                    for (h_border, v_border) in [(0u8, 0u8), (0, 1), (2, 1)] {
                        let mut dtd = dtd;
                        dtd[15] = h_border;
                        dtd[16] = v_border;
                        let options = DecodeOptions::new()
                            .with_dtd_interlace_policy(DtdInterlacePolicy::Fixed(reading))
                            .with_dtd_border_policy(DtdBorderPolicy::Fixed(border_reading));
                        let (mode, _) = decode(&dtd, env(options, false));
                        // The 1.4 reading adds the horizontal borders to the line.
                        let h_total = h_total
                            + if border_reading == DtdBorderReading::Edid14 {
                                2 * u64::from(h_border)
                            } else {
                                0
                            };
                        assert_total_reproduces_rate(&mode, clock_hz, h_total);
                    }
                }
            }
        }
    }

    /// A base block and a CTA-861 extension whose data blocks are `vdb` (a Video Data Block
    /// when not empty) and whose DTD area holds `dtd`.
    fn edid_with_cta_dtd(vdb: &[u8], dtd: &[u8; 18]) -> [u8; 256] {
        let mut bytes = [0u8; 256];
        bytes[..128].copy_from_slice(&base_block_with_dtd(&[0u8; 18]));
        bytes[126] = 1;
        let ext = &mut bytes[128..];
        let mut end = 4;
        if !vdb.is_empty() {
            ext[4] = 0x40 | vdb.len() as u8;
            ext[5..5 + vdb.len()].copy_from_slice(vdb);
            end = 5 + vdb.len();
        }
        ext[..4].copy_from_slice(&[0x02, 0x03, end as u8, 0]);
        ext[end..end + 18].copy_from_slice(dtd);
        seal(&mut bytes);
        bytes
    }

    #[test]
    fn a_vic_39_dtd_in_a_cta_block_follows_the_same_rule_in_every_pipeline() {
        // The DTD only: with the SVD for VIC 39 the list also holds VIC 39's own entry.
        let dtd = |m: &VideoMode| {
            m.pixel_clock_khz == Some(72_000) && matches!(m.source, Some(ModeSource::Dtd { .. }))
        };
        let with = edid_with_cta_dtd(&[0xA7], &DTD_VIC39);
        for_each_pipeline(&with, |modes| {
            let (count, mode) = matching(modes, dtd);
            assert_eq!(count, 1);
            assert_eq!(mode.unwrap().scan, Scan::Interlaced(FieldRule::FieldsEqual));
        });
        let without = edid_with_cta_dtd(&[0x10], &DTD_VIC39);
        for_each_pipeline(&without, |modes| {
            let (count, mode) = matching(modes, dtd);
            assert_eq!(count, 1);
            assert_eq!(
                mode.unwrap().scan,
                Scan::Interlaced(FieldRule::SecondFieldLonger)
            );
        });
    }

    #[test]
    fn a_1080i_dtd_and_its_vic_are_both_kept() {
        let bytes = edid_with_cta_dtd(&[5], &DTD_1080I60); // VIC 5: 1080i60
        for_each_pipeline(&bytes, |modes| {
            let sources: [Option<ModeSource>; 3] = {
                let mut it = modes.filter(|m| m.height == 1080).map(|m| m.source);
                [
                    it.next().flatten(),
                    it.next().flatten(),
                    it.next().flatten(),
                ]
            };
            // In address order: the SVD in the data block collection, then the DTD.
            assert!(matches!(sources[0], Some(s) if s.vic() == Some(Vic::new(5))));
            assert_eq!(
                sources[1],
                Some(ModeSource::Dtd {
                    block: 1,
                    area: DtdArea::Descriptors,
                    index: 0
                })
            );
            assert_eq!(sources[2], None);
        });
    }

    #[test]
    fn the_established_87_hz_timing_is_dmt_0x0f() {
        let mut bytes = base_block_with_dtd(&[0u8; 18]);
        bytes[0x24] = 0x10; // established: 1024 × 768 @ 87 Hz interlaced
        seal(&mut bytes);
        let expected = display_types::dmt::dmt_to_mode(display_types::DmtId::new(0x0F))
            .map(|mode| mode.with_source(established(EstablishedTiming::M1024x768At87I)));
        for_each_pipeline(&bytes, |modes| {
            let (count, mode) = matching(modes, |m| m.width == 1024);
            assert_eq!(count, 1);
            assert_eq!(mode, expected.as_ref());
            assert_eq!(mode.unwrap().refresh_rate, Some(RefreshRate::integral(87)));
            assert_eq!(
                mode.unwrap().scan,
                Scan::Interlaced(FieldRule::SecondFieldLonger)
            );
        });
    }

    #[test]
    fn the_size_and_rate_match_reads_reduced_blanking_support_in_both_pipelines() {
        use crate::model::options::StandardDmtMatch;
        // A standard timing 81 00 (1280 x 800 @ 60) in an EDID of `version`, digital or not,
        // with or without a range descriptor declaring CVT reduced blanking.
        let h_blank = |version: u8, digital: bool, range: bool| {
            let mut bytes = base_block_with_dtd(&[0u8; 18]);
            bytes[0x13] = version;
            bytes[0x14] = if digital { 0x80 } else { 0x00 };
            bytes[0x26..0x36].fill(0x01);
            bytes[0x26..0x28].copy_from_slice(&[0x81, 0x00]);
            if range {
                bytes[0x48..0x5A].copy_from_slice(&super::facts_tests::RANGE_CVT_RB);
            }
            seal(&mut bytes);
            let options = DecodeOptions::new()
                .with_standard_dmt_match(StandardDmtMatch::SizeAndRateReducedWhenSupported);
            let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
            let caps = capabilities_from_edid_static_with_options::<8, _, _>(
                &parsed,
                STANDARD_HANDLERS,
                options,
                &ListOrder,
            );
            let pick = |m: &VideoMode| m.width == 1280 && m.height == 800;
            let found = caps.iter_modes().find(|m| pick(m)).and_then(|m| m.h_blank);
            #[cfg(any(feature = "alloc", feature = "std"))]
            {
                let library = ExtensionLibrary::with_standard_handlers();
                let parsed = parse_edid(&bytes, &library).unwrap();
                let caps = capabilities_from_edid_with_options(
                    &parsed,
                    &library,
                    options,
                    &crate::ListOrder,
                );
                let alloc = caps.supported_modes().iter().find(|m| pick(m));
                assert_eq!(
                    alloc.and_then(|m| m.h_blank),
                    found,
                    "alloc and static differ"
                );
            }
            found
        };
        // DMT 0x1B (reduced blanking) has 160 pixels of blanking, 0x1C 400.
        assert_eq!(h_blank(4, true, true), Some(160));
        assert_eq!(h_blank(4, true, false), Some(400));
        assert_eq!(h_blank(3, true, false), Some(160));
        assert_eq!(h_blank(3, false, true), Some(400));
    }

    #[test]
    fn standard_timing_settings_reach_both_pipelines_and_both_places() {
        use crate::model::options::{Standard256Pixels, StandardAsciiSpaces, StandardAspect00};
        // EDID 1.0: bytes 26h-29h hold 01 40 (256 pixels) and 20 20; an FAh descriptor in the
        // second slot holds A9 00 (1600 pixels, aspect 00: 1:1 before EDID 1.3).
        let mut bytes = base_block_with_dtd(&[0u8; 18]);
        bytes[0x26..0x2A].copy_from_slice(&[0x01, 0x40, 0x20, 0x20]);
        bytes[0x2A..0x36].fill(0x01);
        bytes[0x48..0x4D].copy_from_slice(&[0x00, 0x00, 0x00, 0xFA, 0x00]);
        bytes[0x4D..0x59].fill(0x01);
        bytes[0x4D..0x4F].copy_from_slice(&[0xA9, 0x00]);
        seal(&mut bytes);
        let sizes = |options: DecodeOptions| {
            let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
            let caps = capabilities_from_edid_static_with_options::<8, _, _>(
                &parsed,
                STANDARD_HANDLERS,
                options,
                &ListOrder,
            );
            let mut sizes: [(u16, u16); 3] = [(0, 0); 3];
            let mut count = 0;
            for mode in caps.iter_modes() {
                sizes[count] = (mode.width, mode.height);
                count += 1;
            }
            #[cfg(any(feature = "alloc", feature = "std"))]
            {
                let library = ExtensionLibrary::with_standard_handlers();
                let parsed = parse_edid(&bytes, &library).unwrap();
                let caps = capabilities_from_edid_with_options(
                    &parsed,
                    &library,
                    options,
                    &crate::ListOrder,
                );
                let alloc: [(u16, u16); 3] = core::array::from_fn(|i| {
                    caps.supported_modes()
                        .get(i)
                        .map_or((0, 0), |m| (m.width, m.height))
                });
                let mut a = alloc;
                let mut b = sizes;
                a.sort_unstable();
                b.sort_unstable();
                assert_eq!(a, b, "alloc and static differ");
            }
            sizes.sort_unstable();
            (count, sizes)
        };
        assert_eq!(
            sizes(DecodeOptions::new()),
            (3, [(256, 192), (504, 504), (1600, 1600)])
        );
        let options = DecodeOptions::new()
            .with_standard_256_pixels(Standard256Pixels::Skip)
            .with_standard_ascii_spaces(StandardAsciiSpaces::Unused)
            .with_standard_aspect_00(StandardAspect00::SixteenTen);
        assert_eq!(sizes(options), (1, [(0, 0), (0, 0), (1600, 1000)]));
    }

    #[test]
    fn the_established_87_hz_timing_can_be_read_as_progressive() {
        use crate::model::options::EstablishedInterlaced;
        let mut bytes = base_block_with_dtd(&[0u8; 18]);
        bytes[0x24] = 0x10;
        seal(&mut bytes);
        let options =
            DecodeOptions::new().with_established_interlaced(EstablishedInterlaced::Progressive);
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let caps = capabilities_from_edid_static_with_options::<8, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &ListOrder,
        );
        // Progressive changes the mode, not the source.
        let expected = VideoMode::new(1024, 768, 87u32, false)
            .with_source(established(EstablishedTiming::M1024x768At87I));
        let (count, mode) = matching(&mut caps.iter_modes(), |m| m.width == 1024);
        assert_eq!(count, 1);
        assert_eq!(mode, Some(&expected));
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let parsed = parse_edid(&bytes, &library).unwrap();
            let caps =
                capabilities_from_edid_with_options(&parsed, &library, options, &crate::ListOrder);
            assert_eq!(caps.supported_modes(), [expected]);
        }
    }

    #[test]
    fn the_non_dmt_established_timings_take_linux_timings_when_set() {
        use crate::model::options::EstablishedNonDmt;
        let mut bytes = base_block_with_dtd(&[0u8; 18]);
        bytes[0x23] = 0x80; // established: 720 × 400 @ 70 Hz
        seal(&mut bytes);
        let options =
            DecodeOptions::new().with_established_non_dmt(EstablishedNonDmt::LinuxTimings);
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let caps = capabilities_from_edid_static_with_options::<8, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &ListOrder,
        );
        let (count, mode) = matching(&mut caps.iter_modes(), |m| m.width == 720);
        assert_eq!(count, 1);
        assert_eq!(mode.unwrap().pixel_clock_khz, Some(28_320));
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let parsed = parse_edid(&bytes, &library).unwrap();
            let caps =
                capabilities_from_edid_with_options(&parsed, &library, options, &crate::ListOrder);
            assert_eq!(caps.supported_modes().len(), 1);
            assert_eq!(caps.supported_modes()[0].pixel_clock_khz, Some(28_320));
        }
        // By default it carries size and rate only.
        for_each_pipeline(&bytes, |modes| {
            let (count, mode) = matching(modes, |m| m.width == 720);
            assert_eq!(count, 1);
            let expected = VideoMode::new(720, 400, 70u32, false)
                .with_source(established(EstablishedTiming::M720x400At70));
            assert_eq!(mode, Some(&expected));
        });
    }

    #[test]
    fn both_sinks_keep_every_declaration_in_the_order_pushed() {
        use crate::model::capabilities::{ModeSink, StaticDisplayCapabilities};
        // DMT 0x10 without a source (a mode built by hand) and as a coded DMT ID, VIC 16 and
        // DMT 0x52 (one mode, two sources), and DMT 0x10 again, equal in every field: the
        // sinks keep each push, nothing merged or discarded.
        let unsourced =
            display_types::dmt::dmt_to_mode(display_types::DmtId::new(0x10)).map(|mut m| {
                m.source = None;
                m
            });
        let coded = display_types::dmt::dmt_to_mode(display_types::DmtId::new(0x10)).unwrap();
        let vic = display_types::cea861::vic_to_mode(16).unwrap();
        let dmt = display_types::dmt::dmt_to_mode(display_types::DmtId::new(0x52)).unwrap();
        let pushed = [unsourced.unwrap(), coded.clone(), vic, dmt, coded];

        let mut static_caps = StaticDisplayCapabilities::<8>::default();
        for mode in &pushed {
            static_caps.insert_mode(mode.clone(), &ListOrder).unwrap();
        }
        assert!(static_caps.iter_modes().eq(pushed.iter()));
        assert_eq!(static_caps.modes_dropped(), 0);
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let mut caps = DisplayCapabilities::default();
            for mode in &pushed {
                // Through the trait, as a handler pushes: piaf's impl, not only the method
                // display-types has by the same name.
                ModeSink::push_mode(&mut caps, mode.clone());
            }
            assert_eq!(caps.supported_modes(), pushed);
        }

        // A full static list counts each declaration it cannot store.
        let mut full = StaticDisplayCapabilities::<3>::default();
        for mode in &pushed {
            full.insert_mode(mode.clone(), &ListOrder).unwrap();
        }
        assert!(full.iter_modes().eq(pushed[..3].iter()));
        assert_eq!(full.modes_dropped(), 2);
    }

    #[test]
    fn a_standard_timing_and_a_vic_of_one_mode_are_both_kept_in_every_pipeline() {
        // Standard timings D1 C0 (1920 x 1080 @ 60, DMT 0x52) and 81 C0 (1280 x 720 @ 60,
        // DMT 0x55) in the base block, VICs 16 and 4 in the CTA block's Video Data Block.
        let mut bytes = edid_with_cta_dtd(&[0x10, 0x04], &[0u8; 18]);
        bytes[0x26..0x36].fill(0x01);
        bytes[0x26..0x2A].copy_from_slice(&[0xD1, 0xC0, 0x81, 0xC0]);
        seal(&mut bytes);
        let standard = |index, id| ModeSource::Standard {
            place: None,
            index,
            dmt_id: Some(DmtId::new(id)),
        };
        for_each_pipeline(&bytes, |modes| {
            let mut sources = modes
                .filter(|m| m.width == 1920 || m.width == 1280)
                .map(|m| (m.width, m.source));
            // In address order: the base block's standard timings, then the SVDs.
            assert_eq!(sources.next(), Some((1920, Some(standard(0, 0x52)))));
            assert_eq!(sources.next(), Some((1280, Some(standard(1, 0x55)))));
            let svd = |(width, source): (u16, Option<ModeSource>)| {
                (width, source.and_then(|s| s.vic()).map(Vic::get))
            };
            assert_eq!(sources.next().map(svd), Some((1920, Some(16))));
            assert_eq!(sources.next().map(svd), Some((1280, Some(4))));
            assert_eq!(sources.next(), None);
        });
    }

    #[test]
    fn an_established_and_a_standard_timing_of_one_mode_are_both_kept() {
        let mut bytes = base_block_with_dtd(&[0u8; 18]);
        bytes[0x24] = 0x08; // established: 1024 × 768 @ 60 Hz, DMT 0x10
        bytes[0x26..0x28].copy_from_slice(&[0x61, 0x40]); // standard: 1024 × 768 @ 60 Hz
        seal(&mut bytes);
        for_each_pipeline(&bytes, |modes| {
            let mut sources = modes.filter(|m| m.width == 1024).map(|m| m.source);
            assert_eq!(
                sources.next(),
                Some(Some(established(EstablishedTiming::M1024x768At60)))
            );
            assert!(matches!(
                sources.next(),
                Some(Some(ModeSource::Standard { index: 0, .. }))
            ));
            assert_eq!(sources.next(), None);
        });
    }

    #[test]
    fn et3_reduced_blanking_pair_and_a_standard_timing_are_three_declarations() {
        // Established Timings III with 1920 × 1200 @ 60 Hz RB (DMT 0x44) and normal (0x45),
        // and a standard timing 1920 × 1200 @ 60 Hz (D1 00), which comes first in address
        // order.
        let mut et3 = [0u8; 18];
        et3[0..6].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00, 0x0A]);
        et3[10] = 0x02 | 0x01;
        let mut bytes = base_block_with_dtd(&et3);
        bytes[0x26..0x28].copy_from_slice(&[0xD1, 0x00]);
        seal(&mut bytes);
        for_each_pipeline(&bytes, |modes| {
            let mut modes = modes.filter(|m| m.width == 1920);
            assert!(matches!(
                modes.next().and_then(|m| m.source),
                Some(ModeSource::Standard { index: 0, .. })
            ));
            let clocks =
                [modes.next(), modes.next(), modes.next()].map(|m| m.map(|m| m.pixel_clock_khz));
            assert_eq!(clocks, [Some(Some(154_000)), Some(Some(193_250)), None]);
        });
    }

    #[test]
    fn a_dtd_with_other_totals_is_a_mode_beside_the_established_one() {
        // CVT 1024 × 768 @ 60 Hz: 63.5 MHz, 1328 × 798 (DMT 0x10, the established timing, is
        // 65 MHz, 1344 × 806). Digital separate sync, -hsync +vsync.
        const DTD_CVT_1024X768: [u8; 18] = [
            0xCE, 0x18, 0x00, 0x30, 0x41, 0x00, 0x1E, 0x30, 0x30, 0x68, 0x34, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x1C,
        ];
        let mut bytes = base_block_with_dtd(&DTD_CVT_1024X768);
        bytes[0x24] = 0x08; // established: 1024 × 768 @ 60 Hz
        seal(&mut bytes);
        for_each_pipeline(&bytes, |modes| {
            let (mut count, mut dmt, mut dtd) = (0, false, false);
            for mode in modes.filter(|m| m.width == 1024) {
                count += 1;
                dmt |= mode.pixel_clock_khz == Some(65_000)
                    && mode.source == Some(established(EstablishedTiming::M1024x768At60));
                dtd |= mode.pixel_clock_khz == Some(63_500)
                    && matches!(mode.source, Some(ModeSource::Dtd { .. }));
            }
            assert_eq!((count, dmt, dtd), (2, true, true));
        });
    }

    #[test]
    fn et3_can_be_read_from_edid_1_4_only_in_both_pipelines() {
        use crate::model::options::EstablishedIiiVersion;
        let mut et3 = [0u8; 18];
        et3[0..6].copy_from_slice(&[0x00, 0x00, 0x00, 0xF7, 0x00, 0x0A]);
        et3[6] = 0x02; // 1024 × 768 @ 85 Hz, DMT 0x13
        let options =
            DecodeOptions::new().with_established_iii_version(EstablishedIiiVersion::FromEdid14);
        // (revision, read under FromEdid14)
        for (revision, read) in [(3u8, false), (4, true), (5, true)] {
            let mut bytes = base_block_with_dtd(&et3);
            bytes[0x13] = revision;
            seal(&mut bytes);
            let expected = usize::from(read);
            let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
            let caps = capabilities_from_edid_static_with_options::<8, _, _>(
                &parsed,
                STANDARD_HANDLERS,
                options,
                &ListOrder,
            );
            let (count, _) = matching(&mut caps.iter_modes(), |m| m.width == 1024);
            assert_eq!(count, expected, "static, EDID 1.{revision}");
            #[cfg(any(feature = "alloc", feature = "std"))]
            {
                let library = ExtensionLibrary::with_standard_handlers();
                let parsed = parse_edid(&bytes, &library).unwrap();
                let caps = capabilities_from_edid_with_options(
                    &parsed,
                    &library,
                    options,
                    &crate::ListOrder,
                );
                assert_eq!(
                    caps.supported_modes().len(),
                    expected,
                    "alloc, EDID 1.{revision}"
                );
            }
            // By default it is read in every version.
            for_each_pipeline(&bytes, |modes| {
                assert_eq!(
                    matching(modes, |m| m.width == 1024).0,
                    1,
                    "EDID 1.{revision}"
                );
            });
        }
    }

    #[test]
    fn an_unlisted_vic_39_dtd_does_not_replace_the_sinks_vic_20() {
        // VIC 20 is 1080i50 with 1125 lines; the DTD, read without VIC 39, has 1251.
        let bytes = edid_with_cta_dtd(&[20], &DTD_VIC39);
        for_each_pipeline(&bytes, |modes| {
            let (mut vic_20, mut dtd) = (None, None);
            let mut count = 0;
            for mode in modes {
                count += 1;
                match mode.source {
                    Some(ModeSource::Dtd { .. }) => dtd = mode.pixel_clock_khz,
                    Some(s) if s.vic() == Some(Vic::new(20)) => vic_20 = mode.pixel_clock_khz,
                    _ => {}
                }
            }
            // The sink's VIC 20 keeps its 74.25 MHz timing; the DTD is a mode of its own.
            assert_eq!((count, vic_20, dtd), (2, Some(74_250), Some(72_000)));
        });
    }

    #[test]
    fn a_vic_39_dtd_read_as_ordinary_stays_beside_vic_20_and_vic_39() {
        let bytes = edid_with_cta_dtd(&[20, 39], &DTD_VIC39);
        let options = DecodeOptions::new().with_vic39_dtd(Vic39Dtd::Never);
        let parsed = parse_edid(&bytes, STANDARD_HANDLERS).unwrap();
        let caps = capabilities_from_edid_static_with_options::<16, _, _>(
            &parsed,
            STANDARD_HANDLERS,
            options,
            &ListOrder,
        );
        let (count, _) = matching(&mut caps.iter_modes(), |m| m.height == 1080);
        assert_eq!(count, 3);
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            let library = ExtensionLibrary::with_standard_handlers();
            let parsed = parse_edid(&bytes, &library).unwrap();
            let caps =
                capabilities_from_edid_with_options(&parsed, &library, options, &crate::ListOrder);
            assert_eq!(
                caps.supported_modes()
                    .iter()
                    .filter(|m| m.height == 1080)
                    .count(),
                3
            );
        }
    }

    #[test]
    fn an_implausible_dtd_rate_is_rejected() {
        // 1 × 1 active, 1 × 1 blanking, 655.35 MHz: 163 837 500 Hz.
        let mut dtd = [0u8; 18];
        dtd[..8].copy_from_slice(&[0xFF, 0xFF, 1, 1, 0, 1, 1, 0]);
        dtd[17] = 0x1E;
        let result = build_dtd_mode(&dtd, env(DecodeOptions::new(), false), &mut |_| {});
        assert_eq!(result, Err(EdidWarning::DtdPixelClockOverflow));
    }

    #[test]
    fn an_interlaced_dtd_with_inconsistent_blanking_has_an_unknown_field_rule() {
        let mut dtd = DTD_1080I60;
        dtd[6] = 5; // blanking 5 lines, front porch 2 and sync 5
        let (mode, warnings) = decode(&dtd, env(DecodeOptions::new(), false));
        assert_eq!(mode.v_blank, None);
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::Unknown));
        assert_eq!(mode.frame_total_lines(), None);
        assert!(
            warnings.contains(&Some(EdidWarning::DtdVerticalBlankingInconsistent {
                blanking: 5,
                v_border: 0,
                v_front_porch: 2,
                v_sync_width: 5
            }))
        );
    }

    #[test]
    fn omitting_the_half_line_applies_to_equal_fields_and_to_frame_lines() {
        // VIC 39 with equal fields: 1250 lines, 625 per field.
        let options =
            DecodeOptions::new().with_interlaced_rate_half_line(InterlacedRateHalfLine::Omit);
        let (mode, _) = decode(&DTD_VIC39, env(options, true));
        assert_eq!(mode.scan, Scan::Interlaced(FieldRule::FieldsEqual));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(72_000_000, 2304 * 625)
        );
        // The frame-line reading: 408 lines, 204 per field.
        let options = options.with_dtd_interlace_policy(DtdInterlacePolicy::Fixed(
            DtdInterlaceReading::FieldLinesAtCeaSizes,
        ));
        let (mode, _) = decode(&DTD_1024X768I, env(options, false));
        assert_eq!(
            mode.refresh_rate,
            RefreshRate::from_ratio(44_900_000, 1264 * 204)
        );
    }
}
