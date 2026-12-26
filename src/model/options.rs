pub use display_types::{
    DisplayIdInterlaceReading, DtdBorderReading, DtdInterlaceReading, FieldRule, InterlaceDecoding,
    InterlaceReading, Scan, TypeIiiRate,
};

/// Choices the caller makes about how ambiguous EDID data is decoded.
///
/// There are two kinds of field. A *policy* field settles a reading where the data allows
/// more than one: left [`Unsettled`][DtdBorderPolicy::Unsettled] (the default), piaf takes
/// the reading EDIDs follow in practice and warns where the readings give different
/// results; set to `Fixed(reading)`, piaf applies that reading, records it where the output
/// has room for it, and does not warn. A *setting* field chooses between behaviours that
/// are all legitimate; piaf applies it and never warns for its own sake, because nothing is
/// assumed.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DecodeOptions {
    /// How a Detailed Timing Descriptor's blanking is read with respect to its borders.
    pub dtd_border_policy: DtdBorderPolicy,
    /// How an interlaced Detailed Timing Descriptor's vertical values are read.
    pub dtd_interlace_policy: DtdInterlacePolicy,
    /// How an interlaced DisplayID detailed timing's vertical values are read.
    pub displayid_interlace_policy: DisplayIdInterlacePolicy,
    /// Whether an interlaced DisplayID Type III timing's stored rate is the field or the
    /// frame rate.
    pub type_iii_rate_policy: TypeIiiRatePolicy,
    /// Whether a Detailed Timing Descriptor with VIC 39's timing is recognised as VIC 39.
    pub vic39_dtd: Vic39Dtd,
    /// Whether the established 1024 × 768 @ 87 Hz timing is interlaced.
    pub established_interlaced: EstablishedInterlaced,
    /// What the established timings VESA DMT does not list carry: size and rate only,
    /// Linux's timings, or no mode.
    pub established_non_dmt: EstablishedNonDmt,
    /// Whether the established 1152 × 870 @ 75 Hz timing is read as named or as VESA DMT
    /// 1152 × 864 @ 75 Hz.
    pub established_1152x870: Established1152x870,
    /// In which EDID versions an Established Timings III descriptor is read.
    pub established_iii_version: EstablishedIiiVersion,
    /// Whether the rate of an interlaced Detailed Timing Descriptor or DisplayID detailed
    /// timing includes the half line of the frame total.
    pub interlaced_rate_half_line: InterlacedRateHalfLine,
    /// Whether the interlace flag of a DisplayID Type III timing is honoured.
    pub type_iii_interlace: TypeIiiInterlace,
    /// What aspect code 8 means on a DisplayID Type VII timing and a CTA video timing block's.
    pub type_vii_aspect_code_8: TypeViiAspectCode8,
    /// What a Detailed Timing Descriptor's image size of 16 × 9 mm or 4 × 3 mm is.
    pub dtd_aspect_image_size: DtdAspectImageSize,
    /// Whether a standard timing whose first byte is `00h` (248 pixels wide) is decoded.
    pub standard_248_pixels: Standard248Pixels,
    /// Whether a standard timing whose first byte is `01h` (256 pixels wide) is decoded.
    pub standard_256_pixels: Standard256Pixels,
    /// Whether the standard timing code `20h 20h` is decoded or unused.
    pub standard_ascii_spaces: StandardAsciiSpaces,
    /// How a standard timing's aspect bits `00` are read.
    pub standard_aspect_00: StandardAspect00,
    /// How a standard timing is matched to a VESA DMT entry.
    pub standard_dmt_match: StandardDmtMatch,
    /// Which bits of a DisplayID Display Interface Data Block's content protection byte are
    /// read.
    pub interface_content_protection: InterfaceContentProtectionField,
    /// Which eye bit 0 of a Stereo Display Interface block's dual interface parameter names.
    pub stereo_dual_interface_eye: StereoDualInterfaceEye,
    /// How a Stereo Display Interface block's stacked frame parameter is read.
    pub stereo_stacked_frame: StereoStackedFrame,
    /// Whether a Stereo Display Interface block's timing-code lists are read.
    pub stereo_timing_codes: StereoTimingCodes,
    /// Whether the codes of a reserved code type in a Stereo Display Interface block are kept.
    pub stereo_reserved_code_type: StereoReservedCodeType,
    /// Which Stereo Display Interface blocks are kept.
    pub stereo_blocks: StereoBlocks,
    /// Which codes of a CVT 3 Byte Code descriptor are unused.
    pub cvt_3_byte_unused: Cvt3ByteUnused,
    /// Whether a CVT 3 Byte Code descriptor's codes are decoded into modes.
    pub cvt_3_byte_codes: Cvt3ByteCodes,
    /// How byte 3 bit 7 of a DisplayID Type I timing is read in block revision 2 and later.
    pub displayid_type_i_bit_7: DisplayIdTypeIBit7,
    /// Whether the preferred bit of DisplayID Type III and Type V timings is read.
    pub displayid_short_preferred: DisplayIdShortPreferred,
    /// How byte 3 bit 7 of a DisplayID 2 Type VII timing is read by block revision.
    pub displayid_type_vii_bit_7: DisplayIdTypeViiBit7,
    /// How byte 3 bit 7 of a CTA-861 Type VII Video Timing Data Block's descriptor is read.
    pub t7vtdb_bit_7: T7vtdbBit7,
    /// How the Short Video Descriptor bytes 221–235 are read.
    pub svd_221_to_235: Svd221To235,
    /// Whether a YCbCr 4:2:0 Video Data Block's bytes 129–192 name their VICs.
    pub y420_vdb_native_svd: Y420VdbNativeSvd,
    /// Whether a 00h byte in a Video Data Block takes a position among the SVDs.
    pub svd_zero_byte: SvdZeroByte,
    /// What a luminance byte of 0 in the HDR static metadata block states.
    pub hdr_luminance_zero: HdrLuminanceZero,
    /// From which EDID version the range limits descriptor's rate offset flags are applied.
    pub range_limit_offsets: RangeLimitOffsets,
    /// What a minimum rate offset flag without its maximum's does, which is reserved.
    pub range_limit_lone_min_offset: RangeLimitLoneMinOffset,
    /// What a rate byte of 0 in the range limits descriptor states, which is reserved.
    pub range_limit_zero_rate: RangeLimitZeroRate,
    /// What a maximum pixel clock byte of 0 in the range limits descriptor states, which is
    /// reserved.
    pub range_limit_zero_pixel_clock: RangeLimitZeroPixelClock,
    /// What a range limits minimum rate above its maximum does.
    pub range_limit_inverted_range: RangeLimitInvertedRange,
    /// What a maximum pixel clock byte of FFh in the range limits descriptor states.
    pub range_limit_ff_pixel_clock: RangeLimitFfPixelClock,
}

impl DecodeOptions {
    /// The default options: every reading unsettled, every setting at its default.
    pub const fn new() -> Self {
        Self {
            dtd_border_policy: DtdBorderPolicy::Unsettled,
            dtd_interlace_policy: DtdInterlacePolicy::Unsettled,
            displayid_interlace_policy: DisplayIdInterlacePolicy::Unsettled,
            type_iii_rate_policy: TypeIiiRatePolicy::Unsettled,
            vic39_dtd: Vic39Dtd::Recognise,
            established_interlaced: EstablishedInterlaced::Interlaced,
            established_non_dmt: EstablishedNonDmt::SizeAndRate,
            established_1152x870: Established1152x870::AsNamed,
            established_iii_version: EstablishedIiiVersion::AnyVersion,
            interlaced_rate_half_line: InterlacedRateHalfLine::Include,
            type_iii_interlace: TypeIiiInterlace::Honour,
            type_vii_aspect_code_8: TypeViiAspectCode8::Calculate,
            dtd_aspect_image_size: DtdAspectImageSize::AsAspect,
            standard_248_pixels: Standard248Pixels::Unused,
            standard_256_pixels: Standard256Pixels::Decode,
            standard_ascii_spaces: StandardAsciiSpaces::Decode,
            standard_aspect_00: StandardAspect00::ByVersion,
            standard_dmt_match: StandardDmtMatch::ByCode,
            interface_content_protection: InterfaceContentProtectionField::Bits2To0,
            stereo_dual_interface_eye: StereoDualInterfaceEye::Bit0Left,
            stereo_stacked_frame: StereoStackedFrame::Reserved,
            stereo_timing_codes: StereoTimingCodes::Read,
            cvt_3_byte_unused: Cvt3ByteUnused::AllZeroAfterFirst,
            cvt_3_byte_codes: Cvt3ByteCodes::Read,
            displayid_type_i_bit_7: DisplayIdTypeIBit7::Preferred,
            displayid_short_preferred: DisplayIdShortPreferred::Read,
            displayid_type_vii_bit_7: DisplayIdTypeViiBit7::ByRevision,
            t7vtdb_bit_7: T7vtdbBit7::Ycbcr420,
            svd_221_to_235: Svd221To235::AsByte,
            y420_vdb_native_svd: Y420VdbNativeSvd::Read,
            svd_zero_byte: SvdZeroByte::KeepsPosition,
            stereo_reserved_code_type: StereoReservedCodeType::Keep,
            stereo_blocks: StereoBlocks::Every,
            hdr_luminance_zero: HdrLuminanceZero::NotIndicated,
            range_limit_offsets: RangeLimitOffsets::FromEdid14,
            range_limit_lone_min_offset: RangeLimitLoneMinOffset::Ignore,
            range_limit_zero_rate: RangeLimitZeroRate::NotIndicated,
            range_limit_zero_pixel_clock: RangeLimitZeroPixelClock::NotIndicated,
            range_limit_inverted_range: RangeLimitInvertedRange::AsWritten,
            range_limit_ff_pixel_clock: RangeLimitFfPixelClock::AsWritten,
        }
    }

