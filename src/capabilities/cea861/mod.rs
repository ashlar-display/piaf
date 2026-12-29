#[cfg(any(feature = "alloc", feature = "std"))]
mod audio;
#[cfg(any(feature = "alloc", feature = "std"))]
mod extended_blocks;
#[cfg(any(feature = "alloc", feature = "std"))]
mod hdmi_vsdb;
mod t7vtdb;

#[cfg(any(feature = "alloc", feature = "std"))]
pub use audio::{AudioFormat, AudioFormatInfo, AudioSampleRates, ShortAudioDescriptor};
pub use display_types::cea861::{Audio3dChannels, Audio3dSpeakerAllocation, Cea861Flags};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use display_types::cea861::{Cea861Capabilities, HdmiAudioBlock};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use extended_blocks::{
    ColorimetryBlock, ColorimetryFlags, DtcPointEncoding, HdmiDscMaxSlices, HdmiForumDsc,
    HdmiForumFrl, HdmiForumSinkCap, HdrDynamicMetadataDescriptor, HdrEotf, HdrStaticMetadata,
    InfoFrameDescriptor, RoomConfigurationBlock, SpeakerAllocation, SpeakerAllocationFlags,
    SpeakerAllocationFlags2, SpeakerAllocationFlags3, SpeakerLocationEntry, T7VtdbBlock,
    T8VtdbBlock, T10VtdbBlock, T10VtdbEntry, VendorSpecificBlock, VesaDisplayDeviceBlock,
    VesaTransferCharacteristic, VideoCapability, VideoCapabilityFlags, VtbExtBlock, infoframe_type,
};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use hdmi_vsdb::{ContentTypes, HdmiVsdb, HdmiVsdbFlags};

pub(crate) use display_types::cea861::{SvdByte, vic_to_mode};

use core::ops::RangeInclusive;

/// Byte 1 of a CTA extension block: its revision.
#[cfg(any(feature = "alloc", feature = "std"))]
const CTA_REVISION_OFFSET: usize = 1;

/// Byte 3 of a CTA extension block: its flags.
#[cfg(any(feature = "alloc", feature = "std"))]
const CTA_FLAGS_OFFSET: usize = 3;

#[cfg(any(feature = "alloc", feature = "std"))]
use crate::capabilities::base::timings::decode_dtd_slot;
use crate::capabilities::base::timings::{decode_dtd_slot_into_sink, is_timing_descriptor};
use crate::capabilities::displayid::displayid_source;
use crate::model::capabilities::DisplayCapabilities;
use crate::model::capabilities::ModeSink;
use crate::model::capabilities::StaticContext;
use crate::model::capabilities::VideoMode;
use crate::model::capabilities::{CtaVicCounts, ModeSource, TimingCode, Vic};
use crate::model::capabilities::{DisplayIdContainer, DisplayIdTiming};
use crate::model::diagnostics::EdidWarning;
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::diagnostics::ParseWarning;
use crate::model::extension::StaticExtensionHandler;
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::extension::{ExtensionHandler, HandlerContext};
use crate::model::options::{DecodeEnv, DecodeOptions, Svd221To235, SvdZeroByte};
#[cfg(any(feature = "alloc", feature = "std"))]
use crate::model::prelude::Vec;
#[cfg(any(feature = "alloc", feature = "std"))]
use audio::parse_audio_data_block;
#[cfg(any(feature = "alloc", feature = "std"))]
use audio::parse_hdmi_audio_block;
#[cfg(any(feature = "alloc", feature = "std"))]
use extended_blocks::{
    EXT_TAG_COLORIMETRY, EXT_TAG_HDMI_AUDIO, EXT_TAG_HDR_DYNAMIC_METADATA,
    EXT_TAG_HDR_STATIC_METADATA, EXT_TAG_HF_EEODB, EXT_TAG_HF_SCDB, EXT_TAG_INFOFRAME,
    EXT_TAG_ROOM_CONFIGURATION, EXT_TAG_SPEAKER_LOCATION, EXT_TAG_T8VTDB, EXT_TAG_T10VTDB,
    EXT_TAG_VESA_DDDB, EXT_TAG_VIDEO_CAPABILITY, EXT_TAG_VIDEO_FORMAT_PREFERENCE, EXT_TAG_VSADB,
    EXT_TAG_VSVDB, EXT_TAG_VTB_EXT, EXT_TAG_Y420_CAPABILITY_MAP, EXT_TAG_Y420_VIDEO,
    parse_colorimetry, parse_hdr_dynamic_metadata, parse_hdr_static_metadata, parse_hf_scdb,
    parse_hf_vsdb, parse_infoframe_db, parse_room_configuration, parse_speaker_allocation,
    parse_speaker_location, parse_t7vtdb, parse_t8vtdb, parse_t10vtdb, parse_vendor_specific_block,
    parse_vesa_display_device, parse_vesa_transfer_characteristic, parse_video_capability,
    parse_video_format_preferences, parse_vtb_ext, parse_y420_capability_map, parse_y420_vdb,
};
#[cfg(any(feature = "alloc", feature = "std"))]
use hdmi_vsdb::parse_hdmi_vsdb;
use t7vtdb::{EXT_TAG_T7VTDB, t7vtdb_is_preferred};
/// Processes a CEA-861 extension block (tag `0x02`).
///
/// An HF-EEODB counts only in the EDID's block 1, so the handler needs the blocks' EDID
#[cfg_attr(
    any(feature = "alloc", feature = "std"),
    doc = " numbers to read it ([`HandlerContext::block_number`]): the capability pipelines pass
 them; [`ExtensionHandler::process`] called directly does not, and then leaves"
)]
#[cfg_attr(
    not(any(feature = "alloc", feature = "std")),
    doc = " numbers to read it (`HandlerContext::block_number`): the capability pipelines pass
 them; `ExtensionHandler::process` called directly does not, and then leaves"
)]
/// `hf_eeodb_extension_count` `None` and does not check where an HF-EEODB sits.
#[derive(Debug)]
pub struct Cea861Handler;

#[cfg(any(feature = "alloc", feature = "std"))]
impl ExtensionHandler for Cea861Handler {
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
        let Some(first) = blocks.first() else { return };
        let flags = Cea861Flags::from_bits_truncate(first[CTA_FLAGS_OFFSET]);

        // Take-merge: another source (e.g. DisplayID 2.x block 0x81) may have already
        // populated CTA-861 caps for this sink. Merge into that struct rather than
        // overwriting; OR-in this extension's flags onto whatever was there.
        let mut cea_caps = caps
            .take_extension_data::<Cea861Capabilities>(0x02)
            .unwrap_or_else(|| Cea861Capabilities::new(flags));
        cea_caps.flags |= flags;
        // The extension the flags are from. A DisplayID block's merge states neither.
        cea_caps.revision = Some(first[CTA_REVISION_OFFSET]);

        // The VICs of the blocks before, which the next block's are numbered on from.
        let mut vics = CtaVicCounts::default();
        for (i, ext) in blocks.iter().enumerate() {
            let block = ctx.block_number(i);
            // The one place an HF-EEODB counts (the rule `parse_edid` sizes the EDID by).
            if block == Some(1) {
                cea_caps.hf_eeodb_extension_count = crate::parser::hf_eeodb_extension_count(ext);
            }
            let dtd_offset = ext[2] as usize;
            if let Some(collection) = data_block_collection(ext) {
                parse_cea861_data_block_collection(
                    collection,
                    CollectionPlace::CtaBlock(block),
                    &mut vics,
                    caps,
                    &mut cea_caps,
                    env,
                );
            }

            // Parse Detailed Timing Descriptors from byte dtd_offset through byte 126.
            // An offset below 4 (0 in a block with neither data blocks nor DTDs) means no
            // DTDs, as edid-decode (`parse-cta-block.cpp:3266`), libdisplay-info
            // (`cta.c:2636`), Linux (`drm_edid.c:3152`) and NVIDIA (`nvt_edidext_861.c:559`)
            // read it.
            if (4..=110).contains(&dtd_offset) {
                let mut offset = dtd_offset;
                let mut dtd_index: u8 = 0;
                while offset + 18 <= 127 {
                    let slot = &ext[offset..offset + 18];
                    decode_dtd_slot(slot, caps, block, dtd_index, env);
                    offset += 18;
                    if is_timing_descriptor(slot) {
                        dtd_index = dtd_index.saturating_add(1);
                    }
                }
            }
        } // end for ext in blocks

