//! PIAF — a Rust library for reading and interpreting EDID display capability data.
//!
//! The core pipeline is:
//!
//! 1. [`parse_edid`] — validate and decode raw bytes into [`ParsedEdidRef`] (zero-copy).
//! 2. [`capabilities_from_edid`] — run extension handlers to produce [`DisplayCapabilities`].
//!
//! The bytes are the caller's to obtain: piaf does no I/O. To read them from a sink over DDC,
//! [`read::EdidReadPlan`] says which block to read next and at which E-DDC segment and
//! offset, sized by the rule [`parse_edid`] uses ([`ExtensionCount`]).
//!
//! # Decoding philosophy
//!
//! PIAF decodes everything a standard defines. No field is omitted because it appears
//! obscure or unlikely to be needed — that judgement belongs to the consumer. [`Option`]
//! fields communicate presence or absence in the source data, not relative importance.
//!
//! # Quick start
//!
//! ```no_run
//! # #[cfg(feature = "alloc")] {
//! use piaf::{parse_edid, capabilities_from_edid, ExtensionLibrary};
//!
//! let bytes = std::fs::read("/sys/class/drm/card0-HDMI-A-1/edid").unwrap();
//! let library = ExtensionLibrary::with_standard_handlers();
//! let parsed = parse_edid(&bytes, &library).unwrap();
//! let caps = capabilities_from_edid(&parsed, &library);
//! println!("{:?}", caps.display_name);
//! # }
//! ```
#![no_std]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
// In a bare no_std build (no alloc, no std) the handler layer is absent, so the
// pub(crate) decode functions on model types appear unused. They are intentionally
// kept available for consumers who want to call them directly without the handler
// pipeline, so we suppress the warning rather than gating the items away.
#![cfg_attr(
    not(any(feature = "alloc", feature = "std")),
    allow(dead_code, unused_imports)
)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

/// Types for the EDID data model.
pub mod model;
#[cfg(any(feature = "alloc", feature = "std"))]
pub use model::ExtensionData;
#[cfg(any(feature = "alloc", feature = "std"))]
pub use model::ParseWarning;
pub use model::{
    AnalogColorType, AnalogInterfaceSubtype, AnalogSyncLevel, BacklightType, Chromaticity,
    ChromaticityPoint, ColorBitDepth, ColorManagementData, CustomColorSpaceEotfCombo,
    Cvt3ByteCodes, Cvt3ByteUnused, CvtAlgorithm, CvtAspectRatio, CvtAspectRatios, CvtScaling,
    CvtSupportParams, DataEnableSettings, DcmChannel, DecodeOptions, DigitalColorEncoding,
    DisplayCapabilities, DisplayFeatureFlags, DisplayGamma, DisplayIdInterface,
    DisplayIdInterlacePolicy, DisplayIdInterlaceReading, DisplayIdShortPreferred,
    DisplayIdStereoInterface, DisplayIdTiledTopology, DisplayIdTypeIBit7, DisplayIdTypeViiBit7,
    DisplayInterfaceFeatures, DisplayInterfaceType, DisplayTechnology, DtdAspectImageSize,
    DtdBorderPolicy, DtdBorderReading, DtdInterlacePolicy, DtdInterlaceReading,
    DualInterfaceMirroring, EdidError, EdidFacts, EdidSource, EdidVersion, EdidWarning,
    Established1152x870, EstablishedIiiVersion, EstablishedInterlaced, EstablishedNonDmt,
    ExtensionLibrary, ExtensionMetadata, ExtensionTagRegistry, FieldRule, GtfSecondaryParams,
    HdrLuminanceZero, InterfaceColorDepths, InterfaceContentProtection,
    InterfaceContentProtectionField, InterlaceDecoding, InterlaceReading, InterlacedRateHalfLine,
    KnownExtensions, LvdsAttributes, MAX_STATIC_WARNINGS, ManufactureDate, ManufacturerId,
    ModeSink, ModeSource, MonitorString, NotAManufacturerId, OperatingMode, OrderMismatch,
    OrderedSink, ParsedEdidRef, PhysicalOrientation, PowerSequencing, RangeLimitFfPixelClock,
    RangeLimitInvertedRange, RangeLimitLoneMinOffset, RangeLimitOffsets, RangeLimitZeroPixelClock,
    RangeLimitZeroRate, RefreshRate, RotationCapability, Scan, ScanDirection, ScreenSize,
    SpreadSpectrumType, StackedFrameViews, Standard248Pixels, Standard256Pixels,
    StandardAsciiSpaces, StandardAspect00, StandardDmtMatch, StaticContext,
    StaticDisplayCapabilities, StaticExtensionHandler, StereoBlocks, StereoDualInterfaceEye,
    StereoEye, StereoMode, StereoReservedCodeType, StereoStackedFrame, StereoTimingCode,
    StereoTimingCodeType, StereoTimingCodes, StereoTimingScope, StereoViewingMethod,
    SubpixelLayout, Svd221To235, SvdZeroByte, SyncDefinition, T7vtdbBit7, TileBezelInfo,
    TileTopologyBehavior, TimingFormula, TransferPointEncoding, TypeIiiInterlace, TypeIiiRate,
    TypeIiiRatePolicy, TypeIxStereoMode, TypeViiAspectCode8, Vic39Dtd, VideoInputFlags,
    VideoInterface, VideoMode, WhitePoint, Y420VdbNativeSvd, ZeroPixelLocation,
};
// `ModeSource`'s parts, from display-types.
pub use model::{
    BaseTimingBits, CvtRate, CvtRates, DescriptorPlace, DisplayIdContainer, DisplayIdTiming, DmtId,
    DtdArea, EstablishedIiiTiming, EstablishedIiiTimings, EstablishedTiming, EstablishedTimings,
    HdmiVic, TimingCode, Vic,
};
// The orders a mode list is kept in, from display-types: a pipeline's `order` parameter, the
// `OrderKind` its output records, and `sort_modes` to derive another order from the list.
pub use display_types::{
    DetailOrder, EEdidOrder, ListOrder, ModeOrder, OrderKind, PolicyName, sort_modes,
};
// Grouping the declarations into modes, from display-types: the match rules `mode_groups`
// takes on both outputs, and the groups it returns.
pub use display_types::{
    ExactTiming, GroupSlot, GroupStorage, Groups, MatchKind, ModeGroup, ModeGroups, ModeMatch,
    ModeMatchExt, TimingFields, group_modes,
};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use model::{DisplayIdTransferCharacteristic, TransferCurve};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use model::{ExtensionHandler, HandlerContext};