    /// Sets what a range limits maximum pixel clock byte of FFh states, returning the updated
    /// options.
    pub const fn with_range_limit_ff_pixel_clock(
        mut self,
        setting: RangeLimitFfPixelClock,
    ) -> Self {
        self.range_limit_ff_pixel_clock = setting;
        self
    }

    /// Sets what a range limits minimum rate above its maximum does, returning the updated
    /// options.
    pub const fn with_range_limit_inverted_range(
        mut self,
        setting: RangeLimitInvertedRange,
    ) -> Self {
        self.range_limit_inverted_range = setting;
        self
    }

    /// Sets what a range limits maximum pixel clock byte of 0 states, returning the updated
    /// options.
    pub const fn with_range_limit_zero_pixel_clock(
        mut self,
        setting: RangeLimitZeroPixelClock,
    ) -> Self {
        self.range_limit_zero_pixel_clock = setting;
        self
    }

    /// Sets what a range limits rate byte of 0 states, returning the updated options.
    pub const fn with_range_limit_zero_rate(mut self, setting: RangeLimitZeroRate) -> Self {
        self.range_limit_zero_rate = setting;
        self
    }

    /// Sets what a range limits minimum offset flag without its maximum's does, returning the
    /// updated options.
    pub const fn with_range_limit_lone_min_offset(
        mut self,
        setting: RangeLimitLoneMinOffset,
    ) -> Self {
        self.range_limit_lone_min_offset = setting;
        self
    }

    /// Sets from which EDID version the range limits rate offsets are applied, returning the
    /// updated options.
    pub const fn with_range_limit_offsets(mut self, setting: RangeLimitOffsets) -> Self {
        self.range_limit_offsets = setting;
        self
    }

    /// Sets what an HDR luminance byte of 0 states, returning the updated options.
    pub const fn with_hdr_luminance_zero(mut self, setting: HdrLuminanceZero) -> Self {
        self.hdr_luminance_zero = setting;
        self
    }

    /// Sets which bits of the Display Interface content protection byte are read, returning
    /// the updated options.
    pub const fn with_interface_content_protection(
        mut self,
        setting: InterfaceContentProtectionField,
    ) -> Self {
        self.interface_content_protection = setting;
        self
    }

    /// Sets which eye a stereo dual interface parameter's bit 0 names, returning the updated
    /// options.
    pub const fn with_stereo_dual_interface_eye(mut self, setting: StereoDualInterfaceEye) -> Self {
        self.stereo_dual_interface_eye = setting;
        self
    }

    /// Sets how a stereo stacked frame parameter is read, returning the updated options.
    pub const fn with_stereo_stacked_frame(mut self, setting: StereoStackedFrame) -> Self {
        self.stereo_stacked_frame = setting;
        self
    }

    /// Sets which CVT 3 Byte Code descriptor codes are unused, returning the updated options.
    pub const fn with_cvt_3_byte_unused(mut self, setting: Cvt3ByteUnused) -> Self {
        self.cvt_3_byte_unused = setting;
        self
    }

    /// Sets whether CVT 3 Byte Code descriptor codes are decoded into modes, returning the
    /// updated options.
    pub const fn with_cvt_3_byte_codes(mut self, setting: Cvt3ByteCodes) -> Self {
        self.cvt_3_byte_codes = setting;
        self
    }

    /// Sets how a DisplayID Type I timing's byte 3 bit 7 is read from block revision 2,
    /// returning the updated options.
    pub const fn with_displayid_type_i_bit_7(mut self, setting: DisplayIdTypeIBit7) -> Self {
        self.displayid_type_i_bit_7 = setting;
        self
    }

    /// Sets whether the preferred bit of DisplayID Type III and Type V timings is read,
    /// returning the updated options.
    pub const fn with_displayid_short_preferred(
        mut self,
        setting: DisplayIdShortPreferred,
    ) -> Self {
        self.displayid_short_preferred = setting;
        self
    }

    /// Sets how a DisplayID 2 Type VII timing's byte 3 bit 7 is read by block revision,
    /// returning the updated options.
    pub const fn with_displayid_type_vii_bit_7(mut self, setting: DisplayIdTypeViiBit7) -> Self {
        self.displayid_type_vii_bit_7 = setting;
        self
    }

    /// Sets how a CTA-861 T7VTDB descriptor's byte 3 bit 7 is read, returning the updated
    /// options.
    pub const fn with_t7vtdb_bit_7(mut self, setting: T7vtdbBit7) -> Self {
        self.t7vtdb_bit_7 = setting;
        self
    }

    /// Sets whether stereo timing-code lists are read, returning the updated options.
    pub const fn with_stereo_timing_codes(mut self, setting: StereoTimingCodes) -> Self {
        self.stereo_timing_codes = setting;
        self
    }

    /// Sets whether a reserved stereo timing-code type's codes are kept, returning the updated
    /// options.
    pub const fn with_stereo_reserved_code_type(mut self, setting: StereoReservedCodeType) -> Self {
        self.stereo_reserved_code_type = setting;
        self
    }

    /// Sets which Stereo Display Interface blocks are kept, returning the updated options.
    pub const fn with_stereo_blocks(mut self, setting: StereoBlocks) -> Self {
        self.stereo_blocks = setting;
        self
    }

    /// Sets the reading of the SVD bytes 221–235, returning the updated options.
    pub const fn with_svd_221_to_235(mut self, setting: Svd221To235) -> Self {
        self.svd_221_to_235 = setting;
        self
    }

    /// Sets the reading of bytes 129–192 in a YCbCr 4:2:0 Video Data Block, returning the
    /// updated options.
    pub const fn with_y420_vdb_native_svd(mut self, setting: Y420VdbNativeSvd) -> Self {
        self.y420_vdb_native_svd = setting;
        self
    }

    /// Sets whether a 00h byte in a Video Data Block takes a position, returning the updated
    /// options.
    pub const fn with_svd_zero_byte(mut self, setting: SvdZeroByte) -> Self {
        self.svd_zero_byte = setting;
        self
    }

    /// Sets the DTD border policy, returning the updated options.
    pub const fn with_dtd_border_policy(mut self, policy: DtdBorderPolicy) -> Self {
        self.dtd_border_policy = policy;
        self
    }

    /// Sets the DTD interlace policy, returning the updated options.
    pub const fn with_dtd_interlace_policy(mut self, policy: DtdInterlacePolicy) -> Self {
        self.dtd_interlace_policy = policy;
        self
    }

    /// Sets the DisplayID interlace policy, returning the updated options.
    pub const fn with_displayid_interlace_policy(
        mut self,
        policy: DisplayIdInterlacePolicy,
    ) -> Self {
        self.displayid_interlace_policy = policy;
        self
    }

    /// Sets the Type III rate policy, returning the updated options.
    pub const fn with_type_iii_rate_policy(mut self, policy: TypeIiiRatePolicy) -> Self {
        self.type_iii_rate_policy = policy;
        self
    }

    /// Sets the VIC 39 DTD setting, returning the updated options.
    pub const fn with_vic39_dtd(mut self, setting: Vic39Dtd) -> Self {
        self.vic39_dtd = setting;
        self
    }

    /// Sets the established-timing interlace setting, returning the updated options.
    pub const fn with_established_interlaced(mut self, setting: EstablishedInterlaced) -> Self {
        self.established_interlaced = setting;
        self
    }

    /// Sets the setting for the established timings DMT does not list, returning the updated
    /// options.
    pub const fn with_established_non_dmt(mut self, setting: EstablishedNonDmt) -> Self {
        self.established_non_dmt = setting;
        self
    }

    /// Sets the setting for the established 1152 × 870 @ 75 Hz timing, returning the updated
    /// options.
    pub const fn with_established_1152x870(mut self, setting: Established1152x870) -> Self {
        self.established_1152x870 = setting;
        self
    }

    /// Sets the EDID versions an Established Timings III descriptor is read in, returning the
    /// updated options.
    pub const fn with_established_iii_version(mut self, setting: EstablishedIiiVersion) -> Self {
        self.established_iii_version = setting;
        self
    }

    /// Sets the half-line setting for interlaced rates, returning the updated options.
    pub const fn with_interlaced_rate_half_line(mut self, setting: InterlacedRateHalfLine) -> Self {
        self.interlaced_rate_half_line = setting;
        self
    }

    /// Sets the setting for standard timings 248 pixels wide, returning the updated options.
    pub const fn with_standard_248_pixels(mut self, setting: Standard248Pixels) -> Self {
        self.standard_248_pixels = setting;
        self
    }

    /// Sets the setting for standard timings 256 pixels wide, returning the updated options.
    pub const fn with_standard_256_pixels(mut self, setting: Standard256Pixels) -> Self {
        self.standard_256_pixels = setting;
        self
    }

    /// Sets the setting for the standard timing code `20h 20h`, returning the updated options.
    pub const fn with_standard_ascii_spaces(mut self, setting: StandardAsciiSpaces) -> Self {
        self.standard_ascii_spaces = setting;
        self
    }