        caps.set_extension_data(0x02, cea_caps);
    }
}

/// Parses a CTA-861 data block collection into `caps` and `cea_caps`.
///
/// `collection` is the raw byte sequence of CTA data blocks: each starts with a
/// 1-byte header (`tag << 5 | length`) followed by `length` payload bytes. A zero
/// header byte ends scanning. This is the body of a CEA-861 extension block (between
/// byte 4 and `dtd_offset`) but is also reused for the DisplayID 2.x CTA DisplayID
/// block (tag `0x81`), which wraps the same structure.
///
/// Modes extracted from VICs and timing data blocks are appended to
/// `caps.supported_modes`, every declaration on its own. All CTA-specific
/// state — audio descriptors, vendor-specific blocks, HDR metadata, etc. — is
/// merged into `cea_caps`.
///
/// Its VICs are numbered from where its place's VICs start (`CollectionPlace::vic_start`)
/// on past `vics`, the VICs the collections before it in the same kind of place declared,
/// and `vics` is advanced by them. Each goes into `vics`/`y420_vics` at its index, or at the
/// end when the list is shorter (`place_vic`).
#[cfg(any(feature = "alloc", feature = "std"))]
pub(crate) fn parse_cea861_data_block_collection(
    collection: &[u8],
    place: CollectionPlace,
    vics: &mut CtaVicCounts,
    caps: &mut DisplayCapabilities,
    cea_caps: &mut Cea861Capabilities,
    env: DecodeEnv,
) {
    let start = place.vic_start(env);
    let mut positions = CtaDisplayIdPositions::default();
    let mut i = 0;
    while i < collection.len() {
        let first = i == 0;
        let header = collection[i];

        // A zero header byte is padding — stop scanning.
        if header == 0 {
            break;
        }

        let tag = (header >> 5) & 0x07;
        let length = (header & 0x1F) as usize;
        i += 1;

        if i + length > collection.len() {
            caps.push_warning(EdidWarning::MalformedDataBlock);
            break;
        }

        let block_data = &collection[i..i + length];

        match tag {
            0x01 => {
                // Audio Data Block: 3-byte Short Audio Descriptors.
                cea_caps
                    .audio_descriptors
                    .extend(parse_audio_data_block(block_data));
            }
            0x02 => handle_video_data_block(
                block_data,
                place.block(),
                (start, vics),
                (caps, cea_caps),
                env,
            ),
            0x03 => {
                // Vendor-Specific Data Block: dispatch by OUI.
                if cea_caps.hdmi_vsdb.is_none() {
                    cea_caps.hdmi_vsdb = parse_hdmi_vsdb(block_data);
                }
                if cea_caps.hf_vsdb.is_none() {
                    cea_caps.hf_vsdb = parse_hf_vsdb(block_data);
                }
            }
            0x04
                // Speaker Allocation Data Block.
                if cea_caps.speaker_allocation.is_none() => {
                cea_caps.speaker_allocation = parse_speaker_allocation(block_data);
            }
            0x05
                // VESA Display Transfer Characteristic Data Block.
                if cea_caps.vesa_transfer_characteristic.is_none() => {
                cea_caps.vesa_transfer_characteristic =
                    parse_vesa_transfer_characteristic(block_data);
            }
            0x07 => {
                if block_data.first() == Some(&EXT_TAG_HF_EEODB) {
                    check_hf_eeodb_place(place, first, caps);
                }
                let block = place.block();
                let numbering = (start, &mut *vics);
                handle_extended_tag_block(
                    block_data,
                    block,
                    numbering,
                    &mut positions,
                    caps,
                    cea_caps,
                    env,
                );
            }
            _ => {}
        }

        i += length;
    }
}

/// Where a CTA-861 data block collection comes from, for the one data block whose place
/// matters: an HF-EEODB counts only as the first data block of block 1.
#[cfg(any(feature = "alloc", feature = "std"))]
#[derive(Debug, Clone, Copy)]
pub(crate) enum CollectionPlace {
    /// A CTA-861 extension block, with its EDID block number when the caller knows it.
    CtaBlock(Option<u8>),
    /// A DisplayID CTA block (`0x81`), with the EDID block number of the DisplayID
    /// extension holding it when the caller knows it.
    DisplayId(Option<u8>),
}

#[cfg(any(feature = "alloc", feature = "std"))]
impl CollectionPlace {
    /// The EDID block the collection sits in, for the sources of its declarations: `None`
    /// when the caller does not know it. A declaration without a block has no source.
    fn block(self) -> Option<u8> {
        match self {
            Self::CtaBlock(block) | Self::DisplayId(block) => block,
        }
    }

    /// Where the place's VICs are numbered from: a CTA-861 extension's from 0, a DisplayID
    /// CTA block's after every CTA-861 extension's (see `CtaVicCounts`).
    fn vic_start(self, env: DecodeEnv) -> CtaVicCounts {
        match self {
            Self::CtaBlock(_) => CtaVicCounts::default(),
            Self::DisplayId(_) => CtaVicCounts::displayid_start(env),
        }
    }
}

/// Puts a VIC into `list` at `index`, or at the end when `list` is shorter. Whichever of the
/// CTA-861 and DisplayID handlers runs first, every VIC ends at its index: a CTA-861
/// extension's index is at most the CTA-861 VICs already in, so it goes in before any
/// DisplayID CTA block's; a DisplayID CTA block's is past every CTA-861 VIC, so it goes at
/// the end, and the CTA-861 VICs inserted later move it to its index.
#[cfg(any(feature = "alloc", feature = "std"))]
fn place_vic<T>(list: &mut Vec<T>, index: usize, vic: T) {
    list.insert(index.min(list.len()), vic);
}

/// Warns about an HF-EEODB anywhere but the first data block of block 1, where it declares
/// nothing ([`crate::parser::hf_eeodb_extension_count`]). Without a block number the place
/// is unknown, and nothing is said.
#[cfg(any(feature = "alloc", feature = "std"))]
fn check_hf_eeodb_place(place: CollectionPlace, first: bool, caps: &mut DisplayCapabilities) {
    let block = match place {
        CollectionPlace::CtaBlock(None) => return,
        CollectionPlace::CtaBlock(Some(1)) if first => return,
        CollectionPlace::CtaBlock(block) => block,
        CollectionPlace::DisplayId(_) => None,
    };
    caps.push_warning(EdidWarning::HfEeodbMisplaced { block });
}

/// Where the next DisplayID timing of each type carried in CTA data blocks (T7VTDB, T8VTDB,
/// T10VTDB) sits in one data block collection, a CTA extension's or a DisplayID CTA block's:
/// the `index` of its source, counted across the collection's data blocks of the type. A
/// T7VTDB holds one descriptor, and counts whether or not it decodes; a T8VTDB counts each
/// code it reads, a T10VTDB each descriptor.
#[derive(Default)]
struct CtaDisplayIdPositions {
    type_vii: usize,
    #[cfg(any(feature = "alloc", feature = "std"))]
    type_viii: usize,
    #[cfg(any(feature = "alloc", feature = "std"))]
    type_x: usize,
}

/// [`displayid_source`] for a DisplayID timing carried in a CTA data block.
fn cta_displayid_source(
    block: Option<u8>,
    timing: DisplayIdTiming,
    position: &mut usize,
) -> Option<ModeSource> {
    let container = DisplayIdContainer::CtaDataBlock;
    displayid_source(block, container, timing, position, None)
}

/// A T7VTDB's source, counted in `positions`, and that source again when the block marks its
/// timing preferred (`block_data` starts after the extended tag byte): `(source, preferred)`.
/// The caller records `preferred`, in every build, before it decodes the timing, so the bit is
/// recorded whether or not the descriptor decodes.
fn t7vtdb_sources(
    block_data: &[u8],
    block: Option<u8>,
    positions: &mut CtaDisplayIdPositions,
    env: DecodeEnv,
) -> (Option<ModeSource>, Option<ModeSource>) {
    let source = cta_displayid_source(block, DisplayIdTiming::TypeVII, &mut positions.type_vii);
    (
        source,
        source.filter(|_| t7vtdb_is_preferred(block_data, env)),
    )
}

