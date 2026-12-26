use crate::model::capabilities::{BaseTimingBits, DisplayCapabilities};
use crate::model::capabilities::{ModeSink, VideoMode};
use crate::model::diagnostics::EdidWarning;
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::diagnostics::ParseWarning;
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::extension::{ExtensionHandler, HandlerContext};
use crate::model::options::{DecodeEnv, DecodeOptions};
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::prelude::Vec;

mod descriptors;
mod header;
pub(crate) mod timings;

// Byte-to-type decode primitives shared with the DisplayID sub-decoder.
// DisplayID reuses the EDID encoding for manufacture date (product ID block)
// and color bit depth (display params and display device data blocks).
pub(crate) use header::{decode_color_bit_depth, decode_manufacture_date};

/// The base block's timing bit sets as read: the established timings and each display
/// descriptor's Established Timings III and CVT 3-byte codes, by slot. The decode options
/// decide only which CVT codes are unused (`cvt_3_byte_unused`) and the modes the bits are
/// decoded into.
fn timing_bits(base: &[u8; 128], options: &DecodeOptions) -> BaseTimingBits {
    let mut bits = BaseTimingBits::new(timings::established_timing_bits(base));
    for slot in 0..4 {
        descriptors::record_descriptor_timing_bits(base, slot, &mut bits, options);
    }
    bits
}

/// Decodes the base block's modes into `sink` in byte order: the established timings
/// (bytes 23h–25h), the standard timings (26h–35h), then the four 18-byte descriptors
/// (36h–7Dh) in slot order, each a detailed timing, decoded by `decode_dtd` with its index
/// among the timing descriptors, or a display descriptor whose modes (Established Timings
/// III, CVT 3-byte codes, standard timings) are decoded here. Returns the preferred timing,
/// the first detailed timing when the EDID declares one.
///
/// Both pipelines decode through it, so they list the base block's modes in one order.
fn decode_modes<S: ModeSink>(
    base: &[u8; 128],
    sink: &mut S,
    env: DecodeEnv,
    mut decode_dtd: impl FnMut(&[u8], &mut S, u8) -> Option<VideoMode>,
) -> Option<VideoMode> {
    timings::decode_established_timings(base, sink, env);
    timings::decode_standard_timings(base, sink, env);
    let has_preferred = timings::has_preferred_timing(base);
    let mut preferred = None;
    let mut index = 0u8;
    for (slot, descriptor) in base[0x36..0x7E].chunks_exact(18).enumerate() {
        if timings::is_timing_descriptor(descriptor) {
            let decoded = decode_dtd(descriptor, sink, index);
            if index == 0 && has_preferred {
                preferred = decoded;
            }
            index += 1;
        } else {
            descriptors::decode_descriptor_modes(base, slot, sink, env);
        }
    }
    preferred
}

/// Decodes all mode-producing sections of the base block into `sink`, in byte order
/// ([`decode_modes`]), with the sink-based DTD decoder. Returns the preferred timing.
/// Called by `capabilities_from_edid_static` in bare `no_std` builds.
#[cfg(not(any(feature = "alloc", feature = "std")))]
pub(super) fn decode_base_modes<S: ModeSink>(
    base: &[u8; 128],
    sink: &mut S,
    env: DecodeEnv,
) -> Option<VideoMode> {
    decode_modes(base, sink, env, |dtd, sink, index| {
        timings::decode_dtd_slot_into_sink(dtd, sink, Some(0), index, env)
    })
}

/// The preferred timing's image-shape warning, if any; see
/// `timings::preferred_image_shape_warning`. Used by the bare `no_std` static pipeline,
/// after the base block's modes.
#[cfg(not(any(feature = "alloc", feature = "std")))]
pub(super) fn preferred_image_shape_warning(
    mode: &VideoMode,
    size: (u16, u16),
) -> Option<EdidWarning> {
    timings::preferred_image_shape_warning(mode, size)
}