    /// Sets the reading of a standard timing's aspect `00`, returning the updated options.
    pub const fn with_standard_aspect_00(mut self, setting: StandardAspect00) -> Self {
        self.standard_aspect_00 = setting;
        self
    }

    /// Sets how a standard timing is matched to a DMT entry, returning the updated options.
    pub const fn with_standard_dmt_match(mut self, setting: StandardDmtMatch) -> Self {
        self.standard_dmt_match = setting;
        self
    }

    /// Sets the Type III interlace setting, returning the updated options.
    pub const fn with_type_iii_interlace(mut self, setting: TypeIiiInterlace) -> Self {
        self.type_iii_interlace = setting;
        self
    }

    /// Sets what a DTD's 16 × 9 or 4 × 3 mm image size is, returning the updated options.
    pub const fn with_dtd_aspect_image_size(mut self, setting: DtdAspectImageSize) -> Self {
        self.dtd_aspect_image_size = setting;
        self
    }

    /// Sets what aspect code 8 means on a Type VII timing, returning the updated options.
    pub const fn with_type_vii_aspect_code_8(mut self, setting: TypeViiAspectCode8) -> Self {
        self.type_vii_aspect_code_8 = setting;
        self
    }
}

/// How a Detailed Timing Descriptor's blanking is read with respect to its borders.
///
/// EDID 1.3 §3.12 counts the borders in the blanking; EDID 1.4 §3.12 does not. EDIDs in
/// practice follow 1.3 whatever version they declare (as edid-decode observes), so the
/// declared version is not evidence of the reading. Only descriptors with non-zero borders
/// are affected.
///
/// To read each EDID by the version it declares, parse it first and set
/// [`Fixed`][Self::Fixed] from its base block (byte 18 is the version, byte 19 the
/// revision):
///
/// ```
/// use piaf::{DecodeOptions, DtdBorderPolicy, DtdBorderReading, EdidSource};
///
/// fn options_by_declared_version(edid: &impl EdidSource) -> DecodeOptions {
///     let base = edid.base_block();
///     let reading = if (base[18], base[19]) >= (1, 4) {
///         DtdBorderReading::Edid14
///     } else {
///         DtdBorderReading::Edid13
///     };
///     DecodeOptions::new().with_dtd_border_policy(DtdBorderPolicy::Fixed(reading))
/// }
/// ```
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DtdBorderPolicy {
    /// Not settled: piaf reads EDID 1.3, warns with
    /// [`DtdBordersAmbiguous`][crate::EdidWarning::DtdBordersAmbiguous] for a descriptor
    /// with borders, and leaves [`VideoMode::dtd_border_reading`][crate::VideoMode] `None`.
    #[default]
    Unsettled,
    /// Settled by the caller: piaf applies this reading, does not warn, and records it in
    /// [`VideoMode::dtd_border_reading`][crate::VideoMode].
    Fixed(DtdBorderReading),
}

/// How an interlaced Detailed Timing Descriptor's vertical values are read.
///
/// The values are field lines in some decoders and frame lines in others, and neither the
/// standard's descriptor definition nor its examples settle it for every size, so the same
/// descriptor gives a different mode. [`DtdInterlaceReading`] cites each decoder's reading.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DtdInterlacePolicy {
    /// Not settled: piaf reads field lines
    /// ([`DtdInterlaceReading::FieldLines`]) and, for a size other than the seven CEA
    /// interlaced ones, warns with
    /// [`InterlacedDtdOutsideCeaSizes`][crate::EdidWarning::InterlacedDtdOutsideCeaSizes]
    /// and records `Assumed` in [`VideoMode::interlace_reading`][crate::VideoMode]; at those
    /// sizes the readings agree and it records `Agreed`.
    #[default]
    Unsettled,
    /// Settled by the caller: piaf applies this reading, does not warn, and records
    /// `Chosen`.
    Fixed(DtdInterlaceReading),
}

/// How an interlaced DisplayID detailed timing's vertical values are read.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayIdInterlacePolicy {
    /// Not settled: piaf reads [`DisplayIdInterlaceReading::FrameActive`], warns with
    /// [`InterlacedDisplayIdTiming`][crate::EdidWarning::InterlacedDisplayIdTiming] and
    /// records `Assumed`.
    #[default]
    Unsettled,
    /// Settled by the caller: piaf applies this reading, does not warn, and records
    /// `Chosen`.
    Fixed(DisplayIdInterlaceReading),
}

/// Whether an interlaced DisplayID Type III timing's stored rate is the field or the frame
/// rate.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TypeIiiRatePolicy {
    /// Not settled: piaf reads the field rate ([`TypeIiiRate::Field`]), warns with
    /// [`InterlacedTypeIiiRateAmbiguous`][crate::EdidWarning::InterlacedTypeIiiRateAmbiguous]
    /// and records `Assumed`.
    #[default]
    Unsettled,
    /// Settled by the caller: piaf applies this reading, does not warn, and records
    /// `Chosen`.
    Fixed(TypeIiiRate),
}

/// Whether a Detailed Timing Descriptor with VIC 39's timing (1080i50 with 1250 lines) is
/// recognised as VIC 39, whose fields have equal blanking.
///
/// Recognition needs the EDID's CTA Video Data Block to list VIC 39; without it the
/// descriptor is read as any other interlaced one and
/// [`Vic39TimingWithoutVic39`][crate::EdidWarning::Vic39TimingWithoutVic39] follows. A
/// setting: it never warns for its own sake.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Vic39Dtd {
    /// Recognise VIC 39's timing, as edid-decode does (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:1095`–`:1103`).
    #[default]
    Recognise,
    /// Never recognise it: the descriptor is an ordinary interlaced one with an odd frame
    /// total (every other decoder: Linux `4dce97c6c265` `drivers/gpu/drm/drm_edid.c:3516`–
    /// `:3542`, fbdev `drivers/video/fbdev/core/fbmon.c:589`–`:596`, NVIDIA
    /// open-gpu-kernel-modules `a4b95f6a2db0` `src/common/modeset/timing/nvt_edid.c:596`–
    /// `:600`).
    Never,
}

/// How a Short Video Descriptor byte from 221 to 235 is read, in Video Data Blocks and
/// YCbCr 4:2:0 Video Data Blocks. No timing is listed for VICs 221–235.
///
/// A setting: it never warns for its own sake.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Svd221To235 {
    /// The byte is the VIC, which names no timing, as
    /// [`SvdByte`](display_types::cea861::SvdByte) reads it (Linux, NVIDIA,
    /// libdisplay-info, edid-decode).
    #[default]
    AsByte,
    /// Bits 6:0 are the VIC, so the bytes are VICs 93–107, not native: what Qualcomm's
    /// msm8998 display driver does (`android_kernel_qcom_msm8998` `d152ec623891`,
    /// `drivers/video/fbdev/msm/mdss_hdmi_edid.c:2333`, and `:1050`, `:1150` for 4:2:0).
    /// It masks every byte, but its timing lookup (`mdss_hdmi_util.c:398`) lists no VIC
    /// that the other bytes from 193 mask to, so only these give it a mode it would not
    /// otherwise have.
    LowSevenBits,
}

/// Whether a YCbCr 4:2:0 Video Data Block's bytes 129–192, native VICs 1–64 in a Video Data
/// Block, name those VICs.
///
/// A setting: it never warns for its own sake.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Y420VdbNativeSvd {
    /// They do, as [`SvdByte`](display_types::cea861::SvdByte) reads them (Linux
    /// `4dce97c6c265` `drivers/gpu/drm/drm_edid.c:4667`, NVIDIA open-gpu-kernel-modules
    /// `a4b95f6a2db0` `src/common/modeset/timing/nvt_edidext_861.c:866`, libdisplay-info
    /// `548330bca9bd` `cta.c:503`).
    #[default]
    Read,
    /// They name no timing, as HiSilicon's HDMI driver reads them (`device_soc_hisilicon`
    /// `1ee91262fff0`, `hi3516dv300/sdk_linux/drv/mpp/component/hdmi/src/mkp/drv_hdmi_edid.c:1278`):
    /// each is kept as itself, as a reserved byte is.
    Invalid,
}

/// Whether a 00h byte in a Video Data Block, which names no timing, takes a position among
/// the Short Video Descriptors. The positions are what a YCbCr 4:2:0 Capability Map's bits
/// count.
///
/// A setting: the byte is reported as an unknown code either way.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SvdZeroByte {
    /// It takes one, with an entry in `Cea861Capabilities::vics` (Linux `4dce97c6c265`
    /// `drivers/gpu/drm/drm_edid.c:6092`–`:6119`, NVIDIA open-gpu-kernel-modules
    /// `a4b95f6a2db0` `src/common/modeset/timing/nvt_edidext_861.c:628`–`:671`,
    /// edid-decode v4l-utils `d2e89246cefc`
    /// `utils/edid-decode/parse-cta-block.cpp:3149`–`:3156`).
    #[default]
    KeepsPosition,
    /// It takes none and has no entry, so later descriptors move up one, as HiSilicon's HDMI
    /// driver has it (`device_soc_hisilicon` `1ee91262fff0`,
    /// `hi3516dv300/sdk_linux/drv/mpp/component/hdmi/src/mkp/drv_hdmi_edid.c:918`–`:922`,
    /// `:1310`–`:1314`). The warning then has no source.
    Skipped,
}

/// Whether the established timing 1024 × 768 @ 87 Hz (byte `0x24`, bit 4) is interlaced.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EstablishedInterlaced {
    /// Interlaced, as the standard defines it.
    #[default]
    Interlaced,
    /// Progressive, as piaf decoded it before.
    Progressive,
}