/// The bytes [`Svd221To235::LowSevenBits`] reads by their low seven bits.
const LOW_SEVEN_BITS_BYTES: RangeInclusive<u8> = 221..=235;

/// Bits 6:0 of a Short Video Descriptor byte.
const SVD_LOW_SEVEN_BITS: u8 = 0x7F;

/// The VIC and native flag one Short Video Descriptor declares, read as [`SvdByte`] does.
///
/// A reserved byte is kept as itself, not native: no VIC table lists it, so it holds its
/// place in the list and is reported as a code that names no timing.
fn read_svd(byte: u8, setting: Svd221To235) -> (u8, bool) {
    if setting == Svd221To235::LowSevenBits && LOW_SEVEN_BITS_BYTES.contains(&byte) {
        return (byte & SVD_LOW_SEVEN_BITS, false);
    }
    match SvdByte::from_byte(byte) {
        SvdByte::Vic { vic, native, .. } => (vic, native),
        SvdByte::Reserved(byte) => (byte, false),
    }
}

/// The warning for a Video Data Block byte that takes no position under
/// [`SvdZeroByte::Skipped`], or `None` for a byte that does.
fn skipped_svd(byte: u8, options: DecodeOptions) -> Option<EdidWarning> {
    let skipped = options.svd_zero_byte == SvdZeroByte::Skipped
        && SvdByte::from_byte(byte) == SvdByte::Reserved(SVD_ZERO);
    skipped.then(|| vic_declaration(byte, None).err()).flatten()
}

/// The 00h byte, the reserved byte [`SvdZeroByte`] is about.
const SVD_ZERO: u8 = 0;

/// Decodes a CTA-861 Video Data Block (`tag = 0x02`): a sequence of Short Video Descriptors,
/// one byte each.
///
/// Each mode's source is [`ModeSource::Svd`], its `index` the SVD's position in
/// `cea_caps.vics`; no source without a `block`, or past position 255.
#[cfg(any(feature = "alloc", feature = "std"))]
fn handle_video_data_block(
    block_data: &[u8],
    block: Option<u8>,
    (start, vics): (CtaVicCounts, &mut CtaVicCounts),
    (caps, cea_caps): (&mut DisplayCapabilities, &mut Cea861Capabilities),
    env: DecodeEnv,
) {
    for &byte in block_data {
        if let Some(warning) = skipped_svd(byte, env.options) {
            caps.push_warning(warning);
            continue;
        }
        let (vic, native) = read_svd(byte, env.options.svd_221_to_235);
        let index = start.svds + vics.svds;
        let source = cta_vic_source(block, index, vic, |block, index, vic| ModeSource::Svd {
            block,
            index,
            vic,
        });
        place_vic(&mut cea_caps.vics, index, (vic, native));
        vics.svds += 1;

        match vic_declaration(vic, source) {
            Ok(mode) => caps.push_mode(mode),
            Err(warning) => caps.push_warning(warning),
        }
    }
}

/// The mode a declared VIC names, with the declaration's `source`; for a VIC the table does
/// not list, no mode but [`EdidWarning::UnknownTimingCode`].
fn vic_declaration(vic: u8, source: Option<ModeSource>) -> Result<VideoMode, EdidWarning> {
    match vic_to_mode(vic) {
        Some(mut mode) => {
            mode.source = source;
            Ok(mode)
        }
        None => Err(EdidWarning::UnknownTimingCode {
            code: TimingCode::Vic(Vic::new(u16::from(vic))),
            mode_source: source,
        }),
    }
}

/// The source of a VIC declared at `position` in its list (`vics` or `y420_vics`), built
/// by `variant`: `None` without a `block`, or when `position` does not fit the source's
/// `u8` index.
fn cta_vic_source(
    block: Option<u8>,
    position: usize,
    vic: u8,
    variant: fn(u8, u8, Vic) -> ModeSource,
) -> Option<ModeSource> {
    let index = u8::try_from(position).ok()?;
    Some(variant(block?, index, Vic::new(u16::from(vic))))
}

/// Decodes a CTA-861 Extended Tag Data Block (`tag = 0x07`): the first payload byte is
/// the extended tag, dispatched against the `EXT_TAG_*` constants.
#[cfg(any(feature = "alloc", feature = "std"))]
fn handle_extended_tag_block(
    block_data: &[u8],
    block: Option<u8>,
    (start, vics): (CtaVicCounts, &mut CtaVicCounts),
    positions: &mut CtaDisplayIdPositions,
    caps: &mut DisplayCapabilities,
    cea_caps: &mut Cea861Capabilities,
    env: DecodeEnv,
) {
    match block_data.first().copied() {
        Some(EXT_TAG_VSVDB) => {
            if let Some(b) = parse_vendor_specific_block(&block_data[1..]) {
                cea_caps.vendor_specific_video.push(b);
            }
        }
        Some(EXT_TAG_VSADB) => {
            if let Some(b) = parse_vendor_specific_block(&block_data[1..]) {
                cea_caps.vendor_specific_audio.push(b);
            }
        }
        Some(EXT_TAG_VESA_DDDB) if cea_caps.vesa_display_device.is_none() => {
            cea_caps.vesa_display_device = parse_vesa_display_device(&block_data[1..]);
        }
        Some(EXT_TAG_VTB_EXT) => {
            if let Some(vtb) =
                parse_vtb_ext(&block_data[1..], block, env, &mut |w| caps.push_warning(w))
            {
                for timing in &vtb.timings {
                    caps.push_mode(timing.clone());
                }
                cea_caps.vtb_ext.push(vtb);
            }
        }
        Some(EXT_TAG_VIDEO_CAPABILITY) if cea_caps.video_capability.is_none() => {
            cea_caps.video_capability = parse_video_capability(block_data);
        }
        Some(EXT_TAG_COLORIMETRY) if cea_caps.colorimetry.is_none() => {
            cea_caps.colorimetry = parse_colorimetry(block_data);
        }
        Some(EXT_TAG_HDR_STATIC_METADATA) if cea_caps.hdr_static_metadata.is_none() => {
            cea_caps.hdr_static_metadata =
                parse_hdr_static_metadata(block_data, env.options.hdr_luminance_zero, &mut |w| {
                    caps.push_warning(w)
                });
        }
        Some(EXT_TAG_HDR_DYNAMIC_METADATA) => {
            cea_caps
                .hdr_dynamic_metadata
                .extend(parse_hdr_dynamic_metadata(block_data));
        }
        Some(EXT_TAG_VIDEO_FORMAT_PREFERENCE) if cea_caps.video_format_preferences.is_empty() => {
            cea_caps.video_format_preferences = parse_video_format_preferences(block_data);
        }
        Some(EXT_TAG_Y420_VIDEO) => {
            // Each VIC's index is its position in `y420_vics`, as for an SVD in `vics`.
            for vic in parse_y420_vdb(block_data, env.options) {
                let index = start.y420_vics + vics.y420_vics;
                let source = cta_vic_source(block, index, vic, |block, index, vic| {
                    ModeSource::Y420Vdb { block, index, vic }
                });
                place_vic(&mut cea_caps.y420_vics, index, vic);
                vics.y420_vics += 1;
                match vic_declaration(vic, source) {
                    Ok(mode) => caps.push_mode(mode),
                    Err(warning) => caps.push_warning(warning),
                }
            }
        }
        Some(EXT_TAG_Y420_CAPABILITY_MAP) if cea_caps.y420_capability_map.is_none() => {
            cea_caps.y420_capability_map = Some(parse_y420_capability_map(block_data));
        }
        Some(EXT_TAG_INFOFRAME) => {
            cea_caps
                .infoframe_descriptors
                .extend(parse_infoframe_db(block_data));
        }
        Some(EXT_TAG_ROOM_CONFIGURATION) if cea_caps.room_configuration.is_none() => {
            cea_caps.room_configuration = parse_room_configuration(block_data);
        }
        Some(EXT_TAG_SPEAKER_LOCATION) => {
            cea_caps
                .speaker_locations
                .extend(parse_speaker_location(block_data));
        }
        Some(EXT_TAG_T7VTDB) => {
            let (source, preferred) = t7vtdb_sources(&block_data[1..], block, positions, env);
            if let Some(preferred) = preferred {
                caps.displayid_preferred.push(preferred);
            }
            let warn = &mut |w| caps.push_warning(w);
            if let Some(t7) = parse_t7vtdb(&block_data[1..], source, env, warn) {
                caps.push_mode(t7.mode.clone());
                cea_caps.t7_vtdb.push(t7);
            }
        }
        Some(EXT_TAG_T8VTDB) => {
            let position = &mut positions.type_viii;
            let warn = &mut |w| caps.push_warning(w);
            if let Some(t8) = parse_t8vtdb(&block_data[1..], block, position, warn) {
                for mode in &t8.timings {
                    caps.push_mode(mode.clone());
                }
                cea_caps.t8_vtdb.push(t8);
            }
        }
        Some(EXT_TAG_T10VTDB) => {
            if let Some(t10) = parse_t10vtdb(&block_data[1..]) {
                for entry in &t10.entries {
                    let mut mode =
                        VideoMode::new(entry.width, entry.height, entry.refresh_hz, false);
                    mode.source =
                        cta_displayid_source(block, DisplayIdTiming::TypeX, &mut positions.type_x);
                    caps.push_mode(mode);
                }
                cea_caps.t10_vtdb.push(t10);
            }
        }
        // Counts only at bytes 4–6 of block 1; `process_in_context` reads it there.
        Some(EXT_TAG_HF_EEODB) => {}
        Some(EXT_TAG_HF_SCDB) if cea_caps.hf_scdb.is_none() => {
            cea_caps.hf_scdb = parse_hf_scdb(&block_data[1..]);
        }
        Some(EXT_TAG_HDMI_AUDIO) if cea_caps.hdmi_audio.is_none() => {
            cea_caps.hdmi_audio = Some(parse_hdmi_audio_block(&block_data[1..], &mut |w| {
                caps.push_warning(w)
            }));
        }
        _ => {}
    }
}