/// EDID byte-level parser.
pub mod parser;
#[cfg(any(feature = "alloc", feature = "std"))]
pub use model::ParsedEdid;
#[cfg(any(feature = "alloc", feature = "std"))]
pub use parser::parse_edid_owned;
pub use parser::{ExtensionCount, hf_eeodb_extension_count, parse_edid};

pub mod read;

/// Capability extraction from a parsed EDID ([`EdidSource`]).
pub mod capabilities;
pub use capabilities::{Audio3dChannels, Audio3dSpeakerAllocation, Cea861Flags};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use capabilities::{
    AudioFormat, AudioFormatInfo, AudioSampleRates, Cea861Capabilities, ColorimetryBlock,
    ColorimetryFlags, ContentTypes, DtcPointEncoding, HdmiAudioBlock, HdmiDscMaxSlices,
    HdmiForumDsc, HdmiForumFrl, HdmiForumSinkCap, HdmiVsdb, HdmiVsdbFlags,
    HdrDynamicMetadataDescriptor, HdrEotf, HdrStaticMetadata, InfoFrameDescriptor,
    RoomConfigurationBlock, ShortAudioDescriptor, SpeakerAllocation, SpeakerAllocationFlags,
    SpeakerAllocationFlags2, SpeakerAllocationFlags3, SpeakerLocationEntry, T7VtdbBlock,
    T8VtdbBlock, T10VtdbBlock, T10VtdbEntry, VendorSpecificBlock, VesaDisplayDeviceBlock,
    VesaTransferCharacteristic, VideoCapability, VideoCapabilityFlags, VtbExtBlock, infoframe_type,
};
pub use capabilities::{
    CEA861_HANDLER, Cea861Handler, DISPLAYID_HANDLER, DisplayIdHandler, STANDARD_HANDLERS,
};
#[cfg(any(feature = "alloc", feature = "std"))]
pub use capabilities::{DisplayIdCapabilities, DisplayIdImageSize, ImageSizeUnit};
pub use capabilities::{capabilities_from_edid, capabilities_from_edid_with_options, edid_facts};
pub use capabilities::{capabilities_from_edid_static, capabilities_from_edid_static_with_options};

// Compiles and runs the README's examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

#[cfg(test)]
mod tests {
    /// display-types has these types in every build, so their paths here do too.
    #[test]
    fn audio_3d_types_are_named_in_every_build() {
        fn named(_: Option<crate::Audio3dChannels>, _: Option<crate::Audio3dSpeakerAllocation>) {}
        named(None, None);
    }

    /// The types of `HdmiVsdb::content_types` and of `ManufacturerId`'s `TryFrom` error.
    #[test]
    fn the_types_behind_re_exported_ones_are_named_too() {
        fn named(_: Option<crate::NotAManufacturerId>) {}
        named(None);
        #[cfg(any(feature = "alloc", feature = "std"))]
        {
            fn content(_: Option<crate::ContentTypes>) {}
            content(None);
        }
    }
}