/// What the five established timings VESA DMT does not list carry.
///
/// They are 720 × 400 @ 70 Hz (byte `0x23`, bit 7) and @ 88 Hz (bit 6), 640 × 480 @ 67 Hz
/// (bit 4), 832 × 624 @ 75 Hz (byte `0x24`, bit 5) and 1152 × 870 @ 75 Hz (byte `0x25`,
/// bit 7): VESA E-EDID A.2 Table 3.18 names their format and source (IBM, Apple) and gives
/// no timing, and the implementations that give one disagree.
///
/// What Linux and the X server decode is `LinuxTimings` with
/// [`Established1152x870::Dmt1152x864`]: they read the 1152 × 870 bit as DMT 0x15, so with
/// [`Established1152x870::AsNamed`] the 1152 × 870 mode `LinuxTimings` gives is
/// edid-decode's, not theirs.
///
/// One reading is not offered, as piaf does not compute GTF timings: fbdev computes a VESA
/// GTF timing for the four it decodes (Linux `4dce97c6c265`,
/// `drivers/video/fbdev/core/fbmon.c:386`–`:410`,
/// `:421`, `:426`, `:435`, `:466`, through `fb_get_mode`, GTF: `:1197`).
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EstablishedNonDmt {
    /// Size and rate only, as the EDID and the standard give them: no pixel clock or
    /// blanking. libdisplay-info likewise keeps them as flags, without a timing
    /// (`548330bca9bd`, `include/libdisplay-info/edid.h:277`–`:298`).
    #[default]
    SizeAndRate,
    /// Linux DRM's timings for the four 720 × 400, 640 × 480 and 832 × 624 formats
    /// (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:699`–`:710`, `:726`–`:728`), which are
    /// the X server's (`3e446104fe60`, `hw/xfree86/modes/xf86EdidModes.c:277`–`:295`).
    /// edid-decode copies them except that its two 720 × 400 entries have each other's
    /// vertical porches and a positive vertical sync at 88 Hz (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:254`–`:257`); these are DRM's.
    ///
    /// For 1152 × 870, read as named, the Macintosh mode edid-decode gives it
    /// (`parse-base-block.cpp:276`–`:277`, copied from fbdev's (Linux `4dce97c6c265`)
    /// `drivers/video/fbdev/macmodes.c:89`–`:91`, a framebuffer mode table, not an EDID
    /// reading): the one implementation that gives the bit a 1152 × 870 timing, so a value
    /// chosen from a single source. Rates stay the nominal ones.
    LinuxTimings,
    /// No mode for these bits, as NVIDIA open-gpu-kernel-modules decodes them: its table
    /// gives the four a zero pixel clock and skips them (`a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_edid.c:50`–`:76`, `:348`), and its established bit
    /// field is 16 bits, without byte `0x25` (`src/common/modeset/timing/nvtiming.h:2928`).
    /// [`Established1152x870::Dmt1152x864`] still reads that bit as DMT 0x15.
    Omit,
}

/// How the established 1152 × 870 @ 75 Hz timing (byte `0x25`, bit 7) is read.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Established1152x870 {
    /// 1152 × 870 @ 75 Hz, the format VESA E-EDID A.2 Table 3.18 names ("Apple, Mac II"),
    /// as edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:243`–`:247`) and libdisplay-info
    /// (`548330bca9bd`, `include/libdisplay-info/edid.h:298`) read it. DMT does not list it,
    /// so [`EstablishedNonDmt`] decides whether it carries a timing.
    #[default]
    AsNamed,
    /// VESA DMT 0x15, 1152 × 864 @ 75 Hz, with its timing, as Linux DRM ("we use the x864
    /// DMT mode": `4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:678`–`:682`, `:735`–`:737`),
    /// the X server (`3e446104fe60`, `hw/xfree86/modes/xf86EdidModes.c:266`–`:270`, `:294`)
    /// and fbdev (Linux `4dce97c6c265`, `drivers/video/fbdev/core/fbmon.c:490`–`:493`,
    /// `vesa_modes[17]`) read it.
    /// [`EstablishedNonDmt`] does not apply to it then.
    Dmt1152x864,
}

/// In which EDID versions an Established Timings III descriptor (tag `0xF7`) is read.
///
/// VESA E-EDID A.2 defines the descriptor for EDID 1.4 (§3.10.3.9) and says nothing of one in
/// an older EDID.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EstablishedIiiVersion {
    /// In every EDID version, as the X server (`3e446104fe60`,
    /// `hw/xfree86/ddc/interpret_edid.c:604`–`:606`, `hw/xfree86/modes/xf86EdidModes.c:1042`–
    /// `:1045`), edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:1269`–`:1282`, which flags it below 1.4 as a
    /// conformance failure) and libdisplay-info (`548330bca9bd`, `edid.c:826`, likewise)
    /// read it.
    #[default]
    AnyVersion,
    /// From EDID 1.1, as Linux DRM reads it (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:4006`–`:4008`: `if (edid->revision >= 1)`).
    FromEdid11,
    /// Only in EDID 1.4 and later, as NVIDIA open-gpu-kernel-modules does ("ESTIII block in
    /// ldd only supported in EDID1.4 and above": `a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_edid.c:367`–`:369`).
    FromEdid14,
}

/// Whether the refresh rate of an interlaced Detailed Timing Descriptor or DisplayID
/// detailed timing includes the half line of the frame total.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InterlacedRateHalfLine {
    /// The rate is `2 × pixel clock / (h_total × frame total)`, the half line included.
    #[default]
    Include,
    /// The rate is `pixel clock / (h_total × (frame total / 2))`, the field total without
    /// the half line, as fbdev computes it (Linux `4dce97c6c265`,
    /// `drivers/video/fbdev/core/fbmon.c:589`–`:590`) and L4T for a DisplayID Type I timing
    /// (OE4T linux-tegra-4.9 `ea4853708c52`,
    /// `nvidia/drivers/video/tegra/dc/edid_disp_id_ext.c:80`–`:81`). `Include` is the rate
    /// edid-decode (v4l-utils `d2e89246cefc`, `utils/edid-decode/edid-decode.cpp:669`–
    /// `:674`) and NVIDIA (`a4b95f6a2db0`, `nvt_edid.c:596`–`:600`) print.
    Omit,
}

/// Whether the interlace flag of a DisplayID Type III timing is honoured.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TypeIiiInterlace {
    /// An interlaced Type III timing is interlaced, as the standard defines it.
    #[default]
    Honour,
    /// The flag is ignored: the timing is progressive.
    Ignore,
}

/// What an image size of 16 mm × 9 mm or 4 mm × 3 mm in a Detailed Timing Descriptor is.
///
/// VESA E-EDID (Table 3.21, note 18.2) lets a display list one of these two sizes for a DTV
/// timing in place of a size, to declare a 16:9 or 4:3 picture aspect. Every other size is a
/// size. `AsAspect` sets the mode's `picture_aspect` and reports no size for the preferred
/// timing; `AsMillimetres` reads them as sizes, as three of the four public implementations
/// read every size, and declares no aspect.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DtdAspectImageSize {
    /// The two sizes declare the aspect: the standard, and libdisplay-info
    /// (`548330bca9bd`, `edid.c:401`–`:406`), which recognises them and discards them without
    /// exposing the aspect.
    #[default]
    AsAspect,
    /// The two sizes are sizes, in millimetres, as Linux (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:3640`–`:3641`), NVIDIA (`a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_edid.c:2310`–`:2311`) and edid-decode (v4l-utils
    /// `d2e89246cefc`, `utils/edid-decode/edid-decode.cpp:694`–`:695`) read them.
    AsMillimetres,
}

/// What a luminance byte of 0 in the HDR static metadata block states.
///
/// The block has three: the desired content maximum and maximum frame-average luminance,
/// each `50 × 2^(raw / 32)` cd/m², and the minimum, a fraction of the maximum.
///
/// A setting: it never warns for its own sake. Under [`NotIndicated`](Self::NotIndicated), a
/// minimum byte above 0 with a maximum byte of 0 is reported as
/// [`EdidWarning::HdrMinLuminanceWithoutMax`](crate::EdidWarning::HdrMinLuminanceWithoutMax).
///
/// Some readers match neither value.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HdrLuminanceZero {
    /// No value: the field is `None`, and there is no minimum without a maximum.
    ///
    /// A maximum or frame average of 0 is read as no value by libdisplay-info
    /// (`548330bca9bd`, `cta.c:1288`–`:1294`, `:1333`–`:1336`;
    /// `include/libdisplay-info/cta.h:700`–`:703`), GStreamer (`58282b257040`,
    /// `subprojects/gst-plugins-bad/sys/kms/gstkmsedid.c:72`–`:75`) and NVIDIA
    /// open-gpu-kernel-modules (`a4b95f6a2db0`,
    /// `src/nvidia-modeset/src/nvkms-hw-flip.c:2185`–`:2189`, `:2264`, `:2310`); a maximum of 0
    /// also by Amlogic (`44c281f03228`, `drivers/media/enhancement/amdolby_vision/amdv.c:8935`),
    /// and a frame average of 0 by Qualcomm (`d152ec623891`,
    /// `drivers/video/fbdev/msm/mdss_hdmi_tx.c:2468`).
    ///
    /// The minimum is read only under a maximum by libdisplay-info (`cta.c:1337`–`:1342`),
    /// NVIDIA (`nvkms-hw-flip.c:2311`–`:2316`) and Amlogic (`amdv.c:8935`–`:8948`).
    ///
    /// A minimum byte of 0 under a maximum is `None` by choice: libdisplay-info gives it 0
    /// (`cta.c:1299`–`:1300`), which its header calls unset (`cta.h:704`–`:705`).
    #[default]
    NotIndicated,
    /// A code like any other: a maximum or frame average of 0 is 50 cd/m², and a minimum is
    /// worked from the maximum, a byte of 0 giving 0 cd/m². edid-decode (v4l-utils
    /// `d2e89246cefc`, `utils/edid-decode/parse-cta-block.cpp:2516`–`:2526`) reads the
    /// three fields so; SDL (`4bfd37513cc0`, `src/video/x11/edid-parse.c:524`–`:528`) the
    /// maximum and the frame average, and Linux (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:5472`, `:5491`–`:5493`) the frame average.
    ByFormula,
}

