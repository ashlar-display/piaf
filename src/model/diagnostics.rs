#[cfg(any(feature = "alloc", feature = "std"))]
pub use display_types::ParseWarning;
use display_types::{ModeSource, TimingCode};

/// A non-fatal condition encountered while parsing or processing an EDID block.
///
/// The parser's warnings are this enum directly, in every build: see
/// [`ParsedEdidRef::warnings`][crate::ParsedEdidRef::warnings], and with `alloc`,
/// `ParsedEdid::warnings`. So are the warnings of
/// [`StaticDisplayCapabilities`][crate::StaticDisplayCapabilities]. In
/// `DisplayCapabilities::warnings` (`alloc`/`std`) each entry is a `ParseWarning`; use
/// `downcast_ref` to recover the concrete type.
#[non_exhaustive]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EdidWarning {
    /// An extension block with an unrecognised tag was encountered.
    /// The inner value is the tag byte.
    #[error("unknown extension block tag: {0:#04x}")]
    UnknownExtension(u8),
    /// A 18-byte descriptor could not be decoded.
    #[error("descriptor could not be parsed")]
    DescriptorParseFailed,
    /// The manufacturer ID bytes do not encode a valid PNP ID.
    ///
    /// Each of the three 5-bit fields must be in the range 1–26 (A–Z). Values of 0 or
    /// 27–31 indicate a corrupted or unprogrammed EEPROM.
    /// [`DisplayCapabilities::manufacturer`][crate::DisplayCapabilities::manufacturer]
    /// is left as `None`.
    #[error("manufacturer ID bytes do not encode a valid PNP ID")]
    InvalidManufacturerId,
    /// A data block inside an extension block declared a length that extends past the
    /// end of the data block collection. Remaining data blocks in the collection are skipped.
    #[error("data block length exceeds collection boundary")]
    MalformedDataBlock,
    /// A Detailed Timing Descriptor slot was skipped because the byte slice passed to the
    /// decoder was shorter than the required 18 bytes.
    ///
    /// This indicates a malformed extension block that claimed to contain a DTD but did
    /// not supply enough data.
    #[error("DTD slot skipped: slice is shorter than the required 18 bytes")]
    DtdSlotTooShort,
    /// A Detailed Timing Descriptor slot was skipped because its refresh rate is
    /// implausible: more than 65 535 Hz (whole hertz), or a fraction that does not fit a
    /// [`RefreshRate`][crate::RefreshRate].
    ///
    /// This indicates a malformed or corrupted EDID: a real timing's pixel clock is at most
    /// a few hundred MHz, over millions of pixels per frame.
    #[error("DTD slot skipped: refresh rate above 65535 Hz or not representable")]
    DtdPixelClockOverflow,
    /// A Detailed Timing Descriptor has non-zero borders, which EDID versions read
    /// differently, and the caller did not settle the reading. The mode is kept.
    ///
    /// EDID 1.3 §3.12 counts the borders in the horizontal and vertical blanking; EDID 1.4
    /// §3.12 does not. EDIDs in practice follow 1.3 (as edid-decode observes), and piaf
    /// reads them that way: the line total is active + blanking, and
    /// [`VideoMode::h_blank`][crate::VideoMode::h_blank] is the blanking minus both
    /// borders. Under the 1.4 reading the blanking would be 2 × `h_border` larger, and the
    /// refresh rate lower, at the same pixel clock. When the 1.3 reading leaves less than
    /// the front porch and sync pulse, `h_blank` is left `None` and
    /// [`DtdBlankingInconsistent`][EdidWarning::DtdBlankingInconsistent] follows.
    ///
    /// Not emitted when the caller settles the reading with
    /// [`DtdBorderPolicy::Fixed`][crate::DtdBorderPolicy::Fixed].
    #[error(
        "DTD has non-zero borders ({h_border} pixels, {v_border} lines); its blanking is read as including them (EDID 1.3)"
    )]
    DtdBordersAmbiguous {
        /// Horizontal border on each side, in pixels (byte 15).
        h_border: u8,
        /// Vertical border on each side, in lines (byte 16).
        v_border: u8,
    },
    /// A Detailed Timing Descriptor's horizontal blanking, as read with respect to its
    /// borders, is smaller than its front porch plus sync pulse: that reading is impossible.
    /// The mode is kept with [`VideoMode::h_blank`][crate::VideoMode::h_blank] left `None`.
    ///
    /// The reading is EDID 1.3 (the blanking less both borders) unless the caller fixed
    /// another with [`DtdBorderPolicy::Fixed`][crate::DtdBorderPolicy::Fixed]; the mode's
    /// [`dtd_border_reading`][crate::VideoMode::dtd_border_reading] records a fixed one.
    /// Without borders, or under EDID 1.4 (`h_blank` = `blanking`), the descriptor is
    /// malformed. Under an unsettled 1.3 reading with borders, the 1.4 reading may still
    /// hold; piaf does not switch to it, because the refresh rate and the mode's identity
    /// depend on the reading too. A caller can fix the 1.4 reading and decode again.
    #[error(
        "DTD blanking {blanking} with borders {h_border} cannot hold front porch {h_front_porch} and sync {h_sync_width} under the reading taken; h_blank left unset"
    )]
    DtdBlankingInconsistent {
        /// Horizontal blanking as stored in the descriptor, in pixels.
        blanking: u16,
        /// Horizontal border on each side, in pixels.
        h_border: u8,
        /// Horizontal front porch, in pixels.
        h_front_porch: u16,
        /// Horizontal sync pulse width, in pixels.
        h_sync_width: u16,
    },
    /// A Detailed Timing Descriptor slot was skipped because it has a pixel clock (so it
    /// is a timing, not a display descriptor) but a zero active area or blanking, which no
    /// timing can have. The raw values are kept.
    ///
    /// If it is the preferred timing, `preferred_timing` is `None` while
    /// `preferred_image_size_mm` may still hold the descriptor's size.
    #[error(
        "DTD slot skipped: active {h_active}×{v_active} with blanking {h_blank}×{v_blank} cannot be a timing"
    )]
    DtdGeometryInvalid {
        /// Horizontal active pixels as stored.
        h_active: u16,
        /// Horizontal blanking as stored, in pixels.
        h_blank: u16,
        /// Vertical active lines as stored.
        v_active: u16,
        /// Vertical blanking as stored, in lines.
        v_blank: u16,
    },
    /// The EDID has a preferred timing, but the base block's first descriptor slot does not
    /// hold a timing (edid-decode and libdisplay-info both flag this).
    ///
    /// The preferred timing belongs in the first slot. piaf still takes the base block's
    /// first timing descriptor as the preferred timing, as edid-decode does. Linux's DRM does
    /// too, but goes on to the first timing of a CTA-861 or VTB-EXT block when the base block
    /// has no decodable one; piaf does not, as extension blocks never fill the preferred
    /// timing.
    #[error("preferred timing is not in the base block's first descriptor slot")]
    PreferredTimingNotInFirstSlot {
        /// The slot (1–3) of the base block's first timing descriptor, now the preferred
        /// timing; `None` when the base block holds no timing descriptor.
        timing_slot: Option<u8>,
    },
    /// The preferred timing's image size does not have the shape of its pixels: the size
    /// expected from one side and the pixel aspect ratio differs from the other side by
    /// more than 10 mm (edid-decode's check and tolerance). Not checked below 100 × 100 mm.
    ///
    /// Carries the declared size and the size that would match the pixels; which is right
    /// (non-square pixels, or a wrong size) is the caller's call.
    #[error(
        "preferred timing's image size {width_mm}×{height_mm} mm does not match its pixel shape (expected {expected_width_mm}×{expected_height_mm} mm)"
    )]
    PreferredImageSizeShapeMismatch {
        /// Declared image width, in millimetres.
        width_mm: u16,
        /// Declared image height, in millimetres.
        height_mm: u16,
        /// Width matching the pixel aspect ratio, in millimetres (one side is kept).
        expected_width_mm: u32,
        /// Height matching the pixel aspect ratio, in millimetres (one side is kept).
        expected_height_mm: u32,
    },
    /// An EDID 1.3 base block has the preferred-timing feature bit (byte `0x18`, bit 1)
    /// clear, which EDID 1.3 requires to be set (edid-decode flags this).
    ///
    /// piaf reports no preferred timing, as the bit says; the base block's timings are
    /// still decoded as modes.
    #[error("EDID 1.3 base block without the preferred-timing feature bit")]
    PreferredTimingBitClear,
    /// An HDMI Audio Data Block declares MS NonMixed support with a maximum stream count of
    /// one (edid-decode and libdisplay-info both flag this). The flag is kept as declared.
    #[error("HDMI Audio Data Block: MS NonMixed support declared with a single stream")]
    HdmiAudioNonMixedWithoutMultiStream,
    /// An HDMI Audio Data Block claims more 3D audio descriptors (plus the speaker
    /// allocation that follows them, 4 bytes each) than it holds; none are taken.
    #[error(
        "HDMI Audio Data Block claims {claimed} 3D audio descriptors, but holds only {available_bytes} bytes for them"
    )]
    HdmiAudio3dDescriptorsExceedBlock {
        /// The number of 3D audio descriptors claimed (byte 2, bits 2:0).
        claimed: u8,
        /// The bytes left in the block for descriptors.
        available_bytes: u8,
    },
    /// An HDMI 3D Audio Descriptor has a format other than L-PCM or One Bit Audio, the
    /// only two it may carry; the descriptor is skipped.
    #[error("HDMI 3D Audio Descriptor with unsupported format code {code}; skipped")]
    HdmiAudio3dUnsupportedFormat {
        /// The audio format code (byte 0, bits 3:0).
        code: u8,
    },
    /// A DisplayID extension block carries an unrecognised version byte.
    ///
    /// The inner value is the version byte found at offset 1 of the extension block.
    /// The block is skipped; other extension blocks are processed normally.
    #[error("unrecognised DisplayID version: {0:#04x}")]
    DisplayIdVersionUnknown(u8),
    /// The extension count declared in a DisplayID section header does not match the
    /// number of `0x70`-tagged blocks actually present in the EDID stream.
    ///
    /// The DisplayID section is processed with whichever fragments are available.
    #[error(
        "DisplayID extension count mismatch: header declares {declared} continuation block(s), \
         found {found}"
    )]
    DisplayIdExtensionCountMismatch {
        /// Extension count as declared in the DisplayID section header.
        declared: u8,
        /// Actual number of continuation blocks found (i.e. `total 0x70 blocks − 1`).
        found: u8,
    },
    /// The DisplayID section checksum byte does not make the section sum to zero.
    ///
    /// The checksum covers the three-byte section header plus all data block bytes; the byte
    /// immediately following them must bring the running total to zero mod 256. Parsing
    /// continues with whatever data is present in the fragment.
    #[error("DisplayID section checksum is invalid")]
    DisplayIdChecksumMismatch,
    /// The `section_byte_count` field in the DisplayID section header is too large to fit
    /// within the 128-byte extension block.
    ///
    /// A valid DisplayID section holds at most 121 data bytes (bytes 5–125), with the
    /// checksum at byte 126. A larger `section_byte_count` places the checksum outside
    /// the block. The section is still parsed using the clamped available bytes.
    #[error(
        "DisplayID section_byte_count {0} places checksum outside the extension block (max 121)"
    )]
    DisplayIdSectionBytesOutOfRange(u8),
    /// A DisplayID data block's payload is not the length its contents need. A block of fixed
    /// length (Interface Power Sequencing `0x0D`, Display Interface `0x0F`) or a Stereo Display
    /// Interface block (`0x10`, `0x27`) too short for its method's parameters is skipped; a
    /// Stereo Display Interface block whose timing-code lists run past its end keeps the codes
    /// before that. edid-decode reports such blocks as failing (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:63`–`:64`, `:965`–`:966`).
    #[error("DisplayID block tag {tag:#04x} has a {length}-byte payload, {expected} needed")]
    DisplayIdBlockLength {
        /// The block's tag (the first byte of its header).
        tag: u8,
        /// The payload length the block declares (the third byte of its header).
        length: u8,
        /// The payload length its contents need.
        expected: u8,
    },
    /// A DisplayID data block's revision (bits 2:0 of its second header byte) is not the one
    /// its layout is defined for: 1 for a Stereo Display Interface block `0x10` (DisplayID 1.3
    /// §4.13), 0 for `0x27` (DisplayID 2.0 and 2.1a §4.6). The block is decoded with that
    /// layout. edid-decode warns on the revision too (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:47`–`:51`), expecting 1 for both tags
    /// (`:905`).
    #[error("DisplayID block tag {tag:#04x} has revision {revision}, {expected} expected")]
    DisplayIdBlockRevision {
        /// The block's tag.
        tag: u8,
        /// The revision found: bits 2:0 of the block's second header byte.
        revision: u8,
        /// The revision the layout is defined for.
        expected: u8,
    },
    /// A DisplayID Transfer Characteristics block carries a reserved encoding byte.
    ///
    /// Bits 7:6 of the first payload byte encode the sample bit depth; value `0b11` is
    /// reserved. The inner value is the raw 2-bit field. The block is skipped.
    #[error("DisplayID Transfer Characteristics block has reserved encoding byte: {0:#04x}")]
    UnknownTransferEncoding(u8),
    /// A DisplayID 2.x data block carries a revision byte DisplayID 2.x marks as reserved.
    ///
    /// The block is parsed anyway with the fields defined for revision 0; consumers may
    /// see incorrect values if the revision actually changed the wire format.
    #[error("DisplayID 2.x block tag {tag:#04x} has unsupported revision {revision:#04x}")]
    UnsupportedV2BlockRevision {
        /// Block tag byte (first byte of the 3-byte data block header).
        tag: u8,
        /// Revision byte (second byte of the 3-byte data block header) as found.
        revision: u8,
    },
    /// The byte slice is longer than the EDID's block counts account for, or ends in a
    /// partial block.
    ///
    /// The counts are byte 126 of the base block and, when block 1 carries one, the
    /// HF-EEODB count ([`ExtensionCount`](crate::parser::ExtensionCount)); the expected size
    /// is `(1 + the larger of the two) × 128` bytes. Extra bytes are ignored but may indicate
    /// a driver bug, a KVM device, or a hotplug race.
    #[error("EDID byte length {actual} does not match expected {expected}")]
    SizeMismatch {
        /// The size the block counts account for: `(1 + count) × 128`, with the larger
        /// count.
        expected: usize,
        /// The actual length of the byte slice passed to [`crate::parse_edid`].
        actual: usize,
    },
    /// Block 1's HF-EEODB declares fewer extension blocks than byte 126 of the base block.
    ///
    /// The EDID is the HF-EEODB's count, as Linux and Amlogic take it: the blocks after it
    /// are not parsed.
    #[error(
        "HF-EEODB declares {hf_eeodb} extension block(s), fewer than the {declared} of byte 126; \
         the blocks after the HF-EEODB count were not parsed"
    )]
    HfEeodbBelowDeclared {
        /// Byte 126 of the base block.
        declared: u8,
        /// The extension count the HF-EEODB declares.
        hf_eeodb: u8,
    },
    /// An HF-EEODB outside the one place it counts, the first data block of block 1; it
    /// declares nothing.
    ///
    /// Reported by capability parsing for a CTA-861 extension block other than block 1, a
    /// later data block of block 1, or a DisplayID CTA block (`0x81`).
    #[error(
        "HF-EEODB in {}, not the first data block of block 1; it declares nothing",
        HfEeodbPlace(*.block)
    )]
    HfEeodbMisplaced {
        /// The EDID block it was found in; `None` inside a DisplayID CTA block.
        block: Option<u8>,
    },
    /// Block 1's HF-EEODB declares more extension blocks than the input holds.
    ///
    /// The input holds every block byte 126 declares, as a reader that does not know
    /// HF-EEODB returns the EDID, so it is parsed as far as it goes: `present` extension
    /// blocks.
    #[error(
        "HF-EEODB declares {hf_eeodb} extension block(s), the input holds {present}; \
         parsed those"
    )]
    HfEeodbBlocksMissing {
        /// The extension count the HF-EEODB declares.
        hf_eeodb: u8,
        /// The extension blocks the input holds, all parsed.
        present: u8,
    },
    /// An interlaced Detailed Timing Descriptor is not one of the seven CEA interlaced
    /// sizes, so decoders disagree on whether its vertical values are field or frame lines.
    ///
    /// The seven sizes are (hactive, vactive) of (1920, 540), (720, 240), (1440, 240),
    /// (2880, 240), (720, 288), (1440, 288) and (2880, 288). piaf reads field lines
    /// ([`DtdInterlaceReading::FieldLines`][crate::DtdInterlaceReading::FieldLines]);
    /// Linux's DRM (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:3516`–`:3542`) and the X
    /// server (`3e446104fe60`, `hw/xfree86/modes/xf86EdidModes.c:536`–`:557`) read frame
    /// lines outside those sizes. Emitted under
    /// [`DtdInterlacePolicy::Unsettled`][crate::DtdInterlacePolicy::Unsettled].
    #[error(
        "interlaced DTD {width} x {field_height} is not a CEA interlaced size; its vertical values are read as field lines"
    )]
    InterlacedDtdOutsideCeaSizes {
        /// Horizontal active pixels.
        width: u16,
        /// Vertical active lines as stored (the field's under the reading taken).
        field_height: u16,
    },
    /// An interlaced DisplayID detailed timing: decoders disagree on whether its vertical
    /// values are frame or field lines.
    ///
    /// Emitted under
    /// [`DisplayIdInterlacePolicy::Unsettled`][crate::DisplayIdInterlacePolicy::Unsettled].
    #[error(
        "interlaced DisplayID type {timing_type} timing; active and blanking are read as frame lines, porch and sync per field"
    )]
    InterlacedDisplayIdTiming {
        /// The timing type: 1, 2, 6 or 7 (a CTA Type VII video timing block reports 7).
        timing_type: u8,
    },
    /// An interlaced DisplayID Type I or II timing whose stored active plus blanking is
    /// even; DisplayID 1.3 §4.4.1.1 requires an odd total.
    #[error("interlaced DisplayID type {timing_type} timing has an even frame total")]
    InterlacedDisplayIdEvenTotal {
        /// The timing type: 1 or 2.
        timing_type: u8,
    },
    /// An interlaced reading halved an odd stored value, so a half line was dropped.
    #[error("an odd vertical value of an interlaced timing was halved; the half line is dropped")]
    InterlacedHalfLineDropped,
    /// An interlaced Detailed Timing Descriptor read as frame lines
    /// ([`DtdInterlaceReading::FieldLinesAtCeaSizes`][crate::DtdInterlaceReading::FieldLinesAtCeaSizes]
    /// outside the seven CEA sizes) has borders. Linux, whose conversion that reading follows,
    /// reads no DTD borders ("We ignore h/v_size and h/v_border for now", as the X server it
    /// shares its conversion with says, `3e446104fe60`, `hw/xfree86/modes/xf86EdidModes.c:626`),
    /// so the mode does not reproduce Linux's.
    #[error(
        "interlaced DTD read as frame lines has borders ({h_border} pixels, {v_border} lines); Linux reads none, so the mode differs from Linux's"
    )]
    InterlacedFrameLineDtdHasBorders {
        /// Horizontal border on each side, in pixels (byte 15).
        h_border: u8,
        /// Vertical border on each side, in lines (byte 16).
        v_border: u8,
    },
    /// An interlaced DisplayID Type III timing: its stored rate may be the field or the
    /// frame rate.
    ///
    /// Emitted under
    /// [`TypeIiiRatePolicy::Unsettled`][crate::TypeIiiRatePolicy::Unsettled].
    #[error("interlaced DisplayID type III timing; its stored rate is read as the field rate")]
    InterlacedTypeIiiRateAmbiguous,
    /// A Detailed Timing Descriptor has VIC 39's timing, but no CTA Video Data Block lists
    /// VIC 39, so it is read as an ordinary interlaced timing with 1251 lines (about
    /// 49.96 Hz).
    #[error("DTD has VIC 39's timing but no Video Data Block lists VIC 39")]
    Vic39TimingWithoutVic39,
    /// A Detailed Timing Descriptor's vertical blanking, less its borders under the border
    /// reading taken, cannot hold its front porch and sync width. The mode is kept with
    /// [`VideoMode::v_blank`][crate::VideoMode::v_blank] left `None`; an interlaced mode's
    /// scan then becomes `Interlaced(FieldRule::Unknown)`, as its field rule needs the
    /// blanking.
    #[error(
        "DTD vertical blanking {blanking} with borders {v_border} cannot hold front porch {v_front_porch} and sync {v_sync_width} under the reading taken; v_blank left unset"
    )]
    DtdVerticalBlankingInconsistent {
        /// Vertical blanking as stored in the descriptor, in lines.
        blanking: u16,
        /// Vertical border on each side, in lines.
        v_border: u8,
        /// Vertical front porch, in lines.
        v_front_porch: u16,
        /// Vertical sync width, in lines.
        v_sync_width: u16,
    },
    /// A DisplayID detailed timing's vertical blanking, as the reading taken gives it,
    /// cannot hold its front porch and sync width (or, read as halved frame lines, the stored
    /// blanking cannot hold them). The mode is kept with
    /// [`VideoMode::v_blank`][crate::VideoMode::v_blank] left `None`; an interlaced mode's
    /// scan then becomes `Interlaced(FieldRule::Unknown)`. The DisplayID twin of
    /// [`DtdVerticalBlankingInconsistent`][EdidWarning::DtdVerticalBlankingInconsistent].
    #[error(
        "DisplayID type {timing_type} timing: vertical blanking {blanking} cannot hold front porch {v_front_porch} and sync {v_sync_width}; v_blank left unset"
    )]
    DisplayIdVerticalBlankingInconsistent {
        /// The timing type: 1, 2, 6 or 7 (a CTA Type VII video timing block reports 7).
        timing_type: u8,
        /// Vertical blanking as stored in the descriptor, in lines.
        blanking: u16,
        /// Vertical front porch as stored, in lines.
        v_front_porch: u16,
        /// Vertical sync width as stored, in lines.
        v_sync_width: u16,
    },
    /// A coded declaration's code names no timing in its table (a VIC piaf's table does not
    /// list, or a reserved Short Video Descriptor byte): no mode is decoded for it. It keeps
    /// its entry in `Cea861Capabilities::vics` or `y420_vics`, so later SVDs keep their
    /// positions.
    ///
    /// An SVD byte is read as
    /// [`SvdByte`](display_types::cea861::SvdByte) reads it; a reserved one (0, 128, 254,
    /// 255) is reported as the byte itself.
    /// [`DecodeOptions::svd_221_to_235`](crate::DecodeOptions::svd_221_to_235) can read bytes
    /// 221–235 as VICs 93–107 instead, and under
    /// [`SvdZeroByte::Skipped`](crate::SvdZeroByte::Skipped) a 00h byte of a Video Data Block
    /// is reported without a source and has no entry.
    ///
    /// No mode for such a code is what Linux (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:6092`–
    /// `:6099`, and `:4666`–`:4671` for the 4:2:0 block), NVIDIA's driver (open-gpu-kernel-modules
    /// `a4b95f6a2db0`, `src/common/modeset/timing/nvt_edidext_861.c:632`–`:633`), the X server
    /// (`3e446104fe60`, `hw/xfree86/modes/xf86EdidModes.c:989`–`:993`), libdisplay-info
    /// (`548330bca9bd`, `cta-vic.c:9`–`:11`) and edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-cta-block.cpp:614`–`:616`) all do.
    ///
    /// Reported for SVDs and YCbCr 4:2:0 Video Data Block VICs.
    #[error("{} names no known timing; no mode decoded", CodedPlace(*.code, *.mode_source))]
    UnknownTimingCode {
        /// The code as the declaration carries it.
        code: TimingCode,
        /// The declaration's source, which holds the code too; `None` when it was decoded
        /// without a block number, as a mode's source is. (Not `source`: `thiserror` reads a
        /// field of that name as the error's cause.)
        mode_source: Option<ModeSource>,
    },

    /// A DisplayID timing whose aspect code is no ratio, where the decoder needs one or the
    /// standard defines none: a reserved code (9 to 15) on a Type I, Type III or Type VII
    /// timing, which is decoded without an aspect, and code 8 on a Type III timing, which
    /// derives its height from the aspect and so is not decoded at all. Code 8 on a Type I
    /// timing is undefined in the standard and never reported, and on a Type VII timing it
    /// is `type_vii_aspect_code_8`'s. edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:319`) and libdisplay-info (`548330bca9bd`,
    /// `displayid.c:186`–`:188`) report a reserved code.
    #[error("DisplayID aspect code {code} is not a ratio")]
    DisplayIdAspectCodeUnusable {
        /// The 4-bit code, 8 to 15.
        code: u8,
    },

    /// A CVT 3 Byte Code descriptor's code whose byte 0, the 8 least significant bits of its
    /// lines value, is `00h`: a value VESA E-EDID A.2 Table 3.35 reserves ("Do not use"). The
    /// code is read anyway, as edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:428`–`:429`) and libdisplay-info
    /// (`548330bca9bd`, `edid.c:959`–`:962`) read it, with a failure. Under
    /// `Cvt3ByteUnused::FirstByteZero` such a code is unused and never reported.
    #[error("CVT 3-byte code {index} in descriptor slot {slot} has the reserved lines byte 00h")]
    Cvt3ByteReservedLines {
        /// The base block's 18-byte descriptor slot, 0–3.
        slot: u8,
        /// The code's position in the descriptor, 0–3.
        index: u8,
    },

    /// An HDR Static Metadata Data Block states a minimum luminance and no maximum (a
    /// maximum byte of 0). The minimum is a fraction of the maximum, so
    /// `HdrStaticMetadata::min_luminance` is `None`.
    ///
    /// libdisplay-info (`548330bca9bd`, `cta.c:1337`–`:1339`) reports a failure here, and
    /// also for a minimum byte of 0, where piaf drops nothing and reports nothing. Never
    /// reported under `HdrLuminanceZero::ByFormula`, which reads the maximum as 50 cd/m².
    #[error("HDR static metadata has a minimum luminance and no maximum; no minimum decoded")]
    HdrMinLuminanceWithoutMax,
    /// A range limits descriptor sets rate offset flags (byte 4, bits 3–0) in an EDID older
    /// than 1.4, which does not define them: the offsets are not applied.
    ///
    /// libdisplay-info (`548330bca9bd`, `edid.c:540`–`:541`) reports a failure here. Never
    /// reported under `RangeLimitOffsets::AnyVersion`, which applies the flags.
    #[error("range limits rate offset flags need EDID 1.4; not applied")]
    RangeLimitOffsetsBeforeEdid14,
    /// A range limits descriptor sets a minimum rate offset flag without its maximum's
    /// (byte 4), a reserved combination: the flag is not applied, or under
    /// `RangeLimitLoneMinOffset::DropDescriptor` nothing is decoded from the descriptor.
    ///
    /// libdisplay-info (`548330bca9bd`, `edid.c:492`–`:496`) reports a failure here. Never
    /// reported under `RangeLimitLoneMinOffset::Apply`, which applies the flag, nor where the
    /// offset flags are not read at all.
    #[error("range limits set a minimum rate offset without the maximum's, which is reserved")]
    RangeLimitMinOffsetWithoutMax,
    /// A range limits descriptor has a rate byte of 0, which is reserved: that rate is
    /// `None`, or under `RangeLimitZeroRate::DropDescriptor` nothing is decoded from the
    /// descriptor.
    ///
    /// libdisplay-info (`548330bca9bd`, `edid.c:544`–`:547`) reports a failure here. Never
    /// reported under `RangeLimitZeroRate::AsWritten`, which gives the byte as a rate.
    #[error("range limits rate of 0, which is reserved")]
    RangeLimitZeroRate,
    /// A range limits descriptor has a maximum pixel clock byte of 0, which is reserved:
    /// `max_pixel_clock_mhz` is `None`.
    ///
    /// edid-decode (v4l-utils `d2e89246cefc`, `utils/edid-decode/parse-base-block.cpp:777`–
    /// `:778`) and libdisplay-info (`548330bca9bd`, `edid.c:565`–`:566`) report a failure
    /// here from EDID 1.4. Never reported under `RangeLimitZeroPixelClock::AsWritten`, which
    /// gives the byte as a maximum.
    #[error("range limits maximum pixel clock of 0, which is reserved")]
    RangeLimitZeroPixelClock,
    /// A range limits descriptor has a minimum rate above its maximum, vertical or
    /// horizontal, as decoded. piaf corrects neither: both are given as they stand, unless a
    /// setting drops the descriptor, `RangeLimitInvertedRange::DropDescriptor` or another.
    ///
    /// edid-decode (v4l-utils `d2e89246cefc`, `utils/edid-decode/parse-base-block.cpp:747`–
    /// `:752`) and libdisplay-info (`548330bca9bd`, `edid.c:555`–`:562`) report a failure
    /// here.
    #[error("range limits minimum rate above its maximum")]
    RangeLimitMinAboveMax,
}