/// Extracts video modes from a CTA-861 data block collection into `sink`.
///
/// Allocation-free counterpart to [`parse_cea861_data_block_collection`]: emits
/// [`VideoMode`][crate::VideoMode] entries from VICs and timing data blocks. Reused
/// from both the CEA-861 extension static path and the DisplayID 2.x CTA DisplayID
/// block (tag `0x81`) static path.
///
/// An SVD's or Y420 VDB VIC's index is `start` plus `counts`, the VICs the collections
/// before this one declared that are numbered from the same `start` (see `CtaVicCounts`):
/// its position in `vics` or `y420_vics`, as the alloc pipeline places it; `counts` is
/// advanced by this collection's VICs.
pub(crate) fn cea861_collection_into_sink(
    collection: &[u8],
    block: Option<u8>,
    start: CtaVicCounts,
    counts: &mut CtaVicCounts,
    sink: &mut dyn ModeSink,
    env: DecodeEnv,
) {
    let mut positions = CtaDisplayIdPositions::default();
    let mut i = 0;
    while i < collection.len() {
        let header = collection[i];
        if header == 0 {
            break;
        }

        let tag = (header >> 5) & 0x07;
        let length = (header & 0x1F) as usize;
        i += 1;

        if i + length > collection.len() {
            sink.push_warning(EdidWarning::MalformedDataBlock);
            break;
        }

        let block_data = &collection[i..i + length];

        if tag == 0x02 {
            // Video Data Block: Short Video Descriptors.
            for &byte in block_data {
                if let Some(warning) = skipped_svd(byte, env.options) {
                    sink.push_warning(warning);
                    continue;
                }
                let (vic, _) = read_svd(byte, env.options.svd_221_to_235);
                let index = start.svds + counts.svds;
                let source = cta_vic_source(block, index, vic, |block, index, vic| {
                    ModeSource::Svd { block, index, vic }
                });
                counts.svds += 1;
                match vic_declaration(vic, source) {
                    Ok(mode) => sink.push_mode(mode),
                    Err(warning) => sink.push_warning(warning),
                }
            }
        } else if tag == 0x07 {
            // Without `alloc` no extended-tag timing block is decoded, but a T7VTDB's
            // preferred bit is still recorded.
            #[cfg(not(any(feature = "alloc", feature = "std")))]
            if block_data.first().copied() == Some(EXT_TAG_T7VTDB) {
                let (_, preferred) = t7vtdb_sources(&block_data[1..], block, &mut positions, env);
                if let Some(preferred) = preferred {
                    sink.push_displayid_preferred(preferred);
                }
            }
            // Extended Tag Data Block — mode-producing sub-types.
            #[cfg(any(feature = "alloc", feature = "std"))]
            match block_data.first().copied() {
                Some(EXT_TAG_VTB_EXT) => {
                    let mut found = Vec::new();
                    let vtb = parse_vtb_ext(&block_data[1..], block, env, &mut |w| found.push(w));
                    for w in found {
                        sink.push_warning(w);
                    }
                    if let Some(vtb) = vtb {
                        for timing in vtb.timings {
                            sink.push_mode(timing);
                        }
                    }
                }
                Some(EXT_TAG_Y420_VIDEO) => {
                    for &vic in &parse_y420_vdb(block_data, env.options) {
                        let index = start.y420_vics + counts.y420_vics;
                        let source = cta_vic_source(block, index, vic, |block, index, vic| {
                            ModeSource::Y420Vdb { block, index, vic }
                        });
                        counts.y420_vics += 1;
                        match vic_declaration(vic, source) {
                            Ok(mode) => sink.push_mode(mode),
                            Err(warning) => sink.push_warning(warning),
                        }
                    }
                }
                Some(EXT_TAG_T7VTDB) => {
                    let (source, preferred) =
                        t7vtdb_sources(&block_data[1..], block, &mut positions, env);
                    if let Some(preferred) = preferred {
                        sink.push_displayid_preferred(preferred);
                    }
                    let warn = &mut |w| sink.push_warning(w);
                    if let Some(t7) = parse_t7vtdb(&block_data[1..], source, env, warn) {
                        sink.push_mode(t7.mode);
                    }
                }
                Some(EXT_TAG_T8VTDB) => {
                    let position = &mut positions.type_viii;
                    let warn = &mut |w| sink.push_warning(w);
                    if let Some(t8) = parse_t8vtdb(&block_data[1..], block, position, warn) {
                        for mode in t8.timings {
                            sink.push_mode(mode);
                        }
                    }
                }
                Some(EXT_TAG_T10VTDB) => {
                    if let Some(t10) = parse_t10vtdb(&block_data[1..]) {
                        for entry in &t10.entries {
                            let position = &mut positions.type_x;
                            let mut mode =
                                VideoMode::new(entry.width, entry.height, entry.refresh_hz, false);
                            mode.source =
                                cta_displayid_source(block, DisplayIdTiming::TypeX, position);
                            sink.push_mode(mode);
                        }
                    }
                }
                _ => {}
            }
        }

        i += length;
    }
}

/// A CTA-861 extension block's data block collection: byte 4 up to the DTD offset in byte
/// 2, or to the end of the block when the offset is 0 (no DTDs, so data blocks may fill
/// it); `None` when that leaves nothing. Both pipelines' decoders and the VIC pre-count
/// ([`count_vics`]) read the collection by it.
pub(crate) fn data_block_collection(ext: &[u8; 128]) -> Option<&[u8]> {
    let dtd_offset = ext[2] as usize;
    let collection_end = if dtd_offset == 0 {
        128
    } else {
        dtd_offset.min(128)
    };
    ext.get(4..collection_end).filter(|c| !c.is_empty())
}

/// The VICs a CTA-861 extension block's data block collection declares: its SVDs, and with
/// `alloc` its YCbCr 4:2:0 Video Data Block VICs, counted as the decoders count them (it
/// runs [`cea861_collection_into_sink`] and discards what that decodes).
pub(crate) fn count_vics(ext: &[u8; 128]) -> CtaVicCounts {
    let mut counts = CtaVicCounts::default();
    if let Some(collection) = data_block_collection(ext) {
        let env = DecodeEnv::new(Default::default(), Default::default());
        let start = CtaVicCounts::default();
        cea861_collection_into_sink(collection, None, start, &mut counts, &mut Discard, env);
    }
    counts
}