/// From which EDID version the rate offset flags of the Display Range Limits descriptor
/// (byte 4 of tag `0xFD`) are applied. A flag that is applied adds 255 Hz or kHz to its rate.
///
/// VESA E-EDID A.2 lists the offsets among Release A, Revision 2's additions, the release
/// that defines EDID 1.4 (§3.10.3.3, Table 3.26).
///
/// A setting. Flags left unapplied below EDID 1.4 are reported as
/// [`EdidWarning::RangeLimitOffsetsBeforeEdid14`][crate::EdidWarning::RangeLimitOffsetsBeforeEdid14].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RangeLimitOffsets {
    /// From EDID 1.4, as Linux DRM (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:3665`–`:3687`,
    /// `:6714`), edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:694`), NVIDIA open-gpu-kernel-modules
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edid.c:718`) and libdisplay-info
    /// (`548330bca9bd`, `edid.c:519`) read them.
    #[default]
    FromEdid14,
    /// In every EDID version, as the X server (`3e446104fe60`,
    /// `hw/xfree86/ddc/edid.h:251`–`:262`) reads them.
    AnyVersion,
    /// In no version, as fbdev (Linux `4dce97c6c265`,
    /// `drivers/video/fbdev/edid.h:127`–`:130`), ST's stmfb (`fb30ac72c9e5`,
    /// `G6/src/stgfb-modules-15.2.5.32.14.12.4_p3/linux/kernel/drivers/stm/hdmi/hdmiedid.c:178`–`:181`)
    /// and Xilinx (`5aebf0defbcc`,
    /// `XilinxProcessorIPLib/drivers/video_common/src/xvidc_parse_edid.c:546`–`:547`) read the
    /// rates.
    Never,
}

/// What a minimum rate offset flag of the Display Range Limits descriptor does when the
/// maximum's flag for that direction is clear.
///
/// VESA E-EDID A.2 reserves that combination (§3.10.3.3, Table 3.26). The setting has an
/// effect only where [`RangeLimitOffsets`] reads the flags.
///
/// A setting. A flag it leaves unapplied is reported as
/// [`EdidWarning::RangeLimitMinOffsetWithoutMax`][crate::EdidWarning::RangeLimitMinOffsetWithoutMax].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RangeLimitLoneMinOffset {
    /// Nothing: the minimum is its byte, as edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:695`–`:706`) and NVIDIA open-gpu-kernel-modules
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edid.c:720`–`:735`) read it. The
    /// default is chosen: no majority of implementations agrees.
    #[default]
    Ignore,
    /// Adds 255 to the minimum, each flag by itself, as Linux DRM (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:6715`–`:6718`) and the X server (`3e446104fe60`,
    /// `hw/xfree86/ddc/edid.h:251`–`:254`) apply it.
    Apply,
    /// The whole descriptor is dropped, its rates, maximum pixel clock and timing formula, as
    /// libdisplay-info drops it (`548330bca9bd`, `edid.c:492`–`:496`, `:1081`–`:1083`).
    ///
    /// Its CVT reduced blanking declaration still counts, being read from the bytes into
    /// [`EdidFacts::range_limits_cvt_reduced_blanking`] whatever the options drop.
    DropDescriptor,
}

/// What a rate byte of 0 in the Display Range Limits descriptor states, in any of the four
/// minimum and maximum, vertical and horizontal rates.
///
/// VESA E-EDID A.2 reserves 00h in all four, whatever the offset flags say (§3.10.3.3,
/// Table 3.26).
///
/// A setting. A byte of 0 that it does not give as a rate is reported as
/// [`EdidWarning::RangeLimitZeroRate`][crate::EdidWarning::RangeLimitZeroRate].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RangeLimitZeroRate {
    /// No rate: `None`, whether or not its offset flag is set.
    ///
    /// For a maximum, readers do not take 0 for a limit: NVIDIA open-gpu-kernel-modules
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edid.c:3093`–`:3106`), the X server
    /// with RandR 1.2 (`3e446104fe60`, `hw/xfree86/modes/xf86Crtc.c:1629`, `:1636`) and
    /// i915 (Linux `4dce97c6c265`, `drivers/gpu/drm/i915/display/intel_vrr.c:85`–`:89`).
    /// For a minimum it is chosen: no minimum and a minimum of 0 bound the same. With an
    /// offset flag set the byte is still the reserved one, by the standard; libdisplay-info
    /// too judges the byte, not the sum (`548330bca9bd`, `edid.c:544`–`:545`), where
    /// readers that add the offset first take 255.
    #[default]
    NotIndicated,
    /// The byte as a rate, with any offset applied: 0, or 255. Linux DRM's inferred modes
    /// (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:3673`, `:3690`), the X server's older
    /// path (`3e446104fe60`, `hw/xfree86/modes/xf86EdidModes.c:1149`–`:1152`) and ST's driver
    /// (`fb30ac72c9e5`,
    /// `G6/src/stgfb-modules-15.2.5.32.14.12.4_p3/linux/kernel/drivers/stm/hdmi/hdmisysfs.c:83`–`:84`)
    /// hold a mode to it.
    AsWritten,
    /// The whole descriptor is dropped, its other rates, maximum pixel clock and timing
    /// formula, as libdisplay-info drops it up to EDID 1.4 (`548330bca9bd`,
    /// `edid.c:544`–`:548`, `:1081`–`:1083`).
    ///
    /// Its CVT reduced blanking declaration still counts, being read from the bytes into
    /// [`EdidFacts::range_limits_cvt_reduced_blanking`] whatever the options drop.
    DropDescriptor,
}

/// What a maximum pixel clock byte of 0 in the Display Range Limits descriptor states.
///
/// VESA E-EDID A.2 reserves 00h (§3.10.3.3, Table 3.26).
///
/// A setting. A byte of 0 that it does not give as a maximum is reported as
/// [`EdidWarning::RangeLimitZeroPixelClock`][crate::EdidWarning::RangeLimitZeroPixelClock].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RangeLimitZeroPixelClock {
    /// No maximum: `max_pixel_clock_mhz` is `None`, as Linux DRM (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:3697`–`:3698`), edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:772`–`:779`), the monitor limits of NVIDIA
    /// open-gpu-kernel-modules (`a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_edid.c:3111`–`:3114`) and libdisplay-info
    /// (`548330bca9bd`, `include/libdisplay-info/edid.h:595`) read it.
    #[default]
    NotIndicated,
    /// The byte as a maximum: `Some(0)`, which no mode meets, as ST's driver holds a mode to
    /// it (`fb30ac72c9e5`,
    /// `G6/src/stgfb-modules-15.2.5.32.14.12.4_p3/linux/kernel/drivers/stm/hdmi/hdmitx/hdmitxkthread.c:469`–`:473`)
    /// and Xilinx stores it (`5aebf0defbcc`,
    /// `XilinxProcessorIPLib/drivers/video_common/src/xvidc_parse_edid.c:548`–`:549`).
    AsWritten,
}

/// What a minimum rate above its maximum, vertical or horizontal, does in the Display Range
/// Limits descriptor.
///
/// VESA E-EDID A.2 requires a minimum at or below its maximum (§3.10.3.3). The two are
/// compared as decoded, with the offsets that are applied added and a byte of 0 counted only
/// where [`RangeLimitZeroRate`] gives it as a rate.
///
/// A setting. An inverted range is reported under either value, as
/// [`EdidWarning::RangeLimitMinAboveMax`][crate::EdidWarning::RangeLimitMinAboveMax].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RangeLimitInvertedRange {
    /// Both ends are given as they stand, as Linux DRM (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:6711`–`:6718`), NVIDIA open-gpu-kernel-modules
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edid.c:709`–`:712`), the X server
    /// (`3e446104fe60`, `hw/xfree86/ddc/interpret_edid.c:668`–`:671`) and edid-decode
    /// (v4l-utils `d2e89246cefc`, `utils/edid-decode/parse-base-block.cpp:747`–`:752`) hand
    /// them on. What to do with such a range is the consumer's.
    #[default]
    AsWritten,
    /// The whole descriptor is dropped, its rates, maximum pixel clock and timing formula, as
    /// libdisplay-info drops it (`548330bca9bd`, `edid.c:555`–`:562`, `:1081`–`:1083`).
    ///
    /// Its CVT reduced blanking declaration still counts, being read from the bytes into
    /// [`EdidFacts::range_limits_cvt_reduced_blanking`] whatever the options drop.
    DropDescriptor,
}

/// What a maximum pixel clock byte of FFh in the Display Range Limits descriptor states.
///
/// VESA E-EDID A.2 gives the byte as 01h to FFh, in units of 10 MHz (§3.10.3.3, Table 3.26).
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RangeLimitFfPixelClock {
    /// 2550 MHz, as the standard gives it and as edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:772`–`:773`), libdisplay-info
    /// (`548330bca9bd`, `edid.c:564`) and NVIDIA open-gpu-kernel-modules (`a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_edid.c:713`) read it.
    #[default]
    AsWritten,
    /// No maximum: `max_pixel_clock_mhz` is `None`, as Linux DRM (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:3697`–`:3698`) reads it, and the X server
    /// (`3e446104fe60`, `hw/xfree86/ddc/interpret_edid.c:673`–`:674`) on a descriptor
    /// without CVT support. On one with it the X server takes FFh as 2550 MHz less the CVT
    /// adjustment (`:688`–`:690`).
    NotIndicated,
}