/// The declaration an [`EdidWarning::UnknownTimingCode`] is about, for its message: its
/// source (`block 1, SVD 3 (VIC 255)`), or without one its code (`VIC 255`).
struct CodedPlace(TimingCode, Option<ModeSource>);

impl core::fmt::Display for CodedPlace {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.1 {
            Some(source) => source.fmt(f),
            None => self.0.fmt(f),
        }
    }
}

/// Where a misplaced HF-EEODB was found, for [`EdidWarning::HfEeodbMisplaced`]'s message.
struct HfEeodbPlace(Option<u8>);

impl core::fmt::Display for HfEeodbPlace {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Some(block) => write!(f, "block {block}"),
            None => f.write_str("a DisplayID CTA block"),
        }
    }
}

/// A fatal error that prevents useful parsing of an EDID byte stream.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EdidError {
    /// The byte slice is shorter than a complete EDID block (128 bytes per block).
    #[error("input is shorter than a complete EDID block")]
    InvalidLength,
    /// The fixed 8-byte EDID header was not found at offset 0.
    #[error("EDID header not found at offset 0")]
    InvalidHeader,
    /// The checksum byte does not make the block sum to zero.
    #[error("block checksum does not sum to zero")]
    ChecksumMismatch,
    /// The base block's version byte (`0x12`) is not 1, so it is not laid out as EDID 1.x
    /// (EDID 2.0 has a different structure; 0 is typical of an unprogrammed EEPROM).
    /// libdisplay-info and Linux's DRM refuse such a block too, and edid-decode fails it.
    #[non_exhaustive]
    #[error("EDID version {version} is not supported (only version 1)")]
    UnsupportedVersion {
        /// The version byte as found.
        version: u8,
    },
}