/// A sink that keeps nothing, for [`count_vics`].
struct Discard;

impl ModeSink for Discard {
    fn push_mode(&mut self, _: VideoMode) {}
    fn push_displayid_preferred(&mut self, _: ModeSource) {}
    fn push_warning(&mut self, _: EdidWarning) {}
}

/// Extracts video modes from a CEA-861 extension block into `sink`.
///
/// Allocation-free counterpart to [`Cea861Handler::process`]: produces
/// [`VideoMode`][crate::VideoMode] entries (SVDs, DTDs, and — in `alloc`/`std` builds —
/// VTB-EXT/T7VTDB/T8VTDB/T10VTDB/Y420 VDB entries) without requiring heap allocation.
pub(crate) fn cea861_process_into_sink(
    ext: &[u8; 128],
    sink: &mut dyn ModeSink,
    block: Option<u8>,
    counts: &mut CtaVicCounts,
    env: DecodeEnv,
) {
    let dtd_offset = ext[2] as usize;
    if let Some(collection) = data_block_collection(ext) {
        let start = CtaVicCounts::default();
        cea861_collection_into_sink(collection, block, start, counts, sink, env);
    }

    // Parse Detailed Timing Descriptors.
    if (4..=110).contains(&dtd_offset) {
        let mut offset = dtd_offset;
        let mut dtd_index: u8 = 0;
        while offset + 18 <= 127 {
            let slot = &ext[offset..offset + 18];
            decode_dtd_slot_into_sink(slot, sink, block, dtd_index, env);
            offset += 18;
            if is_timing_descriptor(slot) {
                dtd_index = dtd_index.saturating_add(1);
            }
        }
    }
}

impl StaticExtensionHandler for Cea861Handler {
    fn tag(&self) -> u8 {
        0x02
    }

    fn process(&self, blocks: &[&[u8; 128]], ctx: &mut StaticContext<'_>) {
        let env = ctx.env();
        let mut counts = ctx.vic_counts();
        for (i, ext) in blocks.iter().enumerate() {
            let block = ctx.block_number(i);
            cea861_process_into_sink(ext, ctx, block, &mut counts.cta_extensions, env);
        }
        ctx.set_vic_counts(counts);
    }
}

/// Pre-built static reference to the built-in CEA-861 handler.
///
/// Suitable for passing to [`parse_edid`][crate::parse_edid] as the `KnownExtensions`
/// argument, and to [`capabilities_from_edid_static`][crate::capabilities_from_edid_static]
/// as a single-element slice.
pub static CEA861_HANDLER: &dyn StaticExtensionHandler = &Cea861Handler;

#[cfg(test)]
mod test_static {
    use super::*;
    use crate::model::extension::StaticExtensionHandler;

    #[test]
    fn test_static_handler_tag() {
        assert_eq!(StaticExtensionHandler::tag(&Cea861Handler), 0x02);
    }

    /// A VIC's source holds its position up to 255, the last a `u8` index holds; past it,
    /// and without a block number, there is no source (the position is not wrapped).
    #[test]
    fn cta_vic_source_has_no_source_past_position_255() {
        let svd = |block, index, vic| ModeSource::Svd { block, index, vic };
        assert_eq!(
            cta_vic_source(Some(1), 255, 16, svd),
            Some(svd(1, 255, Vic::new(16)))
        );
        assert_eq!(cta_vic_source(Some(1), 256, 16, svd), None);
        assert_eq!(cta_vic_source(None, 0, 16, svd), None);
    }
}

#[cfg(test)]
#[cfg(any(feature = "alloc", feature = "std"))]
mod tests {
    use super::*;
    use crate::model::capabilities::{DisplayCapabilities, RefreshRate};
    // Without `std`, `vec!` is not in the prelude.
    #[cfg(feature = "alloc")]
    use alloc::vec;

    #[test]
    fn test_audio_flag() {
        let mut ext = [0u8; 128];
        ext[3] = Cea861Flags::BASIC_AUDIO.bits();

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        assert!(cea.flags.contains(Cea861Flags::BASIC_AUDIO));
    }

    #[test]
    fn test_no_audio_flag() {
        let ext = [0u8; 128];

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        assert!(!cea.flags.contains(Cea861Flags::BASIC_AUDIO));
    }

    #[test]
    fn test_flags_parsing() {
        let flags = Cea861Flags::from_bits_truncate(0xF0);
        assert!(flags.contains(Cea861Flags::UNDERSCAN));
        assert!(flags.contains(Cea861Flags::BASIC_AUDIO));
        assert!(flags.contains(Cea861Flags::YCBCR_444));
        assert!(flags.contains(Cea861Flags::YCBCR_422));
    }

    #[test]
    fn test_malformed_data_block_warns() {
        let mut ext = [0u8; 128];
        // dtd_offset = 10: data block collection occupies bytes 4–9 (6 bytes).
        ext[2] = 10;
        // Write a block header claiming length = 8, which extends past the 6-byte collection.
        // tag = 1 (Audio), length = 8 → header = (1 << 5) | 8 = 0x28
        ext[4] = (1 << 5) | 8;

        let mut caps = DisplayCapabilities::default();
        let mut warnings = Vec::new();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut warnings);