/// What the aspect code 8 of a DisplayID Type VII timing, and of a CTA video timing block's,
/// means.
///
/// DisplayID 2.1a (Table 4-18) defines the value as "calculated from the active size"; in
/// DisplayID 1.x it is undefined, so a Type I timing's 8 is never read by this setting. The
/// calculation is the timing's width and height reduced, kept when it is one of the eight
/// ratios a timing can declare (`display_types::PictureAspect::from_size`) and no aspect when
/// it is not.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TypeViiAspectCode8 {
    /// The aspect is calculated from the active size, as the standard defines it and NVIDIA
    /// (open-gpu-kernel-modules `a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_displayid20.c:1670`–`:1681`) reads it.
    #[default]
    Calculate,
    /// The timing has no aspect, as edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:314`–`:316`) and libdisplay-info
    /// (`548330bca9bd`, `displayid.c:143`–`:144`, `:183`–`:190`) read it.
    Undefined,
}

/// Whether a standard timing whose first byte is `00h`, and second byte is not `00h`, is
/// decoded: by the formula of VESA E-EDID A.2 Table 3.19 it would be 248 pixels wide, but the
/// table marks a first byte `00h` "Reserved: Do not use". `00 00` is unused in every
/// reading.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Standard248Pixels {
    /// Unused, as the standard reserves it and edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:606`–`:610`), fbdev (Linux `4dce97c6c265`,
    /// `drivers/video/fbdev/core/fbmon.c:519`–`:521`) and libdisplay-info (`548330bca9bd`,
    /// `edid.c:344`–`:349`) skip it.
    #[default]
    Unused,
    /// Decoded, 248 pixels wide, as Linux DRM (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:3360`–`:3366`, `:3423`–`:3427`), the X server
    /// (`3e446104fe60`, `hw/xfree86/ddc/edid.h:168`–`:172`) and NVIDIA open-gpu-kernel-modules
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edid.c:465`–`:466`,
    /// `nvt_dmt.c:201`–`:203`) read it.
    Decode,
}

/// Whether a standard timing whose first byte is `01h`, and second byte is not `01h`, is
/// decoded: by VESA E-EDID A.2 Table 3.19 it is 256 pixels wide (`01 01` is unused).
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Standard256Pixels {
    /// Decoded, 256 pixels wide, as the standard has it and libdisplay-info (`548330bca9bd`,
    /// `edid.c:340`–`:349`) and Linux DRM / the X server (`4dce97c6c265`,
    /// `drivers/gpu/drm/drm_edid.c:3356`–`:3366`) read it.
    #[default]
    Decode,
    /// Skipped, as edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:606`–`:610`), fbdev (Linux `4dce97c6c265`,
    /// `drivers/video/fbdev/core/fbmon.c:519`–`:521`) and NVIDIA open-gpu-kernel-modules
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edid.c:465`–`:466`) skip it.
    Skip,
}

/// Whether the standard timing code `20h 20h` is decoded or unused.
///
/// By VESA E-EDID A.2 Table 3.19 it is 504 pixels wide at 92 Hz, with aspect bits `00` (504 × 315
/// from EDID 1.3); only `01 01` is unused.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StandardAsciiSpaces {
    /// Decoded, as the standard has it and every implementation surveyed but one lineage
    /// reads it.
    #[default]
    Decode,
    /// Unused, as Linux DRM (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:3356`–`:3366`:
    /// "Some old monitors fill with ascii space (0x20) instead") and the X server
    /// (`3e446104fe60`, `hw/xfree86/ddc/edid.h:168`–`:170`) treat it.
    Unused,
}

/// How a standard timing's aspect bits `00` are read: for a code VESA DMT does not list, and
/// under a size-and-rate [`StandardDmtMatch`] for every code. Under
/// [`StandardDmtMatch::ByCode`], the default, a code DMT lists is its DMT entry whatever this
/// says.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StandardAspect00 {
    /// 16:10 from EDID 1.3, 1:1 before it, as note 2 of VESA E-EDID A.2 Table 3.19 records
    /// and edid-decode (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-base-block.cpp:620`–`:628`), fbdev (Linux `4dce97c6c265`,
    /// `drivers/video/fbdev/core/fbmon.c:526`–`:530`), Linux DRM
    /// (`drivers/gpu/drm/drm_edid.c:3431`–`:3435`) and NVIDIA open-gpu-kernel-modules
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edid.c:420`) read it.
    #[default]
    ByVersion,
    /// 16:10 in every EDID version, as libdisplay-info reads it (`548330bca9bd`,
    /// `edid.c:1484`–`:1497`).
    SixteenTen,
}

/// How a standard timing is matched to a VESA DMT entry.
///
/// VESA E-EDID A.2 §3.9 identifies a standard timing "by a unique 2-byte code" and refers to
/// VESA DMT for the codes of DMT timings (DMT 1.13 Table 2-1). The size-and-rate readings
/// instead look up the size and rate the code decodes to (aspect `00` as
/// [`StandardAspect00`] says), so an entry DMT gives no 2-byte code can match, and they choose
/// between an entry with reduced blanking and one without where DMT has both for a size and
/// rate. A standard timing that matches no entry is its size and rate only, in every
/// reading.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StandardDmtMatch {
    /// By the 2-byte code, in every EDID version, as the standard has it and edid-decode
    /// (v4l-utils `d2e89246cefc`, `utils/edid-decode/parse-base-block.cpp:612`), fbdev (Linux
    /// `4dce97c6c265`, `drivers/video/fbdev/core/fbmon.c:504`–`:516`) and libdisplay-info
    /// (`548330bca9bd`, `dmt.c:59`–`:67`) match it.
    #[default]
    ByCode,
    /// By size and rate as Linux DRM does (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:3474`–
    /// `:3483`): when the monitor supports reduced blanking, an entry with it first, then one
    /// without; otherwise only an entry without it.
    ///
    /// - An entry has reduced blanking when its horizontal blanking is 160, its sync ends 80
    ///   pixels after the active area and is 32 wide, and its vertical front porch is 3
    ///   (`mode_is_rb`, `:3080`–`:3086`). DMT's 1600 × 900 and 2048 × 1152 @ 60 Hz (0x53,
    ///   0x54), which DMT marks reduced blanking with a wider blanking, are without it here.
    /// - The monitor supports reduced blanking, in EDID 1.4 and later, when a Display Range
    ///   Limits descriptor declares CVT support and CVT reduced blanking
    ///   ([`EdidFacts::range_limits_cvt_reduced_blanking`]; `:3203`–`:3216`); before EDID 1.4,
    ///   when its input is digital ("For EDID 1.3, we guess, badly.", `:3218`–`:3230`).
    /// - The rate is the entry's computed from its pixel clock and totals, rounded to the
    ///   hertz, twice the frame rate for an interlaced entry (`drm_mode_find_dmt`,
    ///   `:3100`–`:3122`, `drivers/gpu/drm/drm_modes.c:1287`–`:1308`). So DMT's 640 × 480 @
    ///   72 Hz (0x05, 72.8 Hz) matches no standard timing, and 1024 × 768 @ 87 Hz matches the
    ///   interlaced 0x0F.
    ///
    /// The X server, whose code Linux's comes from, matches the same entries
    /// (`3e446104fe60`, `hw/xfree86/modes/xf86EdidModes.c:53`–`:68`, `:417`–`:445`) for those
    /// its table has: it stops at 0x50, and computes a timing for 1280 × 720, 1600 × 900,
    /// 1920 × 1080 and 2048 × 1152 @ 60 Hz, which piaf does not.
    SizeAndRateReducedWhenSupported,
    /// By size and rate as NVIDIA open-gpu-kernel-modules does (`a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_dmt.c:229`–`:265`, `:268`–`:303`: "if we couldn't find
    /// a DMT with regular blanking, try the DMT with reduced blanking next"): an entry without
    /// reduced blanking first, then one with it, whatever the monitor supports. The rate is the
    /// entry's nominal one and only progressive entries match (NVIDIA lists 0x0F at 43 Hz,
    /// `nvt_dmt.c:67`), so 640 × 480 @ 72 Hz matches 0x05 and 1024 × 768 @ 87 Hz matches
    /// nothing. NVIDIA's table also holds two 640 × 400 timings of its own (ID 0,
    /// `nvt_dmt.c:147`–`:154`); piaf has none, and reads those codes as size and rate.
    SizeAndRateNormalFirst,
}