/// The preferred timing for the bare `no_std` `capabilities_from_edid`, decoded once with
/// the caller's options; see `timings::decode_preferred_timing`.
#[cfg(not(any(feature = "alloc", feature = "std")))]
pub(super) fn decode_preferred_timing(
    base: &[u8; 128],
    env: DecodeEnv,
    warn: &mut dyn ModeSink,
) -> Option<VideoMode> {
    timings::decode_preferred_timing(base, env, &mut |w| warn.push_warning(w))
}

/// Decodes the base block fields that are available in all build configurations,
/// including bare `no_std` without `alloc`.
///
/// Called by [`capabilities_from_edid`][crate::capabilities_from_edid] in `no_std` builds
/// where the handler pipeline is unavailable. In `std`/`alloc` builds the full
/// [`BaseBlockHandler`] is used instead, which additionally decodes variable-length fields
/// and emits diagnostics.
#[cfg(not(any(feature = "alloc", feature = "std")))]
pub(super) fn decode_base_block(
    base: &[u8; 128],
    caps: &mut DisplayCapabilities,
    warn: &mut dyn ModeSink,
    options: &DecodeOptions,
) {
    if !header::decode_header_fields(base, caps) {
        warn.push_warning(EdidWarning::InvalidManufacturerId);
    }
    descriptors::decode_descriptors_meta(base, caps, options);
    descriptors::range_limit_warnings(base, options, &mut |w| warn.push_warning(w));
    caps.preferred_image_size_mm = timings::preferred_image_size_mm(base, options);
    caps.timing_bits = Some(timing_bits(base, options));
    timings::preferred_timing_warnings(base, &mut |w| warn.push_warning(w));
}

/// Decodes the EDID base block into [`DisplayCapabilities`].
///
/// Extracts manufacturer ID, product code, serial number, input type, physical dimensions,
/// monitor name and range limit descriptors, standard timings, and detailed timing descriptors.
///
/// Sets `preferred_timing` and `preferred_image_size_mm` every time, replacing earlier
/// values: a base handler that corrects them must be registered after this one.
#[cfg(any(feature = "alloc", feature = "std"))]
#[derive(Debug)]
pub struct BaseBlockHandler;

#[cfg(any(feature = "alloc", feature = "std"))]
impl ExtensionHandler for BaseBlockHandler {
    fn process(
        &self,
        blocks: &[&[u8; 128]],
        caps: &mut DisplayCapabilities,
        warnings: &mut Vec<ParseWarning>,
    ) {
        self.process_in_context(blocks, caps, warnings, &HandlerContext::default());
    }

    fn process_in_context(
        &self,
        blocks: &[&[u8; 128]],
        caps: &mut DisplayCapabilities,
        // Unused: warnings go straight into `caps`, in the order found.
        _warnings: &mut Vec<ParseWarning>,
        ctx: &HandlerContext<'_>,
    ) {
        let env = ctx.env();
        // Base handlers are always called with a single-element slice containing the
        // base block. Guard against an empty slice from a misconfigured call site.
        let Some(base) = blocks.first() else { return };
        if !header::decode_header_fields(base, caps) {
            caps.push_warning(EdidWarning::InvalidManufacturerId);
        }
        descriptors::decode_descriptors_meta(base, caps, &env.options);
        descriptors::range_limit_warnings(base, &env.options, &mut |w| caps.push_warning(w));
        caps.preferred_image_size_mm = timings::preferred_image_size_mm(base, &env.options);
        caps.timing_bits = Some(timing_bits(base, &env.options));
        timings::preferred_timing_warnings(base, &mut |w| caps.push_warning(w));
        // The modes in byte order. The preferred timing is the first timing descriptor,
        // decoded once for both the field and the mode list (so its warnings are reported
        // once).
        caps.preferred_timing = decode_modes(base, caps, env, |dtd, caps, index| {
            timings::decode_dtd_slot(dtd, caps, Some(0), index, env)
        });
        // After the DTDs' warnings, as in bare `no_std` builds.
        if let (Some(mode), Some(size)) = (&caps.preferred_timing, caps.preferred_image_size_mm) {
            if let Some(w) = timings::preferred_image_shape_warning(mode, size) {
                caps.push_warning(w);
            }
        }
    }
}