        assert!(
            caps.warnings()
                .iter()
                .any(|w| (**w).downcast_ref::<EdidWarning>()
                    == Some(&EdidWarning::MalformedDataBlock))
        );
    }

    #[test]
    fn test_svd_parsing() {
        let mut ext = [0u8; 128];
        // dtd_offset = 8: data block collection occupies bytes 4–7
        ext[2] = 8;
        ext[3] = Cea861Flags::BASIC_AUDIO.bits();
        // Video Data Block: tag=2 (010), length=3  →  header = (2 << 5) | 3 = 0x43
        ext[4] = (2 << 5) | 3;
        ext[5] = 0x90; // VIC 16, native flag set  (0x80 | 16)
        ext[6] = 0x04; // VIC 4
        ext[7] = 0x01; // VIC 1

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        assert_eq!(cea.vics, vec![(16, true), (4, false), (1, false)]);

        // All three VICs should produce entries in supported_modes
        assert_eq!(caps.supported_modes().len(), 3);
        assert!(caps.supported_modes().iter().any(|m| m.width == 1920
            && m.height == 1080
            && m.refresh_rate == Some(RefreshRate::integral(60))
            && !m.is_interlaced()));
        assert!(caps.supported_modes().iter().any(|m| m.width == 1280
            && m.height == 720
            && m.refresh_rate == Some(RefreshRate::integral(60))));
        assert!(caps.supported_modes().iter().any(|m| m.width == 640
            && m.height == 480
            && m.refresh_rate == Some(RefreshRate::integral(60))));
    }

    #[test]
    fn test_repeated_svds_are_each_kept() {
        // Two SVDs for one VIC are two declarations: each is recorded and each gives a mode.
        let mut ext = [0u8; 128];
        // dtd_offset = 7: collection = ext[4..7] = 3 bytes (1 header + 2 SVDs)
        ext[2] = 7;
        // Video Data Block with two SVDs for the same VIC
        ext[4] = (2 << 5) | 2; // tag=2, length=2
        ext[5] = 0x10; // VIC 16
        ext[6] = 0x90; // VIC 16, native — duplicate

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        // Both SVD bytes are recorded in vics…
        assert_eq!(cea.vics.len(), 2);
        // …and supported_modes has an entry for each.
        assert_eq!(
            caps.supported_modes()
                .iter()
                .filter(|m| m.width == 1920
                    && m.height == 1080
                    && m.refresh_rate == Some(RefreshRate::integral(60)))
                .count(),
            2
        );
    }

    #[test]
    fn test_reserved_svd_bytes_keep_their_place() {
        // 0, 128, 254 and 255 are reserved: each is one descriptor with no mode, so the
        // SVDs after it keep their positions, which the Capability Map's bits count.
        use crate::model::options::DecodeOptions;
        let mut ext = [0u8; 128];
        ext[2] = 12;
        ext[4] = (2 << 5) | 7; // tag=2, length=7
        ext[5..12].copy_from_slice(&[16, 0, 4, 128, 1, 254, 255]);

        let mut caps = DisplayCapabilities::default();
        let ctx = HandlerContext::new(DecodeOptions::new(), &[1]);
        Cea861Handler.process_in_context(&[&ext], &mut caps, &mut Vec::new(), &ctx);

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        let vics: Vec<_> = cea.vics.iter().map(|&(vic, _)| vic).collect();
        assert_eq!(vics, vec![16, 0, 4, 128, 1, 254, 255]);
        assert!(cea.vics.iter().all(|&(_, native)| !native));
        let indices: Vec<_> = caps
            .supported_modes()
            .iter()
            .map(|m| match m.source {
                Some(ModeSource::Svd { index, .. }) => index,
                other => panic!("not an SVD source: {other:?}"),
            })
            .collect();
        assert_eq!(indices, vec![0, 2, 4]);
    }

    /// Builds a minimal valid 18-byte DTD for 2560×1440@144.95Hz into `ext` starting at `offset`.
    ///
    /// Pixel clock = 583.92 MHz → stored as 58392 (little-endian units of 10 kHz).
    /// Htotal = 2720 (active 2560 + blank 160), Vtotal = 1481 (active 1440 + blank 41).
    /// 58392 * 10000 / (2720 * 1481) = 144.95, which is 145 to the nearest hertz.
    fn write_dtd_2560x1440_144(ext: &mut [u8; 128], offset: usize) {
        let clk: u16 = 58392; // 10 kHz units
        ext[offset] = (clk & 0xFF) as u8;
        ext[offset + 1] = (clk >> 8) as u8;
        // hactive=2560, hblank=160
        ext[offset + 2] = (2560 & 0xFF) as u8; // hactive low
        ext[offset + 3] = (160 & 0xFF) as u8; // hblank low
        ext[offset + 4] = ((2560 >> 4) & 0xF0) as u8; // hblank high nibble = 0 (160 < 256)
        // vactive=1440, vblank=41
        ext[offset + 5] = (1440 & 0xFF) as u8; // vactive low
        ext[offset + 6] = (41 & 0xFF) as u8; // vblank low
        ext[offset + 7] = ((1440 >> 4) & 0xF0) as u8; // vblank high nibble = 0 (41 < 256)
        // bytes 8-16: sync/image (leave zero — minimal)
        // byte 17: digital separate sync, both polarities positive
        ext[offset + 17] = 0x1E; // bit4=digital, bit3=separate, bit2=Vpos, bit1=Hpos
    }

    #[test]
    fn test_cea_dtd_parsed() {
        let mut ext = [0u8; 128];
        // No data block collection; DTDs start at offset 4.
        ext[2] = 4; // dtd_offset = 4
        write_dtd_2560x1440_144(&mut ext, 4);

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        assert!(
            caps.supported_modes().iter().any(|m| m.width == 2560
                && m.height == 1440
                && m.refresh_rate.map(RefreshRate::rounded_hz) == Some(145)),
            "2560×1440@145 (144.95 Hz) not found in supported_modes"
        );
    }

    /// Collects what the no-alloc path emits.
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

    fn edid_warnings(caps: &DisplayCapabilities) -> Vec<EdidWarning> {
        caps.iter_warnings()
            .filter_map(|w| w.downcast_ref::<EdidWarning>().copied())
            .collect()
    }

    #[test]
    fn test_cea_dtd_with_borders_warns_in_both_pipelines() {
        let mut ext = [0u8; 128];
        ext[2] = 4;
        write_dtd_2560x1440_144(&mut ext, 4);
        ext[4 + 15] = 8; // 8-pixel horizontal border: blanking 160 − 16 = 144
        let ambiguous = EdidWarning::DtdBordersAmbiguous {
            h_border: 8,
            v_border: 0,
        };

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());
        assert_eq!(edid_warnings(&caps), [ambiguous]);
        assert_eq!(caps.supported_modes()[0].h_blank, Some(144));

        let mut sink = Collect::default();
        cea861_process_into_sink(
            &ext,
            &mut sink,
            Some(1),
            &mut CtaVicCounts::default(),
            DecodeEnv::default(),
        );
        assert_eq!(sink.0, [ambiguous]);
        assert_eq!(sink.1[0].h_blank, Some(144));
    }

    #[test]
    fn test_vtb_ext_dtb_warnings_reach_both_pipelines() {
        // Data block collection with one extended-tag block (VTB-EXT, 0x03): version 1, one
        // Detailed Timing Block (1920×1080, blanking 280, border 4), no CVTs or STs.
        let mut ext = [0u8; 128];
        let payload_len = 1 + 4 + 18; // ext tag + header + DTB
        ext[4] = (7 << 5) | payload_len as u8;
        ext[5] = 0x03;
        ext[6..10].copy_from_slice(&[0x01, 0x01, 0x00, 0x00]);
        ext[10..28].copy_from_slice(&[
            0x02, 0x3A, 0x80, 0x18, 0x71, 0x38, 0x2D, 0x40, 88, 44, 0x45, 0x00, 0, 0, 0, 4, 0, 0x1E,
        ]);
        ext[2] = (4 + 1 + payload_len) as u8; // DTDs (none) start after the collection
        let ambiguous = EdidWarning::DtdBordersAmbiguous {
            h_border: 4,
            v_border: 0,
        };

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());
        assert_eq!(edid_warnings(&caps), [ambiguous]);
        assert!(
            caps.supported_modes()
                .iter()
                .any(|m| m.h_blank == Some(272))
        );

        let mut sink = Collect::default();
        cea861_process_into_sink(
            &ext,
            &mut sink,
            Some(1),
            &mut CtaVicCounts::default(),
            DecodeEnv::default(),
        );
        assert_eq!(sink.0, [ambiguous]);
        assert!(sink.1.iter().any(|m| m.h_blank == Some(272)));
    }

    #[test]
    fn test_cea_dtd_zero_clock_skipped() {
        // A DTD slot whose first two bytes are 0x00 is a monitor descriptor and must be skipped.
        let mut ext = [0u8; 128];
        ext[2] = 4; // dtd_offset = 4 — no data blocks, DTDs start immediately
        // ext[4..22] stays all-zero → zero pixel clock → skipped

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        assert!(caps.supported_modes().is_empty());
    }

    #[test]
    fn test_speaker_allocation_parsed() {
        let mut ext = [0u8; 128];
        // Speaker Allocation Data Block: tag=4, length=3 → header = (4 << 5) | 3 = 0x83
        ext[2] = 8;
        ext[4] = (4 << 5) | 3;
        ext[5] = 0x07; // FL_FR | LFE1 | FC
        ext[6] = 0x00;
        ext[7] = 0x00;

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        let sa = cea.speaker_allocation.unwrap();
        assert!(sa.channels.contains(SpeakerAllocationFlags::FL_FR));
        assert!(sa.channels.contains(SpeakerAllocationFlags::LFE1));
        assert!(sa.channels.contains(SpeakerAllocationFlags::FC));
    }

    #[test]
    fn test_y420_vdb_adds_modes_and_vics() {
        let mut ext = [0u8; 128];
        // Y420 VDB extended block: outer tag=7, length=2 → header = (7 << 5) | 2 = 0xE2
        // payload: extended tag 0x0E, VIC 96 (2160p50)
        ext[2] = 8;
        ext[4] = (7 << 5) | 2;
        ext[5] = 0x0E; // EXT_TAG_Y420_VIDEO
        ext[6] = 96; // VIC 96

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        assert_eq!(cea.y420_vics, vec![96]);
        // VIC 96 = 3840×2160@50Hz — should appear in supported_modes
        assert!(caps.supported_modes().iter().any(|m| m.width == 3840
            && m.height == 2160
            && m.refresh_rate == Some(RefreshRate::integral(50))));
    }

    #[test]
    fn test_svd_bytes_above_192_are_the_vic() {
        // 193 and 219 are VICs, not native VICs 65 and 91; 129 is native VIC 1.
        let mut ext = [0u8; 128];
        ext[2] = 8;
        ext[4] = (2 << 5) | 3; // tag=2, length=3
        ext[5..8].copy_from_slice(&[193, 219, 129]);

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        assert_eq!(cea.vics, vec![(193, false), (219, false), (1, true)]);
        let sizes: Vec<_> = caps
            .supported_modes()
            .iter()
            .map(|m| (m.width, m.height))
            .collect();
        assert_eq!(sizes, vec![(5120, 2160), (4096, 2160), (640, 480)]);
    }

    /// `svd_221_to_235` changes bytes 221–235 and no other, in the Video Data Block and the
    /// YCbCr 4:2:0 Video Data Block, in both pipelines.
    #[test]
    fn test_svd_221_to_235_setting() {
        use crate::model::options::DecodeOptions;
        let mut ext = [0u8; 128];
        ext[0] = 0x02;
        ext[1] = 3;
        ext[2] = 15;
        ext[4] = (2 << 5) | 4;
        ext[5..9].copy_from_slice(&[220, 221, 235, 236]);
        ext[9] = (7 << 5) | 5;
        ext[10..15].copy_from_slice(&[0x0E, 220, 221, 235, 236]);

        for (setting, vics) in [
            (Svd221To235::AsByte, [220, 221, 235, 236]),
            (Svd221To235::LowSevenBits, [220, 93, 107, 236]),
        ] {
            let options = DecodeOptions::new().with_svd_221_to_235(setting);
            let listed: Vec<_> = vics.iter().filter_map(|&vic| vic_to_mode(vic)).collect();
            // Each block's modes: none as the byte, VICs 93 and 107 by the low seven bits.
            let expected = listed.len() * 2;
            assert_eq!(
                listed.len(),
                if setting == Svd221To235::AsByte { 0 } else { 2 }
            );

            let mut caps = DisplayCapabilities::default();
            let ctx = HandlerContext::new(options, &[1]);
            Cea861Handler.process_in_context(&[&ext], &mut caps, &mut Vec::new(), &ctx);
            let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
            assert_eq!(cea.vics, vics.map(|vic| (vic, false)));
            assert_eq!(cea.y420_vics, vics);
            assert_eq!(caps.supported_modes().len(), expected);

            let mut sink = Collect::default();
            let mut counts = CtaVicCounts::default();
            let env = DecodeEnv {
                options,
                ..DecodeEnv::default()
            };
            cea861_process_into_sink(&ext, &mut sink, Some(1), &mut counts, env);
            assert_eq!(sink.1.len(), expected);
        }
    }

    /// `hdr_luminance_zero` reaches the HDR static metadata block from the caller's options.
    #[test]
    fn test_hdr_luminance_zero_setting() {
        use crate::model::options::{DecodeOptions, HdrLuminanceZero};
        let mut ext = [0u8; 128];
        ext[0] = 0x02;
        ext[1] = 3;
        ext[2] = 11;
        // Extended tag block of 6 bytes: HDR static metadata, PQ, type 1, three zeros.
        ext[4..11].copy_from_slice(&[(7 << 5) | 6, 0x06, 0x04, 0x01, 0, 0, 0]);

        for (setting, luminance, minimum) in [
            (HdrLuminanceZero::NotIndicated, None, None),
            (HdrLuminanceZero::ByFormula, Some(50.0), Some(0.0)),
        ] {
            let options = DecodeOptions::new().with_hdr_luminance_zero(setting);
            let mut caps = DisplayCapabilities::default();
            let ctx = HandlerContext::new(options, &[1]);
            Cea861Handler.process_in_context(&[&ext], &mut caps, &mut Vec::new(), &ctx);

            let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
            let hdr = cea.hdr_static_metadata.as_ref().unwrap();
            assert_eq!(hdr.max_luminance, luminance);
            assert_eq!(hdr.max_fall, luminance);
            assert_eq!(hdr.min_luminance, minimum);
        }
    }

    /// Of two HDR static metadata blocks, the first is read.
    #[test]
    fn test_first_hdr_static_metadata_block_wins() {
        let mut ext = [0u8; 128];
        ext[0] = 0x02;
        ext[1] = 3;
        ext[2] = 18;
        // Two blocks of 6 bytes: a maximum of 400 cd/m², then one of 200.
        ext[4..11].copy_from_slice(&[(7 << 5) | 6, 0x06, 0x04, 0x01, 96, 0, 0]);
        ext[11..18].copy_from_slice(&[(7 << 5) | 6, 0x06, 0x04, 0x01, 64, 0, 0]);

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        let hdr = cea.hdr_static_metadata.as_ref().unwrap();
        assert_eq!(hdr.max_luminance, Some(400.0));
    }

    #[test]
    fn test_hdr_minimum_without_a_maximum_reaches_the_warnings() {
        let mut ext = [0u8; 128];
        ext[0] = 0x02;
        ext[1] = 3;
        ext[2] = 11;
        // A maximum of 0 and a minimum of 128.
        ext[4..11].copy_from_slice(&[(7 << 5) | 6, 0x06, 0x04, 0x01, 0, 96, 128]);

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        assert_eq!(
            edid_warnings(&caps),
            [EdidWarning::HdrMinLuminanceWithoutMax]
        );
    }

    /// `y420_vdb_native_svd` changes bytes 129–192 of the YCbCr 4:2:0 Video Data Block and
    /// no other, in both pipelines; the Video Data Block reads them natively either way.
    #[test]
    fn test_y420_vdb_native_svd_setting() {
        use crate::model::options::{DecodeOptions, Y420VdbNativeSvd};
        let mut ext = [0u8; 128];
        ext[0] = 0x02;
        ext[1] = 3;
        ext[2] = 13;
        ext[4] = (2 << 5) | 1;
        ext[5] = 129;
        ext[6] = (7 << 5) | 5;
        ext[7..12].copy_from_slice(&[0x0E, 129, 192, 96, 193]);

        for (setting, y420_vics) in [
            (Y420VdbNativeSvd::Read, [1, 64, 96, 193]),
            (Y420VdbNativeSvd::Invalid, [129, 192, 96, 193]),
        ] {
            let options = DecodeOptions::new().with_y420_vdb_native_svd(setting);
            // The VDB's one mode, and one for each 4:2:0 VIC the table lists.
            let expected = 1 + y420_vics.iter().filter_map(|&v| vic_to_mode(v)).count();
            assert_eq!(
                expected,
                if setting == Y420VdbNativeSvd::Read {
                    5
                } else {
                    3
                }
            );

            let mut caps = DisplayCapabilities::default();
            let ctx = HandlerContext::new(options, &[1]);
            Cea861Handler.process_in_context(&[&ext], &mut caps, &mut Vec::new(), &ctx);
            let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
            assert_eq!(cea.vics, vec![(1, true)]);
            assert_eq!(cea.y420_vics, y420_vics);
            assert_eq!(caps.supported_modes().len(), expected);

            let mut sink = Collect::default();
            let mut counts = CtaVicCounts::default();
            let env = DecodeEnv {
                options,
                ..DecodeEnv::default()
            };
            cea861_process_into_sink(&ext, &mut sink, Some(1), &mut counts, env);
            assert_eq!(sink.1.len(), expected);
        }
    }

    /// A VIC the table does not list gives no mode and an `UnknownTimingCode` warning with
    /// its source, in both pipelines, and keeps its entry in `vics`, so the next SVD's index
    /// counts it.
    #[test]
    fn unknown_vics_warn_and_keep_their_place() {
        use crate::alloc::string::ToString;
        use crate::model::options::DecodeOptions;
        let mut ext = [0u8; 128];
        ext[0] = 0x02;
        ext[1] = 3;
        ext[2] = 13;
        // SVDs: VIC 16, the reserved bytes 128 and 255, then VIC 4.
        ext[4] = (2 << 5) | 4;
        ext[5..9].copy_from_slice(&[16, 0x80, 0xFF, 4]);
        // YCbCr 4:2:0 Video Data Block: the reserved bytes 128 and 254.
        ext[9] = (7 << 5) | 3;
        ext[10..13].copy_from_slice(&[0x0E, 0x80, 0xFE]);

        let svd = |index, vic| ModeSource::Svd {
            block: 1,
            index,
            vic: Vic::new(vic),
        };
        let unknown = |source: ModeSource| EdidWarning::UnknownTimingCode {
            code: TimingCode::Vic(source.vic().unwrap()),
            mode_source: Some(source),
        };
        let y420 = |index, vic| ModeSource::Y420Vdb {
            block: 1,
            index,
            vic: Vic::new(vic),
        };
        let warnings = [
            unknown(svd(1, 128)),
            unknown(svd(2, 255)),
            unknown(y420(0, 128)),
            unknown(y420(1, 254)),
        ];
        let sources = [Some(svd(0, 16)), Some(svd(3, 4))];

        let mut caps = DisplayCapabilities::default();
        let ctx = HandlerContext::new(DecodeOptions::new(), &[1]);
        Cea861Handler.process_in_context(&[&ext], &mut caps, &mut Vec::new(), &ctx);
        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        assert_eq!(
            cea.vics,
            vec![(16, false), (128, false), (255, false), (4, false)]
        );
        assert_eq!(cea.y420_vics, vec![128, 254]);
        assert_eq!(edid_warnings(&caps), warnings);
        assert!(caps.supported_modes().iter().map(|m| m.source).eq(sources));

        let mut sink = Collect::default();
        let mut counts = CtaVicCounts::default();
        cea861_process_into_sink(&ext, &mut sink, Some(1), &mut counts, DecodeEnv::default());
        assert_eq!(sink.0, warnings);
        assert!(sink.1.iter().map(|m| m.source).eq(sources));

        assert_eq!(
            warnings[0].to_string(),
            "block 1, SVD 2 (VIC 128) names no known timing; no mode decoded"
        );
        let without_block = EdidWarning::UnknownTimingCode {
            code: TimingCode::Vic(Vic::new(0)),
            mode_source: None,
        };
        assert_eq!(
            without_block.to_string(),
            "VIC 0 names no known timing; no mode decoded"
        );
    }

    #[test]
    fn test_y420_capability_map_stored() {
        let mut ext = [0u8; 128];
        // Y420 Capability Map: outer tag=7, length=2 → 0xE2; ext tag 0x0F, bitmap 0b00000101
        ext[2] = 8;
        ext[4] = (7 << 5) | 2;
        ext[5] = 0x0F; // EXT_TAG_Y420_CAPABILITY_MAP
        ext[6] = 0b0000_0101;

        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());

        let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
        assert_eq!(cea.y420_capability_map, Some(vec![0b0000_0101]));
    }

    /// A Capability Map with no bitmap is recorded, as apart from no block; of two blocks
    /// the first is kept, also when it is the empty one.
    #[test]
    fn test_y420_capability_map_without_a_bitmap_is_stored() {
        let map_of = |collection: &[u8]| {
            let mut ext = [0u8; 128];
            ext[2] = 4 + collection.len() as u8;
            ext[4..4 + collection.len()].copy_from_slice(collection);
            let mut caps = DisplayCapabilities::default();
            ExtensionHandler::process(&Cea861Handler, &[&ext], &mut caps, &mut Vec::new());
            let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
            cea.y420_capability_map.clone()
        };
        let empty = [(7 << 5) | 1, 0x0F];
        assert_eq!(map_of(&empty), Some(vec![]));
        assert_eq!(map_of(&[]), None);
        assert_eq!(
            map_of(&[empty[0], empty[1], (7 << 5) | 2, 0x0F, 0b1]),
            Some(vec![])
        );
    }

    /// An extension block whose data block collection is one HDMI Audio Data Block with
    /// `payload` after the extended tag.
    fn ext_with_hdmi_audio(payload: &[u8]) -> [u8; 128] {
        let mut ext = [0u8; 128];
        ext[4] = (7 << 5) | (1 + payload.len()) as u8;
        ext[5] = 0x12; // EXT_TAG_HDMI_AUDIO
        ext[6..6 + payload.len()].copy_from_slice(payload);
        ext[2] = (6 + payload.len()) as u8;
        ext
    }

    fn hdmi_audio(ext: &[u8; 128]) -> (HdmiAudioBlock, Vec<EdidWarning>) {
        let mut caps = DisplayCapabilities::default();
        ExtensionHandler::process(&Cea861Handler, &[ext], &mut caps, &mut Vec::new());
        let block = caps
            .get_extension_data::<Cea861Capabilities>(0x02)
            .unwrap()
            .hdmi_audio
            .clone()
            .unwrap();
        (block, edid_warnings(&caps))
    }

    #[test]
    fn test_hdmi_audio_block_multi_stream_and_3d_audio() {
        // Byte 0: max streams − 1 = 1, MS NonMixed. Byte 1: one 3D audio descriptor.
        // 3D descriptor: L-PCM (1), 10 channels (9), 48 + 96 kHz, 16 + 24 bit.
        // Speaker allocation: FL/FR + FC, layout 22.2 (2 << 4).
        let ext = ext_with_hdmi_audio(&[
            0x05, 0x01, // header bytes
            0x01, 0x09, 0x14, 0x05, // 3D audio descriptor
            0x05, 0x00, 0x00, 0x20, // 3D speaker allocation
        ]);
        let (block, warnings) = hdmi_audio(&ext);
        assert!(warnings.is_empty());
        assert_eq!((block.max_streams, block.ms_non_mixed), (2, true));
        assert!(block.multi_stream());
        let d = &block.audio_3d_descriptors[..];
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].format, d[0].max_channels), (AudioFormat::Lpcm, 10));
        assert_eq!(
            d[0].sample_rates,
            AudioSampleRates::HZ_48000 | AudioSampleRates::HZ_96000
        );
        assert_eq!(
            d[0].format_info,
            AudioFormatInfo::Lpcm {
                depth_16: true,
                depth_20: false,
                depth_24: true
            }
        );
        let sa = block.speaker_allocation_3d.unwrap();
        assert_eq!(sa.channels, display_types::cea861::Audio3dChannels::Ch22_2);
        assert_eq!(
            sa.speakers.channels,
            SpeakerAllocationFlags::FL_FR | SpeakerAllocationFlags::FC
        );
    }

    #[test]
    fn test_hdmi_audio_block_single_stream_no_3d() {
        let (block, warnings) = hdmi_audio(&ext_with_hdmi_audio(&[0x00, 0x00]));
        assert!(warnings.is_empty());
        assert_eq!(block.max_streams, 1);
        assert!(!block.multi_stream());
        assert!(block.audio_3d_descriptors.is_empty());
        assert!(block.speaker_allocation_3d.is_none());
        // A block with only the first byte is valid too.
        let (block, _) = hdmi_audio(&ext_with_hdmi_audio(&[0x03]));
        assert_eq!(block.max_streams, 4);
    }

    #[test]
    fn test_hdmi_audio_block_warnings() {
        // MS NonMixed with a single stream.
        let (_, w) = hdmi_audio(&ext_with_hdmi_audio(&[0x04, 0x00]));
        assert_eq!(w, [EdidWarning::HdmiAudioNonMixedWithoutMultiStream]);
        // Two descriptors claimed, room for one plus nothing: none taken.
        let (block, w) = hdmi_audio(&ext_with_hdmi_audio(&[0x00, 0x02, 0x01, 0x01, 0x04, 0x01]));
        assert!(block.audio_3d_descriptors.is_empty());
        assert_eq!(
            w,
            [EdidWarning::HdmiAudio3dDescriptorsExceedBlock {
                claimed: 2,
                available_bytes: 4
            }]
        );
        // A 3D descriptor in AC-3 (2): skipped; the L-PCM one is kept.
        let (block, w) = hdmi_audio(&ext_with_hdmi_audio(&[
            0x00, 0x02, 0x02, 0x05, 0x04, 0x00, 0x01, 0x01, 0x04, 0x01, 0x01, 0x00, 0x00, 0x10,
        ]));
        assert_eq!(w, [EdidWarning::HdmiAudio3dUnsupportedFormat { code: 2 }]);
        assert_eq!(block.audio_3d_descriptors.len(), 1);
        assert_eq!(
            block.speaker_allocation_3d.map(|a| a.channels),
            Some(display_types::cea861::Audio3dChannels::Ch10_2)
        );
    }
}