/// Which bits of a DisplayID 1.x Display Interface Data Block's content protection byte are
/// read (DisplayID 1.3 §4.12.4, Table 4-57: the method in bits 2:0, bits 7:3 reserved).
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InterfaceContentProtectionField {
    /// Bits 2:0, as the standard defines the field and NVIDIA open-gpu-kernel-modules reads it
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/displayid.h:574`,
    /// `NVT_DISPLAYID_INTERFACE_CONTENT 2:0`).
    #[default]
    Bits2To0,
    /// Bits 3:0, as edid-decode reads it (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:856`, `x[8] & 0xf`): a set reserved bit 3
    /// gives a reserved code, `8`–`15`.
    Bits3To0,
}

impl InterfaceContentProtectionField {
    /// The field [`Bits3To0`][Self::Bits3To0] reads.
    pub(crate) const BITS_3_TO_0_MASK: u8 = 0x0F;
}

/// Which eye bit 0 of a Stereo Display Interface block's dual interface parameter names
/// (DisplayID 1.3 §4.13.5; 2.0 Table 4-33 and 2.1a Table 4-36 the same).
///
/// A setting: it never warns. NVIDIA keeps the bit without naming an eye
/// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edidext_displayid.c:1204`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoDualInterfaceEye {
    /// 1 = this interface carries the left-eye view, 0 = the right, as the standard defines it.
    #[default]
    Bit0Left,
    /// 1 = the right-eye view, 0 = the left, as edid-decode reads it (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:938`–`:939`).
    Bit0Right,
}

/// How bit 0 of a Stereo Display Interface block's stacked frame parameter is read (DisplayID
/// 1.3 §4.13.7: 0 = the top is the left-eye view, 1 reserved; 2.0 Table 4-35 and 2.1a Table
/// 4-38 the same).
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoStackedFrame {
    /// 1 is [`StackedFrameViews::Reserved`](display_types::StackedFrameViews::Reserved), as the
    /// standard reserves it.
    #[default]
    Reserved,
    /// 1 is [`RightOnTop`](display_types::StackedFrameViews::RightOnTop), as edid-decode reads
    /// it (v4l-utils `d2e89246cefc`, `utils/edid-decode/parse-displayid-block.cpp:953`–`:954`).
    RightOnTop,
    /// The parameter is not read ([`NotRead`](display_types::StackedFrameViews::NotRead)): NVIDIA
    /// open-gpu-kernel-modules keeps the method code without it (`a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_edidext_displayid.c:1190`, no case for `05h` in
    /// `:1191`–`:1214`).
    NotRead,
}

/// Which codes of a base block CVT 3 Byte Code descriptor (`F8h`) are unused, so neither
/// recorded in `timing_bits` nor decoded (VESA E-EDID A.2 §3.10.3.8, Table 3.35).
///
/// A setting: it never warns. A code that is read with byte 0 `00h`, a reserved value, gives
/// [`EdidWarning::Cvt3ByteReservedLines`][crate::EdidWarning::Cvt3ByteReservedLines].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cvt3ByteUnused {
    /// Codes #2–#4 when all three bytes are `00h`, the standard ("If not defined then enter
    /// (00 00 00)h", which code #1 does not have); code #1 is always read. As edid-decode
    /// (v4l-utils `d2e89246cefc`, `utils/edid-decode/parse-base-block.cpp:424`–`:425`) and
    /// libdisplay-info (`548330bca9bd`, `edid.c:955`–`:958`) read it.
    #[default]
    AllZeroAfterFirst,
    /// Any code whose three bytes are `00h`, code #1 included, as Linux reads it
    /// (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:4080`–`:4086`).
    AllZero,
    /// Any code whose byte 0 is `00h`, as NVIDIA open-gpu-kernel-modules reads it
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edid.c:825`).
    FirstByteZero,
}

/// Whether a base block CVT 3 Byte Code descriptor's codes are decoded into modes. The codes
/// are recorded in `timing_bits` either way, as read.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cvt3ByteCodes {
    /// Decoded, as the standard defines them (VESA E-EDID A.2 §3.10.3.8).
    #[default]
    Read,
    /// Not decoded, as the X server decodes none: `get_cvt_timing_section` is handed the
    /// descriptor's start, whose bytes 0–2 are `00h`, and returns before the first code
    /// (`3e446104fe60`, `hw/xfree86/ddc/interpret_edid.c:506`–`:507`, `:600`–`:602`).
    Ignore,
}

/// How byte 3 bit 7 of a DisplayID Type I timing (tag `03h`) is read in a block of revision 2
/// or later. DisplayID 1.3 defines the bit as "Preferred 'Detailed' Timing" (§4.4.1) and
/// defines revisions 0 and 1 only, which every implementation reads that way.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayIdTypeIBit7 {
    /// Preferred in every revision, as the standard defines the bit and libdisplay-info,
    /// Linux and NVIDIA read it.
    #[default]
    Preferred,
    /// Preferred below revision 2; from revision 2, YCbCr 4:2:0 support, as edid-decode reads
    /// it, because it decodes Type I with the Type VII decoder (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:339`–`:342` and `:365`, called with the
    /// block's revision at `:2591`). The timing is then not recorded as preferred and its
    /// mode sets `y420`.
    Ycbcr420FromRevision2,
}

/// Whether the preferred bit of DisplayID Type III and Type V timings (byte 0 bit 7; DisplayID
/// 1.3 §4.4.3, §4.4.5) is read.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayIdShortPreferred {
    /// Read, as the standard defines the bit.
    #[default]
    Read,
    /// Not read, as NVIDIA open-gpu-kernel-modules decodes both types and ignores the bit
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edidext_displayid.c:700`–`:702`, where
    /// Type III's read is commented out, and `:818`–`:835` for Type V). No Type III or Type V
    /// timing is recorded as preferred.
    Ignore,
}

/// How byte 3 bit 7 of a DisplayID 2 Type VII timing (tag `22h`) is read by block revision.
///
/// A setting: it never warns. It applies to Type VII in a DisplayID section; the Type VII
/// timing of a CTA-861 T7VTDB has its own reading.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayIdTypeViiBit7 {
    /// Preferred in revisions 0 and 1, YCbCr 4:2:0 support from revision 2, as DisplayID 2.1a
    /// §4.3.1 (Table 4-18), edid-decode and NVIDIA read it.
    #[default]
    ByRevision,
    /// Preferred in every revision, as Linux reads it: its decoder takes no revision
    /// (`4dce97c6c265`, `drivers/gpu/drm/drm_edid.c:7094`–`:7095`, decoder at `:7054`–`:7056`).
    /// A revision 2 timing is then recorded as preferred and its mode sets no `y420`.
    AlwaysPreferred,
}

/// How byte 3 bit 7 of the Type VII descriptor in a CTA-861 Type VII Video Timing Data Block
/// (extended tag `22h`) is read. The descriptor is DisplayID 2.1a §4.3.1's, where the bit is
/// "YCC 420 Support" from block revision 2 (Table 4-18); the CTA data block's own revision
/// (bits 2:0 of its first byte) does not pick the reading, so the implementations differ.
///
/// A setting: it never warns. It applies to the block in a CTA-861 extension and in a
/// DisplayID CTA block (`81h`) alike; a DisplayID section's Type VII has
/// [`DisplayIdTypeViiBit7`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum T7vtdbBit7 {
    /// YCbCr 4:2:0 support at any pixel clock: the mode sets `y420`, as edid-decode, which
    /// decodes the descriptor with revision 2 (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-cta-block.cpp:2662`), reads it. NVIDIA reads it as 4:2:0 too,
    /// with the condition [`Ycbcr420AboveMinimumPixelClock`][Self::Ycbcr420AboveMinimumPixelClock]
    /// names.
    #[default]
    Ycbcr420,
    /// YCbCr 4:2:0 support only above a pixel clock of 590,000 kHz, as NVIDIA reads it
    /// (`a4b95f6a2db0`, `src/common/modeset/timing/nvt_edidext_861.c:4006`, with
    /// `NVT_HDMI_YUV_420_PCLK_SUPPORTED_MIN` at `src/common/modeset/timing/nvtiming.h:560`):
    /// the mode sets `y420` when the bit is set and its pixel clock is strictly greater, and
    /// not otherwise, so a timing at or below it is read as neither 4:2:0 nor preferred.
    /// NVIDIA's comment at the constant says "equal or larger", and its code compares with
    /// `>`; the code is followed. NVIDIA applies the same condition to a T8VTDB's, a
    /// T10VTDB's and a Video Format Preference Data Block's 4:2:0 flags (`:785`, `:4067`,
    /// `:4128`), which piaf keeps as the block's own fields, not on a mode.
    Ycbcr420AboveMinimumPixelClock,
    /// Preferred: the block's source is recorded as preferred and the mode sets no `y420`,
    /// as libdisplay-info reads it (`548330bca9bd`, `cta.c:1956` and `:1975`, with
    /// `displayid.c:166`).
    Preferred,
}

/// Whether a Stereo Display Interface block's timing-code lists are read (DisplayID 1.3
/// Table 4-63: present when bit 6 of the revision byte is set).
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoTimingCodes {
    /// Read, as the standard defines them and edid-decode reads them (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:963`–`:995`).
    #[default]
    Read,
    /// Not read, as NVIDIA open-gpu-kernel-modules does not read them (`a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_edidext_displayid.c:1176`–`:1217`).
    Ignore,
}

/// Whether the codes of a stereo timing-code list whose type is reserved (bits 7:6 = `11b`)
/// are kept.
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoReservedCodeType {
    /// Kept, with
    /// [`StereoTimingCodeType::Reserved`](display_types::StereoTimingCodeType::Reserved).
    #[default]
    Keep,
    /// Dropped, as edid-decode prints none of them (v4l-utils `d2e89246cefc`,
    /// `utils/edid-decode/parse-displayid-block.cpp:976`–`:991`).
    Drop,
}

/// Which Stereo Display Interface blocks are kept (DisplayID 1.3 §4.13 allows several).
///
/// A setting: it never warns.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoBlocks {
    /// Every block, in order, as the standard allows and edid-decode decodes them.
    #[default]
    Every,
    /// The last block of each tag only, as NVIDIA keeps it: each block overwrites the one
    /// before (NVIDIA open-gpu-kernel-modules `a4b95f6a2db0`,
    /// `src/common/modeset/timing/nvt_edidext_displayid.c:225`–`:256`, `:1190`). Where the last
    /// block's method has no case there, NVIDIA keeps the parameters of an earlier block; piaf
    /// keeps none.
    LastOnly,
}

/// Facts about an EDID that decoders need before they reach the block that carries them.
///
/// Gathered once, before the base block is decoded.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EdidFacts {
    /// A CTA-861 extension block's Video Data Block lists VIC 39, with or without the
    /// native bit.
    pub cta_lists_vic_39: bool,
    /// A Display Range Limits descriptor declares CVT support and CVT reduced blanking, in one
    /// of the slots Linux DRM looks in ([`edid_facts`][crate::edid_facts]). Read from the
    /// bytes: a setting that drops the descriptor's limits does not change it.
    pub range_limits_cvt_reduced_blanking: bool,
    /// How many SVDs the CTA-861 extension blocks declare, in all: the SVDs of the CTA
    /// blocks inside DisplayID extensions are numbered from it on
    /// ([`edid_facts`][crate::edid_facts]). A context without it numbers them from 0.
    pub cta_extension_svds: u16,
    /// How many of `cta_extension_svds` are 00h bytes, which
    /// [`SvdZeroByte::Skipped`] takes out of the numbering.
    pub cta_extension_svd_zero_bytes: u16,
    /// How many YCbCr 4:2:0 Video Data Block VICs the CTA-861 extension blocks declare, in
    /// all, which the DisplayID CTA blocks' are numbered on from. Counted with `alloc` only,
    /// as bare `no_std` builds do not decode the block.
    pub cta_extension_y420_vics: u16,
}

impl EdidFacts {
    /// No fact established: the default.
    pub const fn new() -> Self {
        Self {
            cta_lists_vic_39: false,
            range_limits_cvt_reduced_blanking: false,
            cta_extension_svds: 0,
            cta_extension_svd_zero_bytes: 0,
            cta_extension_y420_vics: 0,
        }
    }
}

/// The options and the facts one decoding run carries to every decoder.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DecodeEnv {
    pub options: DecodeOptions,
    pub facts: EdidFacts,
}

impl DecodeEnv {
    pub(crate) const fn new(options: DecodeOptions, facts: EdidFacts) -> Self {
        Self { options, facts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_options_have_every_default() {
        let options = DecodeOptions::new();
        assert_eq!(options, DecodeOptions::default());
        assert_eq!(options.dtd_border_policy, DtdBorderPolicy::Unsettled);
        assert_eq!(options.dtd_interlace_policy, DtdInterlacePolicy::Unsettled);
        assert_eq!(
            options.displayid_interlace_policy,
            DisplayIdInterlacePolicy::Unsettled
        );
        assert_eq!(options.type_iii_rate_policy, TypeIiiRatePolicy::Unsettled);
        assert_eq!(options.vic39_dtd, Vic39Dtd::Recognise);
        assert_eq!(options.svd_221_to_235, Svd221To235::AsByte);
        assert_eq!(options.y420_vdb_native_svd, Y420VdbNativeSvd::Read);
        assert_eq!(options.svd_zero_byte, SvdZeroByte::KeepsPosition);
        assert_eq!(
            options.established_interlaced,
            EstablishedInterlaced::Interlaced
        );
        assert_eq!(options.established_non_dmt, EstablishedNonDmt::SizeAndRate);
        assert_eq!(options.established_1152x870, Established1152x870::AsNamed);
        assert_eq!(
            options.established_iii_version,
            EstablishedIiiVersion::AnyVersion
        );
        assert_eq!(
            options.interlaced_rate_half_line,
            InterlacedRateHalfLine::Include
        );
        assert_eq!(options.type_iii_interlace, TypeIiiInterlace::Honour);
        assert_eq!(options.standard_248_pixels, Standard248Pixels::Unused);
        assert_eq!(options.standard_256_pixels, Standard256Pixels::Decode);
        assert_eq!(options.standard_ascii_spaces, StandardAsciiSpaces::Decode);
        assert_eq!(options.standard_aspect_00, StandardAspect00::ByVersion);
        assert_eq!(options.standard_dmt_match, StandardDmtMatch::ByCode);
        assert_eq!(
            options.displayid_type_i_bit_7,
            DisplayIdTypeIBit7::Preferred
        );
        assert_eq!(
            options.displayid_short_preferred,
            DisplayIdShortPreferred::Read
        );
        assert_eq!(
            options.displayid_type_vii_bit_7,
            DisplayIdTypeViiBit7::ByRevision
        );
        assert_eq!(options.t7vtdb_bit_7, T7vtdbBit7::Ycbcr420);
        assert_eq!(
            options.type_vii_aspect_code_8,
            TypeViiAspectCode8::Calculate
        );
        assert_eq!(options.dtd_aspect_image_size, DtdAspectImageSize::AsAspect);
        assert_eq!(options.hdr_luminance_zero, HdrLuminanceZero::NotIndicated);
    }

    #[test]
    fn builders_set_their_field() {
        let options = DecodeOptions::new()
            .with_dtd_interlace_policy(DtdInterlacePolicy::Fixed(
                DtdInterlaceReading::FieldLinesAtCeaSizes,
            ))
            .with_displayid_interlace_policy(DisplayIdInterlacePolicy::Fixed(
                DisplayIdInterlaceReading::FrameHalved,
            ))
            .with_type_iii_rate_policy(TypeIiiRatePolicy::Fixed(TypeIiiRate::Frame))
            .with_vic39_dtd(Vic39Dtd::Never)
            .with_svd_221_to_235(Svd221To235::LowSevenBits)
            .with_y420_vdb_native_svd(Y420VdbNativeSvd::Invalid)
            .with_svd_zero_byte(SvdZeroByte::Skipped)
            .with_established_interlaced(EstablishedInterlaced::Progressive)
            .with_established_non_dmt(EstablishedNonDmt::LinuxTimings)
            .with_established_1152x870(Established1152x870::Dmt1152x864)
            .with_established_iii_version(EstablishedIiiVersion::FromEdid14)
            .with_interlaced_rate_half_line(InterlacedRateHalfLine::Omit)
            .with_type_iii_interlace(TypeIiiInterlace::Ignore)
            .with_standard_248_pixels(Standard248Pixels::Decode)
            .with_standard_256_pixels(Standard256Pixels::Skip)
            .with_standard_ascii_spaces(StandardAsciiSpaces::Unused)
            .with_standard_aspect_00(StandardAspect00::SixteenTen)
            .with_standard_dmt_match(StandardDmtMatch::SizeAndRateNormalFirst)
            .with_hdr_luminance_zero(HdrLuminanceZero::ByFormula);
        assert_eq!(options.hdr_luminance_zero, HdrLuminanceZero::ByFormula);
        assert_eq!(
            options.dtd_interlace_policy,
            DtdInterlacePolicy::Fixed(DtdInterlaceReading::FieldLinesAtCeaSizes)
        );
        assert_eq!(
            options.displayid_interlace_policy,
            DisplayIdInterlacePolicy::Fixed(DisplayIdInterlaceReading::FrameHalved)
        );
        assert_eq!(
            options.type_iii_rate_policy,
            TypeIiiRatePolicy::Fixed(TypeIiiRate::Frame)
        );
        assert_eq!(options.vic39_dtd, Vic39Dtd::Never);
        assert_eq!(options.svd_221_to_235, Svd221To235::LowSevenBits);
        assert_eq!(options.y420_vdb_native_svd, Y420VdbNativeSvd::Invalid);
        assert_eq!(options.svd_zero_byte, SvdZeroByte::Skipped);
        assert_eq!(
            options.established_interlaced,
            EstablishedInterlaced::Progressive
        );
        assert_eq!(options.established_non_dmt, EstablishedNonDmt::LinuxTimings);
        assert_eq!(
            options.established_1152x870,
            Established1152x870::Dmt1152x864
        );
        assert_eq!(
            options.established_iii_version,
            EstablishedIiiVersion::FromEdid14
        );
        assert_eq!(
            options.interlaced_rate_half_line,
            InterlacedRateHalfLine::Omit
        );
        assert_eq!(options.type_iii_interlace, TypeIiiInterlace::Ignore);
        assert_eq!(options.standard_248_pixels, Standard248Pixels::Decode);
        assert_eq!(options.standard_256_pixels, Standard256Pixels::Skip);
        assert_eq!(options.standard_ascii_spaces, StandardAsciiSpaces::Unused);
        assert_eq!(options.standard_aspect_00, StandardAspect00::SixteenTen);
        assert_eq!(
            options.standard_dmt_match,
            StandardDmtMatch::SizeAndRateNormalFirst
        );
    }
}
