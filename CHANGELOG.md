# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Breaking changes

- Built against the next display-types, pinned to a revision of its `develop` until it is
  released. The parts of `DisplayCapabilities` that need `alloc` are read and written through
  methods: `supported_modes()`, `iter_warnings()`, `transfer_characteristic()` and the rest, as
  display-types' changelog says.
- `HdmiForumDsc::bpc16` is read from the HDMI Forum block's DSC byte.
- The serialized forms change as display-types' changelog says: `HdmiForumDsc` and `HdmiVsdb`
  have new fields, so positional data holding either no longer loads, and without `alloc`
  `DisplayCapabilities` writes more fields. piaf does not yet decode the two new `HdmiVsdb`
  fields.
- Without `alloc`, `capabilities_from_edid` reports the parser's and the base block's
  warnings, counted in `warnings_dropped`; they were discarded without a trace. Where another
  dependency turns display-types' `alloc` on, the parser's and the first
  `MAX_STATIC_WARNINGS` of the base block's are kept instead.
- `EdidSource::propagate_parse_warnings`' default counts `parse_warnings_dropped`, as the
  static pipeline does.
- `read::ReadWarning`'s variants are `#[non_exhaustive]`, so that one can gain a field without
  breaking callers. A pattern that takes one apart needs `..`, and code outside the crate can no
  longer build one, in an `assert_eq!` for example: use `matches!`.

### Added

- `GroupStorage`, re-exported from display-types, which `ModeGroups` takes its slots through.
- `Audio3dChannels` and `Audio3dSpeakerAllocation` are exported without `alloc` too.
- `ContentTypes` and `NotAManufacturerId`, re-exported from display-types.
- `base_color_bit_depth`, the base block's color depth where a DisplayID block replaces
  `color_bit_depth`, on `DisplayCapabilities` and `StaticDisplayCapabilities`, and
  `Cea861Capabilities::revision`, the revision of the CTA extension the flags are from.

### Internal

- Integration fixtures for two Samsung TV EDIDs (`samsung_sam`, `samsung_sam_01`).

## [0.12.0] - 2026-12-26

### Breaking changes

- A luminance byte of 0 in the HDR Static Metadata Data Block is read as no value:
  `HdrStaticMetadata`'s `max_luminance`, `max_fall` and `min_luminance` are `None` for it,
  and there is no `min_luminance` without a `max_luminance`. A maximum or frame average of 0
  was `Some(50.0)`, the formula's value, with the minimum worked from a maximum of 50, and a
  minimum byte of 0 was `Some(0.0)`;
  `DecodeOptions::with_hdr_luminance_zero(HdrLuminanceZero::ByFormula)` restores that.
- Four cases in the Display Range Limits descriptor, whose bytes piaf passed through, are no
  longer taken as they stand:
  - The rate offset flags are applied from EDID 1.4, which defines them. On an older EDID a
    set flag added 255 to its rate.
  - A minimum rate offset flag without its maximum's, a reserved combination, is not
    applied. It added 255 to the minimum.
  - A rate byte of 0, which is reserved, is `None` in `min_v_rate`, `max_v_rate`,
    `min_h_rate_khz` or `max_h_rate_khz`. It was `Some(0)`, or `Some(255)` with its offset
    flag. So one end of a range can now be present without the other: a minimum byte of 0
    with a maximum of 60 Hz gives `None` and `Some(60)`. A consumer that checks a range only
    when both ends are present enforces neither there; check each end by itself.
  - A maximum pixel clock byte of 0, which is reserved, is `None` in `max_pixel_clock_mhz`.
    It was `Some(0)`.

  The old decoding takes all four settings together:
  `DecodeOptions::with_range_limit_offsets(RangeLimitOffsets::AnyVersion)`,
  `with_range_limit_lone_min_offset(RangeLimitLoneMinOffset::Apply)`,
  `with_range_limit_zero_rate(RangeLimitZeroRate::AsWritten)` and
  `with_range_limit_zero_pixel_clock(RangeLimitZeroPixelClock::AsWritten)`. Where two cases
  meet in one descriptor, one setting alone does not restore it.

### Added

- `DecodeOptions::hdr_luminance_zero` (`HdrLuminanceZero`): what a luminance byte of 0
  states. `NotIndicated` (the default), as libdisplay-info, GStreamer and NVIDIA read a
  maximum and frame average of 0, and by choice for a minimum of 0; `ByFormula`, as
  edid-decode reads them.
- `EdidWarning::HdrMinLuminanceWithoutMax`: under `NotIndicated`, a minimum luminance byte
  above 0 with a maximum byte of 0, so no `min_luminance` is decoded.
- `DecodeOptions::range_limit_offsets` (`RangeLimitOffsets`): from which EDID version the
  range limits rate offsets are applied. `FromEdid14` (the default), as Linux DRM,
  edid-decode, NVIDIA and libdisplay-info; `AnyVersion`, as the X server; `Never`, as fbdev.
- `EdidWarning::RangeLimitOffsetsBeforeEdid14`: offset flags set below EDID 1.4 and not
  applied.
- `DecodeOptions::range_limit_lone_min_offset` (`RangeLimitLoneMinOffset`): what a minimum
  offset flag without its maximum's does. `Ignore` (the default), as edid-decode and NVIDIA;
  `Apply`, as Linux DRM and the X server; `DropDescriptor`, as libdisplay-info.
- `EdidWarning::RangeLimitMinOffsetWithoutMax`: such a flag, not applied.
- `DecodeOptions::range_limit_zero_rate` (`RangeLimitZeroRate`): what a rate byte of 0
  states. `NotIndicated` (the default), as NVIDIA, the X server and i915 read a maximum of 0,
  and by choice for a minimum; `AsWritten`, the byte as a rate; `DropDescriptor`, as
  libdisplay-info.
- `EdidWarning::RangeLimitZeroRate`: a rate byte of 0 that is not given as a rate.
- `DecodeOptions::range_limit_zero_pixel_clock` (`RangeLimitZeroPixelClock`): what a maximum
  pixel clock byte of 0 states. `NotIndicated` (the default), as Linux DRM, edid-decode,
  NVIDIA and libdisplay-info; `AsWritten`, a maximum of 0.
- `EdidWarning::RangeLimitZeroPixelClock`: such a byte, not given as a maximum.
- `EdidWarning::RangeLimitMinAboveMax`: a range limits minimum rate above its maximum. Both
  are still given as they stand.
- `DecodeOptions::range_limit_inverted_range` (`RangeLimitInvertedRange`): what such a range
  does. `AsWritten` (the default), as Linux DRM, NVIDIA, the X server and edid-decode;
  `DropDescriptor`, as libdisplay-info.
- `DecodeOptions::range_limit_ff_pixel_clock` (`RangeLimitFfPixelClock`): what a maximum
  pixel clock byte of FFh states. `AsWritten` (the default, as before), 2550 MHz, as
  edid-decode, libdisplay-info and NVIDIA; `NotIndicated`, as Linux DRM, and the X server
  on a descriptor without CVT support.

### Internal

- Fuzzing runs the shared workflow in `ashlar-display/.github`, which also opens a weekly
  corpus PR with a signed commit, as the other crates do; it replaces each target's corpus,
  so inputs that minimisation drops are removed.
- Mutation testing (cargo-mutants) runs the shared workflow in `ashlar-display/.github`: on
  pull requests for the changed lines, weekly in full.

## [0.11.0] - 2026-12-21

### Breaking changes

- `preferred_image_size_mm` is `None` when the preferred timing's image size is 16 × 9 mm or
  4 × 3 mm: those sizes declare a 16:9 or 4:3 picture aspect and are no size (VESA E-EDID).
  It reported them as sizes before; `DecodeOptions::with_dtd_aspect_image_size(
  DtdAspectImageSize::AsMillimetres)` restores that.

### Added

- `VideoMode::picture_aspect` is set from the two aspect bits of a standard timing (the base
  block's list, the FAh descriptor and a VTB-EXT block) and of a CVT 3-byte code (the F8h
  descriptor and a VTB-EXT block), as they state it: 16:10, 4:3, 5:4 and 16:9 for a standard
  timing, 4:3, 16:9, 16:10 and 15:9 for a code. Aspect `00` before EDID 1.3 is 1:1 (as
  `standard_aspect_00` reads it), except for a code that is a DMT entry, which has its
  entry's aspect. A VTB-EXT CVT code with aspect `11` is still not decoded.
- `VideoMode::picture_aspect` is set from a DisplayID Type VI timing's aspect multiplier
  (byte 14 of the 17-byte form) when it names one of the eight ratios: the multiplier is the
  ratio in steps of 3/256, which none of the eight (but 1:1) is exactly, so the floor and
  the ceiling of each ratio's value name it. Any other multiplier states no aspect. The
  tolerance is a choice of this crate and display-types; the standard does not say how a
  ratio is rounded into the field.
- `VideoMode::picture_aspect` is set from a Detailed Timing Descriptor's image size of 16 × 9
  mm (16:9) or 4 × 3 mm (4:3), in the base block and in CTA extensions.
  `DecodeOptions::dtd_aspect_image_size` (`DtdAspectImageSize`) reads those two sizes as
  millimetres instead (`AsMillimetres`), as Linux, NVIDIA and edid-decode read every size.

- `VideoMode::picture_aspect` is filled where the data declares an aspect: a DisplayID Type
  I, Type III or Type VII timing's aspect code (the eight ratios), and the CTA video timing
  block's. VIC- and HDMI-VIC-coded modes carry the aspect display-types' tables give them.
  A mode with no declaration has none.
- `DecodeOptions::type_vii_aspect_code_8` (`TypeViiAspectCode8`): what aspect code 8 means
  on a Type VII timing. `Calculate` (the default, the standard's) reduces the active size to
  one of the eight ratios when it is one; `Undefined` gives no aspect, as edid-decode and
  libdisplay-info do. Code 8 on a Type I timing is undefined and gives none.
- `EdidWarning::DisplayIdAspectCodeUnusable { code }`: a DisplayID timing's aspect code is no
  ratio where one is needed: a reserved code (9 to 15) on a Type I, III or VII timing
  (decoded without an aspect), and code 8 or a reserved code on a Type III timing, which
  derives its height from the aspect and is not decoded. A Type III timing with such a code
  was skipped without a warning before.

### Internal

- Coverage runs the shared steps in `ashlar-display/.github`, and the ratchet commit is signed.

## [0.10.0] - 2026-12-17

### Breaking changes

- **display-types 0.8 is required** (was `>=0.7.1, <0.8`). piaf re-exports its types, so a
  dependent that names display-types directly moves to 0.8 with it.
- **A Short Video Descriptor is read as one byte**, in Video Data Blocks and YCbCr 4:2:0
  Video Data Blocks. A byte from 193 to 253 is that VIC (it was read as native, with the VIC
  128 lower), and 0 or 128 is a reserved descriptor (it was read as a prefix that took
  the next byte as its VIC). Every byte keeps an entry in `vics` and `y420_vics`, a reserved
  one as itself and not native, so the positions the Capability Map's bits count are those of
  the block.
- **`ModeSink` gains a required method, `push_displayid_preferred(&mut self, source:
  ModeSource)`**: a custom implementation adds it (ignoring the call is fine). It records the
  source of a DisplayID timing whose preferred bit is set.
- **`StaticDisplayCapabilities` is no longer a `ModeSink`**: its `push_mode` stored a mode in
  address order whatever order the list was kept in, so a mode added after a parse under
  another order landed out of place while `modes_order()` still named the parse's order. A
  mode now goes in by an order: `insert_mode(mode, &order)`, or `caps.sink(&order)` for a
  `StaticContext` driving a handler by hand (`StaticContext::new(&mut caps)` becomes
  `StaticContext::new(&mut caps.sink(&ListOrder)?)`). `push_warning` stays, as an inherent
  method.
- **Stereo Display Interface blocks are kept in `DisplayIdCapabilities::stereo_interfaces`**,
  one `DisplayIdStereoInterface` per block, DisplayID 1.x `0x10` and 2.x `0x27` alike
  (display-types' one type for both). `DisplayCapabilities::stereo_interface` and
  `DisplayIdCapabilities::stereo_interface_v2` are gone, and with them the 1.x types
  `StereoViewingMode` and `StereoSyncInterface`; `DisplayIdStereoInterfaceV2`,
  `StereoViewingMethodV2` and `StereoTimingScopeV2` lose their suffix. Newly re-exported:
  `StereoViewingMethod`, `StereoEye`, `DualInterfaceMirroring`, `StackedFrameViews`.
  `StaticDisplayCapabilities::stereo_interface` takes the new type (4,712 bytes on
  `thumbv7em-none-eabi` at `MAX_MODES = 64`).
- **`DisplayIdInterface` and its types are DisplayID 1.3's** (display-types, re-exported, with
  the new `AnalogInterfaceSubtype`, `InterfaceColorDepths`, `SpreadSpectrumType`,
  `LvdsAttributes` and `DataEnableSettings`): see display-types' changelog and Fixed below.
- **`PowerSequencing`'s fields are DisplayID 1.3's** (display-types, re-exported):
  `t1_min`, `t1_max`, `t2_max`, `t3_max`, `t4_min`, `t5_min`, `t6_min`, with `_us` methods;
  `PowerSequencing::new` is replaced by `from_bytes` (see Fixed).
- **`T7VtdbBlock` has no `y420` flag** (display-types, re-exported): a T7VTDB's revision
  byte is followed by the descriptor, and the second header byte the flag was read from is
  not in the block (see Fixed). `cea.t7_vtdb[i].mode` is unchanged.
- **`ModeSource` is display-types 0.8's**, which piaf re-exports: one variant per kind of
  declaration, each saying where in the EDID the declaration sits. A DTD's source is
  `Dtd { block, area: DtdArea::Descriptors, index }`; `Vic` and `DmtId` are gone, and a
  source's code is read with `vic()`, `hdmi_vic()` and `dmt_id()`. display-types' changelog
  maps the old variants to the new ones.
- **An SVD's source is `Svd { block, index, vic }`, and a YCbCr 4:2:0 Video Data Block
  VIC's `Y420Vdb { block, index, vic }`** (both were `Vic(n)`, so a 4:2:0-only VIC looked
  like an SVD). `block` is the EDID block holding the data block, a CTA-861 extension or a
  DisplayID extension's CTA block (`0x81`); `index` is the VIC's position in
  `Cea861Capabilities::vics` or `y420_vics`, one list across the EDID's CTA-861 data, so it
  finds the SVD's native flag and the bit of a YCbCr 4:2:0 Capability Map that names it.
  Every pipeline and build numbers as Linux DRM does: the CTA-861 extensions' VICs in block
  order, then the DisplayID CTA blocks' in block order, whatever order the blocks sit in or
  the handlers run in. As for a DTD, a VIC decoded without a block number
  (`ExtensionHandler::process` called directly) has no source.
- **A DisplayID CTA block's VICs follow every CTA-861 extension's in `vics` and
  `y420_vics`**, also where the DisplayID extension comes first or its handler runs first;
  each list held the VICs in the order the handlers decoded them.
- **An Established Timings I or II mode's source is `Established { timing }`, and an
  Established Timings III mode's `EstablishedIii { slot, timing }`** (both had none): the
  bit, and for III the descriptor slot (0–3), the same under every `established_*` option,
  which change only the mode a bit decodes to.
- **A standard timing's source is `Standard { place, index, dmt_id }`** (it had none):
  `place` `None` for bytes 26h–35h, or the FAh descriptor's slot; `index` the code's
  position there, unused codes counted; `dmt_id` the DMT ID DMT 1.13 Table 2-1 gives the
  code, `None` for a code DMT does not list, whatever `standard_dmt_match` decodes it as.
- **A CVT 3-byte code's modes are sourced `Cvt3Byte { place, index, rate }`** (they had
  none): one per supported rate bit, `place` the F8h descriptor's slot and `index` the
  code's position (0–3). 60 Hz and 60 Hz reduced blanking read as the same timing, and each
  is kept with its own `rate`.
- **A CTA VTB-EXT data block's timings are sourced** (they had none), in `supported_modes`
  and in `vtb_ext`: its Detailed Timing Blocks `Dtd { block, area: DtdArea::VtbExt, index }`,
  its CVT 3-byte codes `Cvt3Byte` and its standard timings `Standard`, both with
  `place: DescriptorPlace::VtbExt { block }`; `block` the CTA extension, `index` the
  position among the data block's timings of that kind. Every declaration is kept, a timing
  declared twice once per declaration (the block used to list it once, the first kept).
- **A DisplayID timing's source is `DisplayId { block, container: Section, timing, index,
  code }`**: `block` the EDID block holding the DisplayID section, `timing` the data block's
  type, and `index` the declaration's position among the block's declarations of that type,
  counted on across data blocks of the type, those that decode to no mode included.
  Detailed and short timings (Type I, II, III, V, VI, VII, IX) had none and have `code:
  None`. Coded ones (Type IV, Type VIII, the VESA and CTA timing bitmaps) were sourced by
  their table and now carry their code (`TimingCode::Dmt`, `Vic` or `HdmiVic`); an HDMI VIC
  had none. A bitmap's `index` is its bit's. In both pipelines; without a block number
  (`ExtensionHandler::process` called directly) there is no source.
- **A DisplayID timing carried in a CTA data block (T7VTDB, T8VTDB, T10VTDB) is sourced
  `DisplayId { block, container: CtaDataBlock, timing, index, code }`** (they had none, a
  T8VTDB code its table's `Table(..)`), in `supported_modes` and in `Cea861Capabilities`'
  `t7_vtdb` and `t8_vtdb`: `block` the CTA extension, `index` the position among the
  collection's timings of that type (a T7VTDB's one descriptor counted whether or not it
  decodes, each code a T8VTDB reads, each T10VTDB descriptor), and a T8VTDB's `code` its DMT
  code; inside a DisplayID CTA block (`0x81`), `block` is the DisplayID extension. These
  blocks are decoded in alloc builds only, as before.
- **Every declaration is kept; modes are no longer merged.** `supported_modes` (both
  pipelines) holds one entry per declaration, each with its source and its own timing: a
  mode declared as an established timing, a standard timing, a DTD and an SVD is four
  entries. piaf used to keep one entry per mode, by width, height, scan, rate to the hertz
  and frame total, the one a DTD, a timed or a sourced declaration took over. Which
  declarations are one mode is the caller's choice now, with display-types'
  `group_modes`. `StaticDisplayCapabilities::modes_dropped` counts every declaration that
  did not fit, a repeated mode included. The upgrade: a consumer that wants one entry per
  mode groups the list with `mode_groups` (both outputs; `ExactTiming` or its own rule) and
  takes each group's representative: `representative(&DetailOrder)` (a DTD, then a
  declaration with a timing, then one with a source) ranks as 0.9.0's merge did, so in a
  group 0.9.0 also formed it is the entry 0.9.0 kept, and a driver listing one mode per
  group comes closest to 0.9.0's list with it. `ExactTiming` keeps apart what 0.9.0 merged
  by rate to the hertz (a 59.94 Hz DTD and a 60 Hz VIC) or by frame total (two DTDs that
  differ only in their porches); a rule of the caller's own can join them.
- **`capabilities_from_edid_static_with_options` takes the `ModeOrder` its modes are kept
  in**, a fourth argument (`&ListOrder` keeps address order, as before) and a third generic
  parameter. Each mode is stored where the order ranks it as it arrives, address order inside
  its ties, and a full list keeps the first `N` by the order: it makes room by dropping the
  entry that ranks last. Under `ListOrder` that is now the last `N` in address order whatever
  the handlers' order; a full list used to drop the last pushed, and with `alloc` the
  handlers run by tag, so where extension tags interleave it could drop an earlier block's
  modes and keep a later one's.
- **`capabilities_from_edid_with_options` takes the `ModeOrder` its modes are kept in**
  too, a fourth argument and a second generic parameter: the address-ordered list is sorted
  by it, stably (`sort_modes`), so both pipelines give the same list in every order, and
  `DisplayCapabilities::modes_order` records its kind. Pass `&ListOrder` for the list as
  before. Without `alloc` the output has no mode list and the order is not used.
- **The base block's modes come in byte order, in both pipelines:** the established
  timings, the standard timings, then the four 18-byte descriptors by slot, each a detailed
  timing or a display descriptor's modes (Established Timings III, CVT 3-byte codes,
  standard timings). Alloc builds listed the display descriptors' modes first and the
  detailed timings last; bare `no_std` the detailed timings before the display descriptors,
  whatever their slots.
- **The extensions' modes come in block order, in every pipeline and build**, however the
  extension tags interleave: once every handler has run, the list is sorted, stably, by the
  block each mode's source names (`ModeSource::block`), modes without one last. Alloc
  builds listed them by handler, so a DisplayID extension's modes came after every CTA-861
  extension's whatever the blocks' order.

### Added

- **`DecodeOptions::svd_zero_byte` (`SvdZeroByte`)**: `Skipped` gives a 00h byte of a Video
  Data Block no position, so later SVDs move up one, as HiSilicon's HDMI driver does, for a
  caller that replaces it. The default keeps its position. **`EdidFacts` gains
  `cta_extension_svd_zero_bytes`**, which the numbering of DisplayID CTA blocks' SVDs needs.
- **`DecodeOptions::y420_vdb_native_svd` (`Y420VdbNativeSvd`)**: `Invalid` gives the bytes
  129–192 of a YCbCr 4:2:0 Video Data Block no timing, as HiSilicon's HDMI driver does, for a
  caller that replaces it. The default reads them as VICs 1–64.
- **`DecodeOptions::svd_221_to_235` (`Svd221To235`)**: `LowSevenBits` reads the Short
  Video Descriptor bytes 221–235 as VICs 93–107, as Qualcomm's msm8998 driver does, for a
  caller that replaces it. The default reads each as itself, a VIC that names no timing.
- **Three DisplayID preferred-bit settings** on `DecodeOptions`: `displayid_type_i_bit_7`
  (`DisplayIdTypeIBit7`: `Preferred`, the standard's, by default; edid-decode's
  `Ycbcr420FromRevision2`, which reads Type I's bit as 4:2:0 support from block revision 2),
  `displayid_short_preferred` (`DisplayIdShortPreferred`: `Read` by default; NVIDIA's `Ignore`
  for Types III and V) and `displayid_type_vii_bit_7` (`DisplayIdTypeViiBit7`: `ByRevision`,
  the standard's, by default; Linux's `AlwaysPreferred`). Each has a `with_` builder.
- **`t7vtdb_bit_7` setting** on `DecodeOptions` (`T7vtdbBit7`): how byte 3 bit 7 of a
  CTA-861 T7VTDB's descriptor is read, in a CTA extension and in a DisplayID CTA block alike.
  `Ycbcr420` by default (edid-decode); NVIDIA's `Ycbcr420AboveMinimumPixelClock` sets `y420`
  only when the pixel clock is above 590,000 kHz; libdisplay-info's `Preferred` records the
  block's source in `displayid_preferred` and sets no `y420`. It has a `with_t7vtdb_bit_7`
  builder.
- **The DisplayID preferred bit, recorded**: `DisplayCapabilities::displayid_preferred` and
  `StaticDisplayCapabilities::displayid_preferred`, in every build, hold the `ModeSource` of
  each DisplayID timing whose preferred bit is set, in address order (capacity 8, overflow
  counted in `dropped()`), whether or not the timing gave a mode. Read from Types I and II
  (DisplayID 1.3 §4.4.1, §4.4.2), III and V (§4.4.3, §4.4.5), VI (§4.4.6) and, in block
  revisions 0 and 1, VII (2.1a §4.3.1), and, under `t7vtdb_bit_7 = Preferred`, from a T7VTDB
  (also in bare `no_std`, which decodes no T7VTDB timing). Which timing `preferred_timing`
  names is unchanged.
- **Two CVT 3-byte code settings** on `DecodeOptions`: `cvt_3_byte_unused`
  (`Cvt3ByteUnused`: `AllZeroAfterFirst`, the standard's, by default; Linux's `AllZero`;
  NVIDIA's `FirstByteZero`, piaf's earlier reading) and `cvt_3_byte_codes` (`Cvt3ByteCodes`:
  `Read`, or the X server's `Ignore`, which decodes no mode and keeps the timing bits).
- **`EdidWarning::Cvt3ByteReservedLines { slot, index }`**: a CVT 3-byte code read with
  byte 0 `00h`, a value VESA E-EDID reserves; the code is decoded anyway, as edid-decode and
  libdisplay-info decode it.
- **Adding modes to `StaticDisplayCapabilities` after the parse:** `insert_mode(mode, &order)`
  stores a mode where the order ranks it, as the pipeline does, and refuses one given with
  an order of another kind than `modes_order()` with the new `OrderMismatch { kept, given }`
  (an empty list takes the order's kind); `sink(&order)` returns the new `OrderedSink`, a
  `ModeSink` with the same check; `set_modes(modes, kind)` replaces the list with one the
  caller orders itself and records the kind it states, counting the modes that do not fit.
- **Five Stereo Display Interface settings** on `DecodeOptions`, each defaulting to the
  standard: `stereo_dual_interface_eye` (`StereoDualInterfaceEye`: `Bit0Left`, or edid-decode's
  `Bit0Right`), `stereo_stacked_frame` (`StereoStackedFrame`: `Reserved`, edid-decode's
  `RightOnTop`, NVIDIA's `NotRead`), `stereo_timing_codes` (`StereoTimingCodes`: `Read`, or
  NVIDIA's `Ignore`), `stereo_reserved_code_type` (`StereoReservedCodeType`: `Keep`, or
  edid-decode's `Drop`) and `stereo_blocks` (`StereoBlocks`: `Every`, or NVIDIA's
  `LastOnly`).
- **`EdidWarning::DisplayIdBlockRevision { tag, revision, expected }`**: a Stereo Display
  Interface block whose revision (bits 2:0) is not 1 (`0x10`) or 0 (`0x27`); the block is
  decoded anyway. `DisplayIdBlockLength` is raised for a Stereo Display Interface block too
  short for its method's parameters, or whose timing-code lists run past its end.
- **`EdidWarning::DisplayIdBlockLength { tag, length, expected }`**: a DisplayID data block
  skipped because its payload is not the length its tag's layout defines, raised for the
  Interface Power Sequencing (`0x0D`, 6 bytes) and Display Interface (`0x0F`, 10 bytes)
  blocks, which edid-decode reports as failing too.
- **`DecodeOptions::interface_content_protection`** (`InterfaceContentProtectionField`): which
  bits of a DisplayID Display Interface block's content protection byte are read. `Bits2To0`,
  the default, is the standard (DisplayID 1.3 §4.12.4) and NVIDIA's reading; `Bits3To0` is
  edid-decode's, which reads reserved bit 3 into a reserved code.
- **`mode_groups(&rule)` on both outputs**, the declarations grouped into modes by a
  `ModeMatch` (display-types' `group_modes`), every stored mode in one group:
  `DisplayCapabilities::mode_groups` (display-types, `alloc`) and
  `StaticDisplayCapabilities::mode_groups`, whose storage is `MAX_MODES` slots of 2 bytes
  inside the returned value. piaf re-exports the grouping types: `ModeMatch`,
  `ModeMatchExt`, `MatchKind`, `ExactTiming`, `TimingFields`, `group_modes`, `ModeGroups`,
  `ModeGroup`, `Groups` and `GroupSlot`. `StaticDisplayCapabilities::iter_modes` is
  `Clone`, so a list can be walked twice.
- **The orders a mode list is kept in, re-exported from display-types**: `ModeOrder`, its
  presets `ListOrder`, `EEdidOrder` and `DetailOrder`, `OrderKind`, `PolicyName` and
  `sort_modes`; and **`StaticDisplayCapabilities::modes_order()`**, the `OrderKind` its
  modes were kept in.
- **The base block's timing bit sets, as read** (`timing_bits` on `DisplayCapabilities` and
  `StaticDisplayCapabilities`, in every build; `BaseTimingBits` re-exported): the
  established timings, each Established Timings III descriptor's bytes by slot, and each
  used CVT 3-byte code's third byte by slot and code. It keeps the bits no mode declares
  (byte 25h's manufacturer bits, Established Timings III's reserved bits, a CVT code's
  preferred rate), and is read whatever the decode options turn into modes. A static
  output grows by 104 bytes, to 4,688 bytes at `MAX_MODES = 64` on `thumbv7em-none-eabi`.
- **`ModeSource`'s parts are re-exported at the crate root** (`DtdArea`, `DescriptorPlace`,
  `DisplayIdContainer`, `DisplayIdTiming`, `TimingCode`, the codes `Vic`, `HdmiVic` and
  `DmtId`, and the established-timing and CVT-rate types), so a caller builds and matches a
  source without naming display-types.
- **`EdidWarning::UnknownTimingCode { code, mode_source }`**: an SVD or a YCbCr 4:2:0 Video
  Data Block VIC that piaf's VIC table does not list was skipped without a word; it still
  gives no mode, and now this warning, with the code and the declaration's source. The VIC
  keeps its entry in `Cea861Capabilities::vics`, as before. A reserved SVD byte (0, 128,
  254, 255) is reported the same way, with the byte as the code. A DisplayID Type
  IV or Type VIII code (a T8VTDB's included), or a VESA or CTA timing bitmap bit, that its
  table does not list gives the warning too (a VIC or HDMI VIC above 255 included); a code
  of the reserved code type still gives neither mode nor warning.
- **`EdidFacts::cta_extension_svds` and `cta_extension_y420_vics`**: how many SVDs and
  YCbCr 4:2:0 Video Data Block VICs the CTA-861 extension blocks declare, in all, counted by
  `edid_facts` as the CTA decoder counts them (the 4:2:0 ones with `alloc` only); the
  DisplayID CTA blocks' VICs are numbered on from them. A `StaticContext` built by hand
  without them numbers those VICs from 0.

### Fixed

- **`serde` builds without `std`**: the `serde` feature pulled in `serde`'s standard
  library support, so `alloc,serde` and `serde` did not build for a target without one.
- **A Capability Map Data Block with no bitmap is recorded** (`y420_capability_map` is
  `Some` of no bytes; display-types): it was stored as an EDID without the block is, losing
  that every Short Video Descriptor also takes YCbCr 4:2:0.
- **A T7VTDB's byte 3 bit 7 is read**: the descriptor was decoded as DisplayID revision 0, so
  the bit was neither 4:2:0 support nor preferred. By default it is 4:2:0 support now (the
  mode sets `y420`, as edid-decode and NVIDIA read it); see `t7vtdb_bit_7` under Added.
- **A DisplayID Type I or Type VII block's revision is bits 2:0 of its second byte**: the
  whole byte was compared, so a Type VII block in revision 1 with its DSC pass-through flag
  (bit 3) set read as revision 9, and its byte 3 bit 7 as 4:2:0 support (`y420`) instead of
  preferred; under `Ycbcr420FromRevision2` a Type I block with a reserved bit set read the
  same way. DisplayID 1.3 and 2.1a Table 4-17; edid-decode masks the byte too.
- **CVT 3-byte codes are unused only as the standard pads them**: codes #2–#4 of `00 00 00`.
  A code whose byte 0 is `00h` was dropped without a warning, code #1 of `00 00 00`
  included, so `timing_bits` left out codes the descriptor holds; they are read now, with
  `Cvt3ByteReservedLines`, and the earlier reading is `Cvt3ByteUnused::FirstByteZero`.
- **Stereo Display Interface blocks are read as DisplayID defines them** (1.3 §4.13; 2.0 and
  2.1a §4.6), one decoder for `0x10` and `0x27`. `0x10` was read with a layout DisplayID does
  not define (a viewing mode and sync polarity in byte 0, a sync interface in byte 1). `0x27`
  read dual interface and stacked frame bit 0 = 1 as the right eye (edid-decode's readings,
  now settings: the standard reads the left eye and a reserved value), bounded the parameters
  by the method section's length (they are now read at their fixed offsets, as edid-decode and
  NVIDIA read them), and kept the first block only, dropping later ones without a warning
  (every block is kept now).
- **The Display Interface Data Block is read as DisplayID 1.3 §4.12 defines it**: a 10-byte
  payload with the interface type and links, version, colour depths, content protection,
  spread spectrum and attributes (display-types' `DisplayIdInterface::from_bytes`). piaf read a
  7-byte layout DisplayID does not define (an interface type in the low nibble, a lane count,
  a pixel clock range) from any payload of 7 bytes or more; a payload of any other length
  than 10 is now skipped, as edid-decode and NVIDIA skip it.
- **The Interface Power Sequencing Block is read as DisplayID 1.3 §4.10 defines it**: a
  6-byte payload with T1's minimum and maximum, T2's and T3's maximums and T4's to T6's
  minimums, in 0.1, 2 and 10 ms units (display-types' `PowerSequencing::from_bytes`). piaf read
  each byte as a "minimum in 2 ms units" from any payload of 6 bytes or more; a payload of any
  other length than 6 is now skipped, as edid-decode and NVIDIA skip it.
- **A T7VTDB is read as DisplayID 2.1a §4.3.1 packs it**: the revision byte, then the
  descriptor, 21 + M bytes after the extended tag. piaf read a second header byte ahead of
  the descriptor and needed 22 bytes, so a block in the standard layout gave no mode and no
  warning. A descriptor longer than 20 bytes (M > 0) is read for its first 20.
- **`capabilities_from_edid` reports warnings in the order they occurred**, as
  `capabilities_from_edid_static` does: the parser's first, then each handler's in the
  order it found them. It used to list the warnings handlers pushed into `caps` first,
  then the parser's, then those handlers returned in their `warnings` list, so the base
  block's `DtdBordersAmbiguous` came before its `InvalidManufacturerId` and a CTA-861
  block's `MalformedDataBlock` after every other warning. The built-in handlers now push
  every warning into `caps` where they find it and leave `warnings` empty; a custom
  handler's `warnings` list is appended as soon as that handler returns.
- **`capabilities_from_edid` reports a DisplayID CTA block's (`0x81`) warnings once.** It
  decoded the block twice, for its modes and again for its CTA-861 data, and reported each
  warning (`MalformedDataBlock`, an unknown VIC's `UnknownTimingCode`) twice. The block is
  now decoded once, at its place among the section's data blocks, in both pipelines.

### Internal

- Coverage runs in its own `coverage.yml`. Release Tag is the shared workflow from
  `ashlar-display/.github` and waits for coverage as well as CI and fuzzing.
- Publish uses the shared workflows: it runs `ci.yml` itself on the release tag, and
  refuses a git dependency. Releases verify with `gh attestation verify` as before.
- **Release Prep calls the shared workflow in `ashlar-display/.github`** (pinned to v1.0.0),
  which the crates keep in one place. Besides `cargo semver-checks`, it finds breaking changes
  that the check cannot see: a public dependency whose requirement no longer accepts a release
  the last one accepted, and a `### Breaking changes` heading under `[Unreleased]`; either one
  makes the release at least minor. A requested minor bump is no longer refused for a breaking
  change, and the checkout keeps no git credentials while the crate builds.

## [0.9.0] - 2026-12-05

### Breaking changes

- **Established timings carry their DMT timing.** The eleven Established Timings I and II
  bits that are VESA DMT entries (VESA E-EDID A.2 Table 3.18 sources ten to VESA and
  640 × 480 @ 60 Hz, DMT 0x04, to IBM VGA), and every Established Timings III bit
  (§3.10.3.9, Table 3.36), are VESA DMT entries, so their mode is now `dmt_to_mode`'s, with
  pixel clock, blanking, porches and sync, where piaf gave size and rate only. As in Linux
  (`4dce97c6c265` `drivers/gpu/drm/drm_edid.c:686`–`:797`), the X server (`3e446104fe60`
  `hw/xfree86/modes/xf86EdidModes.c:277`–`:295`, `:686`–`:748`), NVIDIA
  open-gpu-kernel-modules (`a4b95f6a2db0` `src/common/modeset/timing/nvt_edid.c:50`–`:131`),
  fbdev (`4dce97c6c265` `drivers/video/fbdev/core/fbmon.c:430`–`:489`) and edid-decode (v4l-utils
  `d2e89246cefc` `utils/edid-decode/parse-base-block.cpp:248`–`:333`). No established mode
  has a `source`, as the 87 Hz one had none: an established timing is not a DMT ID
  reference. The five IBM and Apple formats DMT does not list (720 × 400 @ 70 and 88 Hz,
  640 × 480 @ 67 Hz, 832 × 624 @ 75 Hz, 1152 × 870 @ 75 Hz) still carry size and rate only
  by default (`EstablishedNonDmt`, under Added). What a dependent does:
  - Code that finds an established mode by comparing it with `VideoMode::new(w, h, rate,
    false)` no longer matches it: compare `width`, `height` and
    `refresh_rate.map(RefreshRate::rounded_hz)` instead. No setting restores size and rate
    only for the DMT bits.
  - Established Timings III's reduced-blanking bits are their own DMT entries:
    1920 × 1200 @ 60 Hz RB (DMT 0x44) and 1920 × 1200 @ 60 Hz (0x45), and likewise the
    1280 × 768, 1440 × 900, 1400 × 1050 and 1680 × 1050 @ 60 Hz pairs, which piaf merged into
    one mode, are now two. A `StaticDisplayCapabilities<MAX_MODES>` sized to the old count
    can now drop modes: check `modes_dropped()` and raise `MAX_MODES`.
- **Standard timings carry their DMT timing.** A standard timing whose 2-byte code VESA DMT
  lists (DMT 1.13 Table 2-1, through display-types' `dmt_id_from_std_code`) is that DMT
  entry, with its timing and without a source, in bytes `0x26`–`0x35` and in Standard Timing
  Identifier descriptors (`0xFA`) alike: VESA E-EDID A.2 §3.9 identifies a standard timing by
  its code, as edid-decode (v4l-utils `d2e89246cefc`
  `utils/edid-decode/parse-base-block.cpp:612`), fbdev (`4dce97c6c265`
  `drivers/video/fbdev/core/fbmon.c:504`–`:516`) and libdisplay-info (`548330bca9bd`
  `dmt.c:59`–`:67`) match it, and in every EDID version, as they do. A code DMT does not list
  (1152 × 864 @ 60 Hz, 1920 × 1080 @ 75 Hz, …) still carries size and rate only. On QEMU's
  virtio-gpu EDIDs every mode now has a timing (24 of 24; 7 of 24 in 0.8.1). What a
  dependent does: as for established timings above, compare a standard timing's `width`,
  `height` and rounded rate rather than `VideoMode::new(w, h, rate, false)`; note that
  `(81, 00)h` is DMT 0x1C (1280 × 800 @ 60 Hz), not the reduced-blanking 0x1B, which has no
  code.
- **A standard timing's aspect `00` is 1:1 before EDID 1.3.** For a code DMT does not list,
  aspect bits `00` give a height equal to the width in an EDID before 1.3, as note 2 of
  E-EDID A.2 Table 3.19 records and edid-decode (`parse-base-block.cpp:620`–`:628`), fbdev
  (`fbmon.c:526`–`:530`), Linux (`4dce97c6c265` `drivers/gpu/drm/drm_edid.c:3431`–`:3435`)
  and NVIDIA open-gpu-kernel-modules (`a4b95f6a2db0`
  `src/common/modeset/timing/nvt_edid.c:420`) read it; piaf gave 16:10 in every version.
  What a dependent does: nothing, unless it relied on 16:10 for EDID 1.0–1.2.
- **display-types 0.7.1 or later is required** (was 0.6 or later), for
  `dmt_id_from_std_code`. piaf re-exports display-types' types, so a dependent that names
  display-types itself moves to `>=0.7.1, <0.8` with it.
- **A mode with a timing takes over the same mode without one.** Where two modes are one
  mode (equal width, height and scan, rates equal to the hertz, frame totals equal where
  both are known), the one with a pixel clock is kept, in every pipeline and whichever
  comes first, and a mode without one is dropped beside it: an established timing and a
  standard timing naming the same mode are one entry, with the DMT timing, and a VIC takes
  over the entry of a standard timing DMT does not list. Of two with a pixel clock, one with
  a source (`ModeSource::Vic`, `DmtId`) takes over one without, the DMT entry of an
  established or standard timing, whichever comes first, so a VIC keeps its source beside a
  standard timing of its mode (`D1 C0` and VIC 16 are one entry, `ModeSource::Vic(16)`).
  Since established modes now have a
  frame total, one and a Detailed Timing Descriptor of the same size and rate merge only
  when their totals agree: a DTD with another timing is a mode of its own, beside the
  established mode. What a dependent does:
  - Count on a size-and-rate-only entry carrying the timing of the established timing,
    standard timing, VIC or DTD naming the same mode, and on a DTD with another timing being
    a second entry.
  - `DisplayCapabilities`' `ModeSink::push_mode` merges as `StaticDisplayCapabilities`'
    does, so the two pipelines give the same modes: a mode pushed when the same mode is
    already there is dropped, unless it is a DTD and the entry is not, has a pixel clock
    and the entry has none, or has a source where both have a pixel clock and the entry has
    none, when it takes the entry's place. Before, it dropped only a mode
    equal in every field, so two declarations of one mode (an established timing and the
    same DMT entry coded in DisplayID, say) were two entries; now they are one, the
    DisplayID entry with `ModeSource::DmtId`. A custom handler pushing modes into
    `DisplayCapabilities` sees the same merging.
  - Read a VIC from `mode.source` as before: a standard timing or Established Timings III
    bit naming the same mode no longer takes it away.

### Added

- **`DecodeOptions::established_non_dmt`** (`EstablishedNonDmt`), a setting for the five
  established timings VESA DMT does not list (720 × 400 @ 70 and 88 Hz, 640 × 480 @ 67 Hz,
  832 × 624 @ 75 Hz, 1152 × 870 @ 75 Hz). `SizeAndRate`, the default, keeps them as
  E-EDID A.2 Table 3.18 gives them, without a timing; `LinuxTimings` gives the four
  720 × 400, 640 × 480 and 832 × 624 formats Linux DRM's timings (`4dce97c6c265`
  `drivers/gpu/drm/drm_edid.c:699`–`:710`, `:726`–`:728`; the X server's values,
  `3e446104fe60` `hw/xfree86/modes/xf86EdidModes.c:277`–`:295`), and 1152 × 870 the
  Macintosh mode edid-decode gives it (v4l-utils `d2e89246cefc`
  `utils/edid-decode/parse-base-block.cpp:276`–`:277`, from fbdev's
  (Linux `4dce97c6c265`) `drivers/video/fbdev/macmodes.c:89`–`:91`). For what Linux and the
  X server decode, combine it with `Established1152x870::Dmt1152x864`: they read the
  1152 × 870 bit as DMT 0x15.
  `Omit` decodes no mode for them, as NVIDIA open-gpu-kernel-modules does
  (`a4b95f6a2db0` `src/common/modeset/timing/nvt_edid.c:50`–`:76`, `:348`;
  `src/common/modeset/timing/nvtiming.h:2928`). The default is chosen: no two independent
  implementations give these formats the same timing, and a parsing layer does not supply
  one the EDID lacks. fbdev's reading, a GTF timing, is not offered, as piaf does not
  compute GTF timings.
- **`DecodeOptions::established_1152x870`** (`Established1152x870`), a setting for the
  established 1152 × 870 @ 75 Hz timing (byte `0x25`, bit 7). `AsNamed`, the default, reads
  it as the format E-EDID A.2 Table 3.18 names, as edid-decode and libdisplay-info do;
  `Dmt1152x864` reads it as VESA DMT 0x15, 1152 × 864 @ 75 Hz with its timing, as Linux DRM
  (`4dce97c6c265` `drivers/gpu/drm/drm_edid.c:678`–`:682`, `:735`–`:737`), the X server
  (`3e446104fe60` `hw/xfree86/modes/xf86EdidModes.c:266`–`:270`, `:294`) and fbdev
  (`4dce97c6c265` `drivers/video/fbdev/core/fbmon.c:490`–`:493`) do.
- **`DecodeOptions::established_iii_version`** (`EstablishedIiiVersion`), a setting for the
  EDID versions an Established Timings III descriptor is read in. E-EDID A.2 defines it for
  EDID 1.4 (§3.10.3.9) and says nothing of an older EDID. `AnyVersion`, the default, reads it
  in every version, as the X server (`3e446104fe60` `hw/xfree86/ddc/interpret_edid.c:604`–
  `:606`, `hw/xfree86/modes/xf86EdidModes.c:1042`–`:1045`), edid-decode and libdisplay-info
  do, and as piaf did; `FromEdid11` reads it from EDID 1.1, as Linux DRM does
  (`4dce97c6c265` `drivers/gpu/drm/drm_edid.c:4006`–`:4008`); `FromEdid14` only from EDID
  1.4, as NVIDIA open-gpu-kernel-modules does (`a4b95f6a2db0`
  `src/common/modeset/timing/nvt_edid.c:367`–`:369`).
- **Four settings for standard timings**, each defaulting to VESA E-EDID A.2 Table 3.19 and,
  under the default `standard_dmt_match` (`ByCode`), never touching a code VESA DMT lists:
  - `DecodeOptions::standard_248_pixels` (`Standard248Pixels`): `Unused`, the default, skips
    a first byte `00h` with another second byte, which the table reserves, as edid-decode,
    fbdev and libdisplay-info (`548330bca9bd` `edid.c:344`–`:349`) do and piaf did; `Decode`
    reads it as 248 pixels wide, as Linux DRM (`4dce97c6c265`
    `drivers/gpu/drm/drm_edid.c:3360`–`:3366`, `:3423`–`:3427`), the X server and NVIDIA
    open-gpu-kernel-modules (`a4b95f6a2db0` `src/common/modeset/timing/nvt_edid.c:465`–`:466`)
    do. `00 00` stays unused.
  - `DecodeOptions::standard_256_pixels` (`Standard256Pixels`): `Decode`, the default,
    reads a first byte `01h` with another second byte as 256 pixels wide, as libdisplay-info
    (`548330bca9bd` `edid.c:340`–`:349`) and Linux DRM do; `Skip` skips it, as edid-decode
    (v4l-utils `d2e89246cefc` `utils/edid-decode/parse-base-block.cpp:606`–`:610`), fbdev
    (`4dce97c6c265` `drivers/video/fbdev/core/fbmon.c:519`–`:521`) and NVIDIA
    open-gpu-kernel-modules (`a4b95f6a2db0` `src/common/modeset/timing/nvt_edid.c:465`–`:466`)
    do.
  - `DecodeOptions::standard_ascii_spaces` (`StandardAsciiSpaces`): `Decode`, the default,
    reads `20h 20h` as the timing it codes; `Unused` treats it as unused, as Linux DRM
    (`4dce97c6c265` `drivers/gpu/drm/drm_edid.c:3356`–`:3366`) and the X server
    (`3e446104fe60` `hw/xfree86/ddc/edid.h:168`–`:170`) do.
  - `DecodeOptions::standard_aspect_00` (`StandardAspect00`): `ByVersion`, the default, reads
    aspect `00` as 1:1 before EDID 1.3 and 16:10 from it; `SixteenTen` reads 16:10 in every
    version, as libdisplay-info does (`edid.c:1484`–`:1497`) and piaf did.
- **`DecodeOptions::standard_dmt_match`** (`StandardDmtMatch`), a setting for how a standard
  timing is matched to a DMT entry. `ByCode`, the default, matches the 2-byte code, as
  E-EDID A.2 §3.9 has it and edid-decode, fbdev and libdisplay-info do.
  `SizeAndRateReducedWhenSupported` matches the size and rate the code decodes to, the entry
  with reduced blanking first when the monitor supports it, as Linux DRM does (`4dce97c6c265`
  `drivers/gpu/drm/drm_edid.c:3474`–`:3483`) and the X server does for the entries its table
  has. `SizeAndRateNormalFirst` matches size and rate, the entry without reduced blanking
  first, as NVIDIA open-gpu-kernel-modules does (`a4b95f6a2db0`
  `src/common/modeset/timing/nvt_dmt.c:229`–`:265`). The variants' documentation lists where
  the readings part: the rate each compares, the interlaced 1024 × 768 entry, and DMT 0x53
  and 0x54.
- **`EdidFacts::range_limits_cvt_reduced_blanking`**: a Display Range Limits descriptor
  declares CVT reduced blanking, in the base block or a CTA-861 or VTB-EXT block's detailed
  timing slots, as Linux DRM looks for it. `edid_facts` sets it; the size-and-rate reading
  takes it as the monitor's reduced blanking support from EDID 1.4.

## [0.8.1] - 2026-12-04

### Changed

- **Accepts display-types 0.7** (the requirement is `>=0.6, <0.8`), so piaf builds alongside
  code that uses display-types 0.7's corrected DisplayID product type constants
  (`displayid::product_type::v1` and `v2`). It uses none of the display-types items that
  changed in 0.7: an existing dependency on display-types 0.6 keeps resolving, and one on
  0.7 now lines up with piaf's.

### Fixed

- **DisplayID sections lost their data blocks and failed their checksum.** The section
  header in a DisplayID extension block is five bytes, after the `0x70` tag: version, byte
  count *N*, product type, extension count, then the data blocks from byte 5 and the
  checksum at byte 5 + *N*, so *N* is at most 121 (DisplayID 1.3 §2, Table 2-1, and §6,
  Appendix B, Examples 3 and 4; edid-decode, v4l-utils `d2e89246cefc`
  `utils/edid-decode/parse-displayid-block.cpp:2745`–`:2748` and `:2782`; libdisplay-info
  `548330bca9bd` `edid.c:1194`, which passes the section from byte 1, and `displayid.c:746`,
  `:757` and `:773`). Since 0.2.0 piaf read four: product type and extension count packed
  into byte 3, data from byte 4 and the checksum at 4 + *N*. So every DisplayID extension
  had its data blocks parsed one byte early, losing or misreading its timings and metadata,
  and a good section checksum gave `DisplayIdChecksumMismatch`.
  `DisplayIdCapabilities::product_type` is now the whole byte 3 (it was bits 2:0), and the
  extension count checked by `DisplayIdExtensionCountMismatch` is the whole byte 4 (it was
  bits 7:3 of byte 3). `DisplayIdSectionBytesOutOfRange` fires above 121 data bytes, where
  it fired above 122.

### Internal

- **Fixtures with DisplayID extensions**: QEMU's virtio-gpu EDIDs at 7680x4320, 5120x1440
  and 2160x3840 (`testdata/valid/qemu_monitor_rht_*`), whose preferred timing is only in
  the DisplayID block, and an LG TV with a full 121-byte section
  (`testdata/edge/lg_tv_sscr2_gsm`). piaf had no fixture with a DisplayID extension, and
  its unit tests built sections in the same four-byte layout, so neither caught the bug.

## [0.8.0] - 2026-11-29

### Breaking changes

- **Requires display-types 0.6** (was 0.5.1). piaf's API returns and re-exports
  display-types' types (`VideoMode`, `RefreshRate`, `ModeSource` and the new `Scan`,
  `FieldRule` and interlace reading types), so a crate that uses both moves to
  display-types 0.6 with piaf 0.8.
- **Interlaced DTD and DisplayID modes have the frame's height, an exact field rate
  and a field rule.** An interlaced 1080i DTD is 1920 × 1080 (it was 1920 × 540 with
  `interlaced`), at 60 Hz exactly, with `Scan::Interlaced(FieldRule::SecondFieldLonger)`; a
  DisplayID detailed timing reads by default as frame lines with front porch and sync per
  field. `VideoMode::interlaced` is replaced by `scan` (display-types 0.6); read it with
  `is_interlaced()`.
- **Every DTD and DisplayID detailed timing's refresh rate is exact.** A progressive
  DTD's rate is the pixel clock over its frame, as a reduced fraction (60.004 Hz, where it
  was truncated to 60); consumers that compared a DTD mode's rate with an integer compare
  `RefreshRate::rounded_hz()`. `RefreshRate`'s `Display` prints an exact rate as a reduced
  fraction (`36007/250 Hz`): show it with `as_f64()` or `rounded_hz()` (the
  `inspect_displays` example prints three decimals). A DTD whose rate exceeds 65 535 Hz in
  whole hertz is still dropped with `DtdPixelClockOverflow`, as before.
- **Modes merge by width, height, scan, rounded rate and frame total.** A DTD's
  60.004 Hz merges with the established 60 Hz entry as before; VIC 20 and VIC 39, whose scans
  and frame totals differ, stay apart, and so does a VIC 39 DTD the EDID does not list as VIC
  39 (1251 lines) beside VIC 20 (1125), which it would otherwise replace; a mode with an
  unknown field rule merges with the same mode with a known one; an interlaced DTD takes
  over its VIC's SVD entry as a progressive DTD does, so such a mode's `source` becomes the
  DTD's.
- **The established 1024 × 768 @ 87 Hz timing is interlaced**: VESA DMT 0x0F
  without a source (`EstablishedInterlaced::Progressive` restores the progressive mode). DMT
  0x0F is 87 Hz in display-types 0.6, where it was 43 Hz.

### Added

- **Options for the readings of interlaced timings.** `DecodeOptions` has three policies,
  each `Unsettled` (the default, which warns where the readings differ) or `Fixed(reading)`:
  `dtd_interlace_policy` (`DtdInterlacePolicy`, readings `DtdInterlaceReading`),
  `displayid_interlace_policy` (`DisplayIdInterlacePolicy`, `DisplayIdInterlaceReading`) and
  `type_iii_rate_policy` (`TypeIiiRatePolicy`, `TypeIiiRate`); and four settings that never
  warn: `vic39_dtd` (`Vic39Dtd`), `established_interlaced` (`EstablishedInterlaced`),
  `interlaced_rate_half_line` (`InterlacedRateHalfLine`) and `type_iii_interlace`
  (`TypeIiiInterlace`). Each has a `with_…` builder. The display-types types `Scan`,
  `FieldRule`, `InterlaceReading` and `InterlaceDecoding` are re-exported.
- **Warnings for interlaced timings**: `InterlacedDtdOutsideCeaSizes`,
  `InterlacedDisplayIdTiming`, `InterlacedDisplayIdEvenTotal`, `InterlacedHalfLineDropped`,
  `InterlacedFrameLineDtdHasBorders`, `InterlacedTypeIiiRateAmbiguous` and
  `Vic39TimingWithoutVic39`; and `DtdVerticalBlankingInconsistent` and
  `DisplayIdVerticalBlankingInconsistent`, the vertical twins of `DtdBlankingInconsistent`:
  the mode is kept with `v_blank` `None` (and, if interlaced, an unknown field rule).
- **`EdidFacts`**, what decoders need to know before the block that carries it: whether a CTA
  Video Data Block lists VIC 39. `edid_facts` gathers it; `HandlerContext` and
  `StaticContext` have `with_facts` and `facts()`, for a caller that drives handlers itself
  (a context without facts reads every VIC 39 DTD as unlisted).
- **`VideoMode::v_blank` from DTDs and DisplayID**: every Detailed Timing Descriptor,
  DisplayID detailed timing (Types I, II, VI, VII and the CTA Type VII block) and computed
  Type IX timing has its vertical blanking, the first field's for an interlaced mode.
  `VideoMode::interlace_reading` records how an interlaced DTD, DisplayID detailed timing or
  Type III timing was read.
- **docs.rs marks the items that need a feature** (`alloc`, `std`, `serde`) with the
  `doc_cfg` badge, enabled only in docs.rs builds.

### Changed

- **An interlaced Type III timing is `Interlaced(Unknown)` with the field rate**; a stored
  frame rate is doubled under `TypeIiiRatePolicy::Fixed(TypeIiiRate::Frame)`, and
  `TypeIiiInterlace::Ignore` reads the timing as progressive.
- **The preferred image-shape check uses the frame's lines** for an interlaced timing.
- **`DecodeOptions`' documentation** distinguishes a policy field, which warns where it
  assumes, from a setting field, which never warns.
- **crates.io lists piaf under `no-std` and `no-std::no-alloc`**: it builds without
  `std` and without `alloc` (the static pipeline), but listed neither category.
- **The README's Ashlar block links the stack's crate list** instead of naming every crate,
  so it no longer goes stale on crates.io when a crate is added.

### Fixed

- **DisplayID Type II timings read their vertical front porch and sync width from byte 10**:
  the nibbles of byte 10, each plus one (DisplayID 1.3 §4.4.2; edid-decode,
  v4l-utils `d2e89246cefc` `utils/edid-decode/parse-displayid-block.cpp:426`–`:428`; NVIDIA
  open-gpu-kernel-modules `a4b95f6a2db0` `nvt_edidext_displayid.c:648`–`:650`). They
  were read from the nibbles of byte 9, which is the vertical blanking, and byte 10 was
  treated as reserved.
- **The crate-level example compiles without `alloc`**: it uses `ExtensionLibrary`, which
  needs `alloc`, so `cargo test --no-default-features` failed on it; it now runs only where
  that type exists.
- **The README's examples compile against the current API.** The usage example printed
  `mode.refresh_rate` with `{}`, but it is an `Option<RefreshRate>`; the dynamic handler
  example did not import `ExtensionMetadata`; the static handler example did not import
  `StaticContext`.

### Internal

- **The README's Rust examples run as doctests** (`ReadmeDoctests` in `lib.rs`, compiled
  only for `cargo test`): the self-contained ones run, the ones that need an EDID or a
  file are compiled inside a hidden function, and those that need `alloc` are compiled
  only with it. That is how the errors above were found.
- **The published `.crate` holds only what the crate needs**: `include` in `Cargo.toml`
  limits it to the sources, `doc/`, the README, changelog and license; it also shipped the
  CI workflows, Dependabot configuration, coverage baseline, tests, test EDIDs and
  examples.
- **`#![deny(missing_docs)]` in `lib.rs`**: an undocumented public item fails a local
  build, not only CI's rustdoc step.
- **The documentation is built as docs.rs builds it, weekly**: `docs.yml` runs
  `cargo doc --all-features` with nightly and `--cfg docsrs` (and `-D warnings`), so a
  nightly change to the `doc_cfg` feature badges shows up before it breaks a docs.rs build.
- **The examples and integration tests declare the features they need**
  (`required-features`: `alloc`, and `serde` with `alloc` for the serde tests), so Cargo
  skips them in builds without them instead of failing: `cargo test` and
  `cargo clippy --all-targets` now work with `--no-default-features`, with or without
  `--features serde`.
- **CI runs with a read-only token by default**: `ci.yml` sets `permissions: contents: read`;
  the coverage job keeps the write permissions it needs to open its ratchet PR. The test job
  ran with the repository's default token permissions.
- **CI's test job does not keep the checkout's git credentials** (`persist-credentials:
  false`); it never pushes. The coverage job keeps them to push its ratchet branch.
- **CI fails on `main` when `Cargo.toml` has a `[patch]` section**: `cargo package` drops
  it, so a release built with one would not build from crates.io.
- **Clippy lints the tests and examples too, in every feature set**: `--all-targets`, once
  each with the default features, none, `alloc` only and `serde`, in CI and in the publish
  workflow's `verify` job; it linted only the library with the default features.
- **rustdoc runs with every feature and `-D warnings`**, as docs.rs builds, in CI and in
  the publish workflow's `verify` job: `-D missing_docs` alone let broken intra-doc links
  through, and the `serde` items were not checked.
- **The no-default-features test runs the doctests too**, in CI and in the publish
  workflow's `verify` job (`cargo test --no-default-features`, which skips the targets
  that need `alloc`); it ran only `--lib`, which is how the crate-level example's failure
  went unnoticed.
- **The MSRV is checked**: an `MSRV` job in CI and in the publish workflow (which waits for
  it) runs the tests in every feature set and the bare-metal builds on the `rust-version`
  from `Cargo.toml` (1.85) with `cargo msrv verify`; the crate declared it, and nothing
  checked it.
- **The fuzz workflow runs with a read-only token and without the checkout's git
  credentials**: it only reads the repository and uploads crash artifacts.
- **`doc/setup.md` lists the checks CI runs**: clippy and the tests in every feature set,
  rustdoc with every feature, the bare-metal `no_std` builds, the MSRV check and coverage.
- **`doc/testing.md` describes the feature sets** CI runs the tests in, and how the README's
  examples are compiled as doctests.
- **`CONTRIBUTING.md` matches the CI checks** (clippy over all targets, rustdoc with
  `-D warnings`, every feature set, the bare-metal builds and the MSRV), says
  `#![forbid(unsafe_code)]` as the crate does (it said `deny`), and has a publishing
  section on display-types and the crates that depend on piaf.
- **The README has Stack position and Out of scope sections**, and its documentation list
  links `CONTRIBUTING.md`.
- **The crate root declares `#![no_std]` in every build**, with `std` and `alloc` brought in
  as `extern crate`s behind their features, as the other Ashlar crates do; it was
  `no_std` only without `std`. The library's tests import `vec!` from `alloc` in every
  build with `alloc`, instead of only when `std` is off. No change to the API.
- **The coverage job's cache is keyed on the Rust version** as well as `Cargo.lock`. After
  the update to Rust 1.100, CI restored a `target/` built by 1.99; `cargo llvm-cov clean
  --workspace` leaves the old instrumented binaries there, and the report counted their
  lines as uncovered (94.75% instead of 96.93%).
- **The publish workflow's `verify` job fails on a `[patch]` section** too, as `ci.yml`
  does on `main`: the release does not wait for `main`'s CI.
- **The coverage job runs cargo with `--locked`**, as the other jobs do, so it measures
  the build the tests ran; `doc/setup.md`'s commands match.
- **`CONTRIBUTING.md` states the provenance rule** for claims about HDMI behaviour (two
  independent public implementations, cited), and gives the coverage tolerance as 0.1
  percentage points, as CI checks it, not 0.1%.
- **The MSRV job shows why it failed**: `cargo msrv verify` runs without
  `--output-format minimal`, which printed only `true` or `false` and dropped the compiler
  error.
- **The docs say when a dependency's breaking release is one of this crate's** (not when
  the version requirement keeps accepting the old release), give the coverage tolerance as
  0.1 percentage points everywhere, and `doc/setup.md` installs the cargo-msrv version CI
  pins (0.19.6).
- **`doc/setup.md` says to measure the coverage baseline with the Rust version CI uses**:
  Rust versions count lines differently, so a baseline measured with another version can
  fail CI without a change in coverage.

## [0.7.0] - 2026-11-05

### Breaking changes

- **An HF-EEODB sizes the EDID.** `parse_edid` takes the extension count from block 1's
  HDMI Forum EDID Extension Override Data Block when there is one, as Linux and Amlogic
  do, and byte 126 otherwise. An EDID that uses it (byte 126 = 1, the HF-EEODB giving the
  real count) had its further blocks reported as `SizeMismatch` and left unparsed; they are
  now parsed, so the output for such EDIDs changes. Input that holds only byte 126's blocks
  still parses, with `HfEeodbBlocksMissing`; an HF-EEODB smaller than byte 126 ends the
  EDID there, with `HfEeodbBelowDeclared`, and input that ends there parses too (it had to
  hold byte 126's blocks). An HF-EEODB in a block 1 with a bad checksum is not trusted.
  `SizeMismatch` reports bytes beyond the larger of the two counts, and a partial block at
  the end.
- **`Cea861Capabilities::hf_eeodb_extension_count` comes from block 1 only.** It took the
  first HF-EEODB in any CTA-861 block, DisplayID's `0x81` included; it now takes the one at
  bytes 4–6 of block 1, the only place an HF-EEODB counts, and reports one elsewhere with
  the new `EdidWarning::HfEeodbMisplaced`. It needs the EDID block numbers the capability
  pipelines pass: `Cea861Handler::process` called directly, without them, leaves it `None`
  and does not check placement.
- **`MAX_EXTENSION_BLOCKS` is 255** (was 64): `parse_edid` copies no block, so every build
  parses every extension block an EDID can declare. **`EdidWarning::ExtensionBlockLimitReached`
  is removed**, since no EDID can exceed the limit; warnings serialized with it no longer
  deserialize.

### Added

- **An I/O-free read plan, `read::EdidReadPlan`**, for reading an EDID from a sink without
  piaf doing I/O: `next()` names the block to read and its E-DDC segment and offset,
  `push(block)` takes it, until `next()` is `None`. It sizes the read with `ExtensionCount`;
  `ReadOptions` chooses how many blocks to read when byte 126 and the HF-EEODB differ
  (`ReadCount::Larger`, as Linux, the default; `ReadCount::Edid`, as Amlogic) and the most
  blocks the caller holds. Whatever the options, `parse_edid` takes a complete read. A base
  block that fails `parse_edid`'s checks is refused (`ReadError::BaseBlock`) and asked for
  again, so a driver bounds its retries; `warnings()` reports extension blocks with a bad
  checksum, an HF-EEODB below byte 126, and the EDID's blocks beyond the caller's capacity
  (`ReadWarning`). It keeps no copy of the blocks and needs no `alloc`; whether to read a
  block again is the caller's, with `parser::block_checksum_valid`. `BlockAddress::new`
  builds an address for a driver's tests.
- **`ExtensionCount`**: the rule for how many extension blocks an EDID has, from its base
  block and block 1: `declared()` (byte 126), `hf_eeodb()` and `extensions()`, the EDID's
  count; `to_read(ReadCount)`, the blocks a read takes. `parse_edid` and the read plan use
  it.
- **`hf_eeodb_extension_count`**: the count an HF-EEODB declares, read from block 1 under
  Linux's checks (a CTA-861 block of revision 3 or later, the HF-EEODB at bytes 4–6).
  `ExtensionCount::new` also requires block 1's checksum, as Linux does.
- **`EdidWarning::HfEeodbBlocksMissing { hf_eeodb, present }`**,
  **`EdidWarning::HfEeodbBelowDeclared { declared, hf_eeodb }`** and
  **`EdidWarning::HfEeodbMisplaced { block }`**.

## [0.6.0] - 2026-11-02

### Breaking changes

- **`parse_edid` rejects a base block whose version byte is not 1**, with the new
  `EdidError::UnsupportedVersion { version }` (`#[non_exhaustive]`). Such a block is not
  laid out as EDID 1.x (EDID 2.0 has a different structure; 0 is typical of an unprogrammed
  EEPROM), and was decoded as if it were. libdisplay-info and Linux's DRM refuse it too, and
  edid-decode fails it. A corrupt checksum is still reported first. `EdidError` had only
  unit variants; with this struct variant its variants can no longer be cast to an integer
  (`as isize`), which `cargo semver-checks` reports as breaking.
- **`preferred_image_size_mm` follows the preferred timing** (`preferred_timing`, under
  Added): the size in its descriptor, `None` when the EDID has no preferred timing. It was slot 0's size
  whatever the version and feature bit, and `None` when slot 0 held a display descriptor
  even though a later timing was the preferred one. Values change only for EDID 1.3 and
  earlier without the feature bit, and for that layout.
  For EDID 1.3 and earlier without the feature bit this loses the size, which the first
  timing descriptor may still give (some EDID 1.3 monitors clear the bit); it comes back
  when each descriptor's own size is decoded. Until then, `preferred_image_size_mm`'s
  documentation (display-types) says where to read it.
- **`ModeSource::Dtd { index }` counted descriptor slots, not timing descriptors.** A
  display descriptor before a timing (base block or CTA block) shifted the timing's
  index, so the base block's first timing could be `index: 1`. The index now counts timing
  descriptors only, as its documentation says, per block (in the base block, edid-decode's
  numbering); it changes only for EDIDs with that layout.
- **No-alloc builds discarded DTD timings that repeated an earlier mode.**
  `StaticDisplayCapabilities` kept the first mode for a resolution and rate, so a DTD
  after a matching established, standard or VIC entry (base block in bare `no_std`
  builds, the CTA block's DTDs in every build) was dropped with its pixel clock, blanking
  and source. A DTD now replaces such an entry, as `DisplayCapabilities` does; an earlier
  DTD's entry is kept. The entry's source changes with it: a mode that was
  `ModeSource::Vic(n)` in `StaticDisplayCapabilities` is now `ModeSource::Dtd { .. }` when a
  DTD repeats it (established and standard timings had no source). The no-alloc output
  keeps no other record of that VIC; `DisplayCapabilities` has always behaved this way, with
  the VIC still in `Cea861Capabilities::vics`. Code that matched on `Vic` for such a mode no
  longer finds it.

### Added

- **`StaticDisplayCapabilities::modes_dropped()`** counts the modes that did not fit in
  `MAX_MODES` (saturating at `u16::MAX`), like `warnings_dropped()`; they were dropped
  without a count. A repeat of a stored mode is deduplicated, not counted; a repeat of a
  dropped mode cannot be recognised and is counted again, so the count is an upper bound on
  the distinct modes lost, and non-zero exactly when one was.
- **`EdidWarning::PreferredImageSizeShapeMismatch`** when the preferred timing's image
  size does not have the shape of its pixels: one side kept, the other derived from the
  active pixels (frame lines when interlaced), more than 10 mm off; not checked below
  100 × 100 mm (edid-decode's check and tolerance). It carries the declared and the
  matching size; whether the pixels are non-square or the size is wrong is the caller's
  call.
- **`ModeSource` is re-exported at the crate root** (`piaf::ModeSource`), next to
  `VideoMode`, whose `source` field uses it; it was reachable only as
  `piaf::model::capabilities::ModeSource`.
- **The preferred timing, `DisplayCapabilities::preferred_timing`** (display-types
  0.5.1): the base block's first timing descriptor, with its full timing and source
  `Dtd { block: 0, index: 0 }`. EDID 1.4 and later always have one; EDID 1.3 and earlier
  only with the preferred-timing feature bit set, as edid-decode, libdisplay-info and
  Linux's DRM read it. Extension blocks never fill it. It replaces searching
  `supported_modes` for that source. `StaticDisplayCapabilities::preferred_timing` carries
  it in no-alloc builds, set even when the mode list is full.
- **Warnings for a misplaced preferred timing**: `EdidWarning::PreferredTimingNotInFirstSlot
  { timing_slot }` when the EDID has a preferred timing but the base block's first slot is
  not a timing (edid-decode and libdisplay-info both flag it; `timing_slot` is where the
  first timing is, `None` for none), and `EdidWarning::PreferredTimingBitClear` for an
  EDID 1.3 base block without the preferred-timing feature bit (as edid-decode flags it).
- **`EdidWarning::DtdGeometryInvalid`** for a Detailed Timing Descriptor with a pixel clock
  but a zero active area or blanking, with the raw values. Such a descriptor was skipped
  without a warning; when it is the preferred timing, `preferred_timing` is `None` and this
  warning says why.
- The new `EdidWarning` struct variants are not `#[non_exhaustive]`, like the existing
  ones: a custom `StaticExtensionHandler` can report only `EdidWarning`s, so it must be able
  to construct them (one that decodes its own DTDs reports `DtdGeometryInvalid`, for
  example). `EdidError::UnsupportedVersion` is `#[non_exhaustive]`: only piaf creates errors.

### Fixed

- **The stack-size note for `StaticDisplayCapabilities` said about 3 KB at `MAX_MODES = 64`;
  it is about 4 KB** (4,064 bytes on `thumbv7em-none-eabi`, 4,144 on x86-64: 56 bytes per
  mode slot plus the other fields). The note was already low before this release, which
  adds `preferred_timing` (56 bytes) and the dropped-mode count.
- **`StaticDisplayCapabilities` ordered the base block's warnings differently with
  `alloc`.** With `alloc` the DTD warnings came before `InvalidManufacturerId` (and now the
  preferred-timing warnings); in bare `no_std` after them. With only
  `MAX_STATIC_WARNINGS` kept, a full list could hold different warnings per build. Both
  now report the header and preferred-timing warnings first, then the DTDs'.

### Internal

- **CI runs the tests with `alloc` only and the bare `no_std` library tests**, in `ci.yml`
  and in the `verify` job of `publish.yml`; both configurations were only built for
  `thumbv7em-none-eabi`. The `alloc`-only tests did not compile (six test modules used
  `vec!` and `to_string` without the `alloc` imports a build without `std` needs); they
  import them when `std` is off.

## [0.5.0] - 2026-10-29

### Breaking changes

- **The HDMI Audio Data Block was misparsed, and `HdmiAudioBlock` changes with
  display-types 0.5.** piaf read a multi-stream flag from an undefined bit and parsed
  the rest as Short Audio Descriptors; the block holds a stream count, MS NonMixed
  support, and 4-byte HDMI 3D Audio Descriptors followed by a 3D speaker allocation. It
  is now parsed that way (as edid-decode and libdisplay-info do) into the new
  `HdmiAudioBlock` fields (`max_streams`, `ms_non_mixed`, `audio_3d_descriptors`,
  `speaker_allocation_3d`); `Audio3dChannels` and `Audio3dSpeakerAllocation` are
  re-exported. New warnings: `EdidWarning::HdmiAudioNonMixedWithoutMultiStream`,
  `HdmiAudio3dDescriptorsExceedBlock` (none taken), `HdmiAudio3dUnsupportedFormat` (that
  descriptor skipped).
- **Warning storage is private, with the same API in every build.** Public fields whose
  type or presence depended on the `alloc` feature broke `no_std` code as soon as another
  crate in the build enabled `alloc`; the warnings now sit behind accessors, and where
  storage is fixed, warnings that do not fit are counted instead of silently dropped.
  - `StaticDisplayCapabilities`: the `warnings` and `num_warnings` fields are replaced by
    `warnings() -> &[EdidWarning]`, `iter_warnings()` and `warnings_dropped() -> u16`
    (saturating). It stores up to the new `MAX_STATIC_WARNINGS` (8), as before.
  - `ParsedEdidRef`: the `warnings` field (`Vec<ParseWarning>` with `alloc`,
    `[Option<EdidWarning>; 8]` without) and `num_warnings` are replaced by the same three
    accessors. The warnings are `EdidWarning`s in every build: with `alloc`,
    `iter_warnings()` yields `&EdidWarning` instead of `&ParseWarning`, so no
    `downcast_ref` is needed. Without `alloc`, `parse_edid` stores up to the new
    `parser::MAX_PARSE_WARNINGS` (8) and counts the rest.
  - `ParsedEdid`, `parse_edid_owned` and `From<ParsedEdidRef>` need `alloc` or `std`.
    Without them, `ParsedEdid` held only the base block, so the static pipeline given one
    silently decoded no extension block; keep the input buffer and use the `ParsedEdidRef`
    from `parse_edid` instead. Its `warnings` field is replaced by the same accessors
    (`warnings_dropped()` is always 0); `base_block` and `extensions` stay public.
  - `EdidSource` gains `parse_warnings() -> &[EdidWarning]` and
    `parse_warnings_dropped() -> u16`, both defaulted, so existing implementations still
    compile. The default `propagate_parse_warnings` now copies `parse_warnings()`; it was a
    no-op.
- **DTD sources name their EDID block** (display-types 0.5). `ModeSource::DtdIndex(n)`,
  the index within the descriptor's block, is replaced by `ModeSource::Dtd { block, index }`,
  `block` being the EDID block number (0 for the base block). A CTA-861 extension's first
  DTD was `DtdIndex(0)` like the base block's; the preferred timing is now
  `Dtd { block: 0, index: 0 }`, so replace a match on `DtdIndex(0)` with that. A
  `Cea861Handler::process` called directly is not told its block's number, so its DTDs
  have no source; the pipelines always tell it.
- **`preferred_image_size_mm` is the preferred timing's image size** (display-types 0.5):
  the size in the base block's first Detailed Timing Descriptor, `None` when that
  descriptor gives none. It was the first non-zero size among all DTDs, a CTA-861
  extension's included, and a DisplayID Display Parameters block replaced it. DisplayID's
  image size now has its own field (below). For an EDID whose first DTD carries its size,
  as is usual, the value does not change.

### Added

- **Horizontal blanking on decoded modes.** `VideoMode::h_blank` (display-types 0.5) is
  set from EDID and CTA Detailed Timing Descriptors, DisplayID detailed timings (Types I,
  II, VI, VII), DisplayID Type IX (from the CVT formula), and VIC and DMT lookups. It is
  left `None` for modes known only by resolution and refresh rate: established and
  standard timings, CVT 3-byte codes, DisplayID Types III and V, and CTA T10VTDB entries
  (whose CVT formula piaf does not apply yet).
- **DisplayID HDMI VICs 1–4 carry their full timing**, taken from the CTA VICs they are
  defined as (95, 94, 93, 98): pixel clock, porches, sync and `h_blank`. Their `source`
  stays `None`.
- **`EdidWarning::DtdBordersAmbiguous`** for a Detailed Timing Descriptor with non-zero
  borders. EDID 1.3 counts the borders in the blanking, EDID 1.4 does not; piaf reads
  them as 1.3 (as EDIDs in practice do, and as its refresh rate already did), so
  `h_blank` is the blanking minus both borders, and the warning says so. Not emitted when
  the caller fixes the reading (below).
- **`EdidWarning::DtdBlankingInconsistent`** when that reading leaves less than the front
  porch and sync pulse (or, without borders, the blanking is too short for them): the
  mode is kept with `h_blank` left `None`, and the warning carries the raw values. The
  check applies to whichever reading is taken.
- **Decode options.** `DecodeOptions` (`#[non_exhaustive]`, the same in every build) lets
  the caller settle readings the data leaves ambiguous, for the whole EDID:
  `capabilities_from_edid_with_options` and `capabilities_from_edid_static_with_options`
  take them, and the functions without the suffix use the defaults. Handlers receive them
  through the new `ExtensionHandler::process_in_context` (provided: it calls `process`,
  so existing handlers are unaffected), in a `HandlerContext`, and
  `StaticContext::options()` (set with `StaticContext::with_options`).
  - The first option is `dtd_border_policy` (`DtdBorderPolicy`): `Unsettled`, the default,
    reads EDID 1.3 and warns as above; `Fixed(DtdBorderReading::Edid13 | Edid14)` applies
    that reading to every Detailed Timing Descriptor (base block, CTA-861 extensions,
    VTB-EXT, and CTA blocks inside DisplayID), records it in
    `VideoMode::dtd_border_reading` (display-types 0.5), and emits no
    `DtdBordersAmbiguous`. Under EDID 1.4 the line and frame totals include both borders,
    so the refresh rate is lower, and `h_blank` is the blanking. `DtdBorderReading` is
    re-exported. The declared EDID version is not evidence of the reading; its
    documentation shows how to follow it anyway.
- **DisplayID's image size in `DisplayIdCapabilities::image_size`** (display-types 0.5),
  from the Display Parameters block (1.x `0x01`, 2.x `0x21`), as a `DisplayIdImageSize`
  in the unit the block declares, so 2.x sizes in 0.1 mm keep their precision (they were
  truncated to whole millimetres). `DisplayIdImageSize` and `ImageSizeUnit` are
  re-exported.
- **Block numbers for handlers.** `HandlerContext::block_number(i)` and
  `StaticContext::block_number(i)` give the EDID block number of each block a handler
  receives (0 for the base block, `n` for the `n`th block after it); both pipelines set
  them. `HandlerContext` (`alloc`/`std`) also carries the options, has a public
  constructor and `Default` (default options, no block numbers), and keeps its fields
  private so it can grow without changing `ExtensionHandler`. `StaticContext` gains
  `with_block_numbers`.

### Changed

- **Part of Ashlar** — the README now opens with a block naming the
  [Ashlar](https://ashlar-display.org) stack and linking the other crates in it. Keywords
  are aligned across the stack, with `ashlar` and `hdmi` on every crate; `ashlar` is added,
  `displayid` replaces `display` and `cea861`. The crate's `homepage` is now the Ashlar
  website.

- `doc/roadmap.md` drops its "Shipped" section, a stale copy of what this changelog
  records; the roadmap lists only what is planned.
- **Moved to the `ashlar-display` organization** — the repository is now
  `ashlar-display/piaf` (the old URLs redirect), and `repository` points there. Releases
  are attested and published from the new repository; 0.4.2, attested before the move,
  verifies with `--owner DracoWhitefire --signer-repo DracoWhitefire/piaf` (see "Verifying
  releases" in the README). The code of conduct is now the organization's, shared by every
  Ashlar repository; the repository's own copy is removed.

### Fixed

- **DisplayID 1.x image sizes were ten times too large.** Block `0x01` gives the size in
  0.1 mm, as edid-decode and libdisplay-info read it; piaf took it as millimetres.
  `doc/displayid-block-tags.md` also showed a 6-byte layout for the block; it is 12 bytes,
  as decoded.
- **`preferred_image_size_mm` was never set in bare `no_std` builds**, by either pipeline.
- **A DTD repeating an earlier DTD's timing replaced its entry** in
  `DisplayCapabilities::supported_modes`, so a CTA-861 extension DTD with the preferred
  timing's resolution, refresh rate and scan type took over the base block's entry (its
  timing detail and source). The first DTD declaration is now kept. A DTD still replaces a
  mode from an established, standard or VIC source, which lacks its timing detail. The
  static pipeline already kept the first.
- **piaf did not build for bare-metal targets** (e.g. `thumbv7em-none-eabi`), with or
  without `alloc`. Its `std` and `alloc` features did not reach its dependencies, so
  display-types and thiserror were always built with `std`, and the `no_std` build only
  compiled on targets that have it. Now `std` enables `alloc`, the features are forwarded
  to display-types, and display-types and thiserror are taken without their default
  features. Two places relied on the hidden `std`: the bare build imports
  `DisplayCapabilities` from `display_types::capabilities` (display-types re-exports it
  at its root only with `alloc`), and the HDR Static Metadata luminance (`50 ×
  2^(cv/32)`) is computed from a table of `2^(k/32)` instead of `f32::exp2`, with the
  same result for every code value.
- **`capabilities_from_edid_static` dropped the base block's warnings in alloc builds**
  (bare `no_std` builds kept them): `DtdPixelClockOverflow`, the DTD border warnings and
  the rest now reach the static output in every build.
- **`capabilities_from_edid_static` dropped the parser's warnings** (`SizeMismatch`,
  `UnknownExtension`, `ExtensionBlockLimitReached`), which the dynamic pipeline keeps. They
  now come first in the static output, ahead of the base block's and the handlers', and
  `warnings_dropped()` includes the ones the parser could not store.
- **Detailed Timing Blocks in a VESA Video Timing Block Extension** (CTA extended tag
  0x03) were decoded by a separate decoder that kept only the resolution, refresh rate
  and interlace flag. They now go through the same decoder as every other DTD, with the
  pixel clock, porches, sync, borders, stereo and `h_blank`, and its warnings.

### Internal

- **CI builds the `no_std` and `alloc`-only configurations for `thumbv7em-none-eabi`**,
  in `ci.yml` and in the `verify` job of `publish.yml`, as the rest of the stack does. A
  host build always has `std`, so it could not catch a dependency that needs it.

## [0.4.2] - 2026-10-18

### Internal

- **Automated publish can be triggered by `release-tag`** — `publish.yml` gains a
  `workflow_dispatch` trigger. Tags pushed with `GITHUB_TOKEN` do not start push-triggered
  workflows, so `release-tag`'s "Trigger publish workflow" step
  (`gh workflow run publish.yml`) could not start a publish run. Dispatches against a
  non-tag ref (e.g. `main`) are skipped, so they cannot publish or create a release.
- **Publishing uses crates.io trusted publishing** — `publish.yml` obtains a short-lived
  token through OIDC (`rust-lang/crates-io-auth-action`, revoked at the end of the job, and
  short-lived regardless) instead of the long-lived `CARGO_REGISTRY_TOKEN` secret. The
  upload job runs in the `release` environment, which only `v*` tags can deploy to and
  which requires a maintainer's approval. Quality gates moved to a separate `verify` job,
  so no dependency build scripts run and no cache is restored where publishing credentials
  exist. The attested `.crate` is kept as a separate copy; after upload the job fails if
  crates.io's checksum differs from it, and that same copy is attached to the GitHub
  release. Re-running a partially failed publish reuses an existing GitHub release.
  `publish.yml` refuses tags that do not match the `Cargo.toml` version.
- **Release summary before approval** — `publish.yml` gains a `summary` job that shows the
  crate, version and commit, changes since the previous published release (ignoring
  pre-release or malformed tags, and flagging a baseline that is not on crates.io), changes
  to workflow, toolchain and build configuration, manifest changes, the changelog section,
  and the `.crate` sha256 with a command to reproduce it, on the run page while the publish
  job waits for approval. The publish job refuses to attest a package whose sha256 differs
  from the reviewed one.
- **`release-tag` no longer tags after a failed promotion** — `release-tag` now promotes
  `develop` to `main` through a `release-promote/v*` branch and PR. A failed merge of the
  promote PR used to go unnoticed, after which the previous `main` commit could be tagged
  with the new version. The step now fails, and tagging requires `main` to hold exactly the
  promoted tree. It dispatches `publish.yml` with `actions: write` (it had only `read`, so
  the dispatch could not start a run), and it also accepts a squash-merged release commit
  (`Release vX.Y.Z (#N)`).
- **`release-tag` requires the fuzz smoke run too** — it now requires both CI and the fuzz
  smoke run to have passed on `develop`'s head (it checked CI only), and reports a run that
  has not finished yet as such rather than as `not-found`.
- **Release workflows only run from `develop`** — `release-prep` and `release-tag` fail when
  started from another branch, so an outdated copy of the workflow is not run against
  `develop` by mistake.
- **`release-prep` leaves the fuzz dependencies alone** — refreshing `fuzz/Cargo.lock` ran
  `cargo generate-lockfile`, which re-resolved every fuzz dependency inside the release
  commit. It now updates only `piaf`'s own entry; Dependabot proposes the rest.
- **No CI or fuzz run on promotion PRs** — CI and the fuzz workflow no longer run on pull
  requests into `main`. The only ones are `release-tag`'s `release-promote/*` PRs, whose
  content already passed both on `develop`; opened by `github-actions[bot]`, their runs
  would be held for approval and listed as `action_required` or failed.
- **Supply-chain hardening for CI** — every third-party action is pinned to a commit SHA
  of a release tag, with `dependabot.yml` keeping the pins (and both `Cargo.lock`s, the
  crate's and the fuzz crate's) current. The Rust toolchains themselves still follow
  `stable` and `nightly`. `cargo-semver-checks` is installed as a checksum-verified
  prebuilt binary (the version listed by the pinned `install-action`) instead of being
  restored from a cached `~/.cargo/bin`; `cargo-fuzz` is installed from crates.io at a fixed
  version instead of from its Git repository's latest commit. The security audit also runs
  weekly.
- **README documents release provenance** — a badge shows whether crates.io requires trusted
  publishing for this crate, and "Verifying releases" now states that versions up to 0.4.1
  carry no SLSA provenance and have no GitHub release (it claimed every release was
  attested), that they were uploaded with an API token (0.1.0 and 0.4.1 by hand, 0.2.0 to
  0.4.0 from CI), that later releases are attested and uploaded through trusted publishing,
  and how to look up a version's publishing details on crates.io.

## [0.4.1] - 2026-05-07

### Breaking changes

- **`VideoMode::refresh_rate` is now `Option<RefreshRate>`** (was `u16`). `VideoMode::new`
  accepts `impl Into<RefreshRate>` and stores `Some(...)`; integer literals require a `u32`
  suffix (e.g. `60u32`) or explicit `RefreshRate::integral(60)`. Reading `refresh_rate`
  must handle the `None` case (default-constructed `VideoMode` and any code that previously
  treated `0` as "unset"). Equality and ordering of refresh rates now go through
  `RefreshRate`'s exact rational representation, so DMT 0x58 (4096×2160) is preserved as
  `60000/1001` instead of the truncated `60`. Supersedes the prior `u8 → u16` widening
  noted in earlier unreleased notes.
- **`EdidWarning` new variant**: `UnsupportedV2BlockRevision { tag: u8, revision: u8 }`.
  Exhaustive `match` arms on `EdidWarning` must be updated.

### Added

- **DisplayID 2.x extension support** — full coverage of the 2.x tag space, decoded by the
  same `DisplayIdHandler` as 1.x; dispatch is selected by the section header version byte:
  - **`0x20`** Product Identification Block — `manufacturer_oui` on `DisplayIdCapabilities`;
    `product_code`, `serial_number`, `manufacture_date`, `display_name` on
    `DisplayCapabilities`. PNP-derived `manufacturer` is intentionally not populated.
  - **`0x21`** Display Parameters Block — `display_params_v2` (chromaticity, luminance,
    gamma, display technology, scan orientation, audio routing, CIE coordinate variant);
    `preferred_image_size_mm`, `native_pixels`, `color_bit_depth` mirrored on
    `DisplayCapabilities`.
  - **`0x22`** Type VII Detailed Timing — `supported_modes` (20-byte descriptors with
    24-bit pixel clock); decoder shared with the CTA T7VTDB path.
  - **`0x23`** Type VIII Enumerated Timing Code — `supported_modes` via DMT/VIC/HDMI VIC
    lookup, supporting both 1- and 2-byte code modes.
  - **`0x24`** Type IX Formula-Based Timing — `supported_modes` with `cvt_algorithm`
    (CVT-RB1/RB2/RB3, RB-with-CVT-RB1/RB2) and `y420` flag from byte 0. **CVT-RB v1**
    (VESA CVT 1.1 §3.4), **CVT-RB v2** (VESA CVT 1.2 §4), and **CVT-RB v3** (VESA CVT
    2.0 §4.5; baseline identical to v2 for fixed-rate descriptors) are fully expanded:
    `pixel_clock_khz`, `h_front_porch`, `h_sync_width`, `v_front_porch`, and
    `v_sync_width` are derived via `display_types::compute_type_ix_timing`. The
    RB-with-CVT-RB1/RB2 variants currently emit only the metadata; consumers can apply
    the formula themselves until full evaluation lands (see `doc/roadmap.md`).
  - **`0x25`** Dynamic Video Timing Range Limits — `dynamic_timing_range` (kHz precision
    pixel clock, 9-bit max v rate on rev ≥ 1, VRR flag); `max_pixel_clock_mhz`,
    `min_v_rate`, `max_v_rate` mirrored.
  - **`0x26`** Display Interface Features — `interface_features` (per-encoding color depth
    bitmasks, audio flags, color space + EOTF combinations bitmask).
  - **`0x27`** Stereo Display Interface — `stereo_interface_v2` (Field Sequential,
    Side-by-Side, Pixel Interleaved, Dual Interface, Multi-View, Stacked Frame,
    Proprietary, Reserved); timing scope decoded from revision bits 7:6.
  - **`0x28`** Tiled Display Topology — `tiled_topology` (same wire format as 1.x `0x12`).
  - **`0x29`** ContainerID — `container_id` (raw 16-byte UUID; mixed-endian vs RFC 4122
    interpretation deferred to consumers).
  - **`0x7E`** Vendor-Specific — `vendor_specific` (OUI + opaque payload, multiple records
    per section in payload order).
  - **`0x81`** CTA DisplayID — wraps a CTA-861 data block collection; merges into the
    existing `Cea861Capabilities` (extension tag `0x02`) via take-mutate-restore so
    `0x81`-derived data combines with a real CEA-861 extension regardless of processing
    order. Mode-producing entries also reach the static pipeline.
  - **2.x tag-space exhaustiveness test** mirrors the 1.x tag-coverage check.
- **`RefreshRate`** re-exported from `piaf` (originating in `display-types`). Constructors
  `integral(u32)`, `fractional(numer, denom)`, and `from_ratio(numer: u64, denom: u64)`
  for computing rates from large intermediate products such as
  `pixel_clock_hz / (h_total × v_total)`.
- **`CvtAlgorithm`** re-exported from `piaf` — CVT formula selector for Type IX
  descriptors. `Reserved(u8)` for reserved encodings.
- **Type VII Detailed Timing decoder shared between DisplayID 2.x (`0x22`) and the CTA
  T7VTDB path** via `decode_type_vii_descriptor_to_mode`. The CTA wrapper remains parsed
  inline; the 20-byte body decodes through the shared function.
- **`parse_cea861_data_block_collection`** — `pub(crate)` helper extracted from the CEA-861
  handler so the DisplayID 2.x `0x81` block reuses the same data-block collection parser.
  Mode-producing entries still flow through `caps.supported_modes` with dedup; CTA-specific
  state merges into `Cea861Capabilities`.
- **SLSA Build Level 2 provenance** — release artifacts are attested via
  `actions/attest-build-provenance` and verified with
  `gh attestation verify <file> --repo DracoWhitefire/piaf`.
- **`ModeSource` now populated for DTDs**: `VideoMode::source` is set to
  `ModeSource::DtdIndex(n)` (zero-based) for all Detailed Timing Descriptors decoded from
  the EDID base block and CEA-861 extension blocks. VIC- and DMT-keyed modes already had their
  source set automatically by `display-types`; this fills in the remaining gap.
- **Dependency audit pipeline** - dependencies get checked on cargo manifest changes.

### Changed

- Updated `display-types` dependency to track the V2 type set (new `RefreshRate`,
  `CvtAlgorithm`, `DisplayParamsV2`, `DynamicTimingRange`, `DisplayInterfaceFeatures`,
  `DisplayIdStereoInterfaceV2`, `DisplayIdVendorSpecific`, `ChromaticityPoint12`,
  `Chromaticity12`, `ColorDepthsFull`, `ColorDepthsSubsampled`, `ScanOrientation`,
  `StereoTimingScopeV2`, `StereoViewingMethodV2`, `StereoEye`, `DualInterfaceMirroring`,
  and the `tag::V2_*` constants); `VideoMode` gains `cvt_algorithm` and `y420` fields.

### Fixed

- **DisplayID Type I (`0x03`) descriptor decoder was structurally wrong** — every
  field was misread. The wire layout (per VESA DisplayID 1.x §4.4.2 and the
  `edid-decode` `parse_displayid_type_1_7_timing` reference) is: bytes 0–2 carry a
  24-bit pixel clock in 10 kHz units stored as `value − 1`; byte 3 carries options
  (interlaced bit 4, aspect/stereo/preferred elsewhere); bytes 4–19 carry H/V
  active/blank/front-porch/sync-width fields all stored as `value − 1`, with sync
  polarity in bit 15 of the H/V Front Porch words. The previous decoder treated
  byte 0 as options, bytes 1–2 as a 16-bit pixel clock, all subsequent fields
  shifted by one byte, and byte 19 as a flags field — none of which matches
  DisplayID. Type I has been rewritten to delegate to a shared
  `decode_type_1_7_descriptor_body(d, pixel_clock_unit_khz)` helper that Type VII
  also uses.
- **DisplayID Type V (`0x11`), Type VII (`0x22`), Type IX (`0x24`) off-by-one** —
  every multi-byte timing field (pixel clock, H/V active, H/V blank, H/V front
  porch, H/V sync width) is encoded as `value − 1` on the wire (the all-zero
  descriptor is reserved as "null"). The previous decoders read `value` raw,
  producing widths/heights one short and pixel clocks one short. Type VII now
  delegates to the shared `decode_type_1_7_descriptor_body(d, 1)` helper; Type V
  and Type IX `h_active`/`v_active` read via `checked_add(1)?` so raw `0xFFFF` is
  silently skipped instead of overflowing.

  No fixture EDIDs in `testdata/` carry DisplayID extension blocks, so the prior
  bug was masked by self-consistent synthetic tests; real-world EDIDs with Type
  I/V/VII/IX descriptors would have produced wrong `width`/`height`/`pixel_clock_khz`.

  Test helpers (`make_type_i_descriptor`, `make_type_v_descriptor`,
  `make_type_vii_descriptor`, `make_type_ix_descriptor`) now accept human-readable
  values and apply `value − 1` internally, so test assertions stay readable.
  "Zero width/height skipped" tests were repurposed as "raw 0xFFFF overflow
  skipped" since the wire format cannot represent value 0.

  All items identified in the cross-check against `edid-decode` have since been
  resolved: `CvtAlgorithm` enum reshaped to the correct variants (`Cvt`/`CvtRb`/`CvtR2`);
  Type IX/V byte 0 bit 3 decoded as `ntsc_fractional_refresh` (not bit 4, and not `y420`);
  Type IX/V bits 6:5 decoded as `TypeIxStereoMode`; Type VII byte 3 bit 7 decoded as
  `y420` (block revision ≥ 2).

### Internal

- Updated `display-types` dependency from local path to published `0.4.0`.
- Fixed two Clippy lints in tests (`same_item_push`, `identity_op`): repeated
  `p.push(0x11)` in a loop replaced with `p.extend(core::iter::repeat_n(...))`;
  `(0b00 << 6) | 1` simplified to `1`.
- Added `release-prep` and `release-tag` GitHub Actions workflows. `release-prep`
  (workflow dispatch, bump input) runs `cargo semver-checks` to validate or auto-detect
  the required version bump, stamps `CHANGELOG.md`, regenerates `Cargo.lock` and
  `fuzz/Cargo.lock`, and opens a release PR against `develop`. `release-tag` verifies
  the release commit is on `develop` and CI is green, then merges to `main`, pushes the
  version tag, and triggers the publish workflow.
- Fixed coverage ratchet CI: added `LC_NUMERIC=C` to the baseline `printf` to prevent
  locale-dependent decimal separators from corrupting `.coverage-baseline` on non-C locales.

## [0.4.0] - 2026-03-25

### Breaking changes

- **`VideoMode::with_detailed_timing` new first parameter**: `display-types` 0.2.0 adds
  `pixel_clock_khz: u32` as the first argument. Any caller that constructs a `VideoMode` via
  `with_detailed_timing` must insert the pixel clock value (in kHz) before the existing
  porch/sync arguments.

### Added

- **Pixel clock now populated for detailed-timing modes**: `VideoMode::pixel_clock_khz` is now
  set for modes decoded from Detailed Timing Descriptors. Previously it was only set for
  VIC-keyed and DMT-keyed modes. Affected sources:
  - EDID 18-byte Detailed Timing Descriptor — pixel clock read in 10 kHz units and stored as kHz
  - DisplayID Type I Short Descriptor Video Timings — same 10 kHz → kHz conversion
  - DisplayID Type II Detailed Video Timing — same 10 kHz → kHz conversion
  - DisplayID Type VI Detailed Video Timing — pixel clock already in kHz, stored directly

### Changed

- Updated `display-types` dependency from `0.1.3` to `0.2.0`.

### Internal

- **Coverage ratchet**: CI now measures line coverage across the `std` and `std + serde`
  feature sets using `cargo-llvm-cov`. The baseline is stored in `.coverage-baseline`
  (currently 93.83%); CI fails if coverage drops more than 0.1% below it. On pushes to
  `main` or `develop`, coverage improvements are committed automatically via a
  `ci/coverage-ratchet` PR.

## [0.3.2] - 2026-03-22

### Changed

- Updated `display-types` dependency from `0.1.2` to `0.1.3`. `DisplayIdCapabilities`
  is now provided by the shared crate and re-exported from `piaf` as before. DisplayID
  block tag constants (`displayid::tag`) and product type constants (`displayid::product_type`)
  are also now available directly from `display-types`.

## [0.3.1] - 2026-03-22

### Changed

- Updated `display-types` dependency from `0.1.1` to `0.1.2`. All CEA-861 output types,
  lookup tables, and OUI constants are now provided by the shared crate and re-exported
  from `piaf` as before. Downstream crates can access these directly via `display-types`
  without depending on `piaf`.

## [0.3.0] - 2026-03-22

### Breaking changes

**Shared type library**

All display capability types have been extracted into the
[`display-types`](https://crates.io/crates/display-types) crate (version 0.1.1), which is now a
required dependency. Types that were previously defined in `piaf` are now re-exported from
`display-types`; existing `use piaf::…` imports continue to work, but the types themselves now
originate from `display-types`.

The following types are affected:
`DisplayCapabilities`, `ExtensionData`, `ParseWarning`, `EdidVersion`,
`VideoMode`, `StereoMode`, `SyncDefinition`,
`Chromaticity`, `ChromaticityPoint`, `WhitePoint`, `ColorManagementData`, `DcmChannel`,
`ColorBitDepth`, `DigitalColorEncoding`, `AnalogColorType`, `DisplayGamma`,
`VideoInputFlags`, `VideoInterface`, `AnalogSyncLevel`,
`DisplayFeatureFlags`,
`ManufacturerId`, `ManufactureDate`, `MonitorString`,
`ScreenSize`,
`TimingFormula`, `GtfSecondaryParams`, `CvtSupportParams`, `CvtAspectRatios`, `CvtAspectRatio`, `CvtScaling`,
`BacklightType`, `DisplayIdInterface`, `DisplayIdStereoInterface`, `DisplayIdTiledTopology`,
`DisplayInterfaceType`, `DisplayTechnology`, `InterfaceContentProtection`, `OperatingMode`,
`PhysicalOrientation`, `PowerSequencing`, `RotationCapability`, `ScanDirection`,
`StereoSyncInterface`, `StereoViewingMode`, `SubpixelLayout`, `TileBezelInfo`,
`TileTopologyBehavior`, `ZeroPixelLocation`,
`TransferPointEncoding`, `TransferCurve`, `DisplayIdTransferCharacteristic`.

**`#[non_exhaustive]` on all output structs**

All public output structs are now marked `#[non_exhaustive]`, including `VideoMode`. Code that
constructs these structs with struct literal syntax must switch to the provided `::new(…)`
constructors. `VideoMode` specifically provides:

- `VideoMode::new(width, height, refresh_rate, interlaced)` — for modes from established
  timings, standard timings, and SVDs
- `VideoMode::with_detailed_timing(h_front_porch, h_sync_width, v_front_porch, v_sync_width,
  h_border, v_border, stereo, sync) -> Self` — builder for DTD-sourced modes, chained after
  `new`

**`serde` feature now requires `display-types/serde`**

Enabling the `serde` feature now also enables `display-types/serde`. Projects that previously
activated serde serialization by enabling only `piaf/serde` will automatically get serialization
for all re-exported types as before, with no action required.

### Fixed

- **Bare `no_std` builds**: Both `capabilities_from_edid` and `capabilities_from_edid_static`
  failed to compile in bare `no_std` mode after the type extraction. The root cause was that
  `decode_base_block` gained a `warn: &mut dyn ModeSink` parameter to route warnings in the
  absence of heap allocation, but the call sites had not been updated.
  `capabilities_from_edid_static` now initialises `StaticDisplayCapabilities` before the
  base-block decode and passes it directly as the warning sink, so base-block warnings (e.g.
  `InvalidManufacturerId`) are preserved in `StaticDisplayCapabilities::warnings` exactly as
  they were before the type extraction. `capabilities_from_edid` uses a local `NullSink`
  because `DisplayCapabilities` carries no warning storage in bare `no_std` builds; use
  `capabilities_from_edid_static` if warnings are needed in that build configuration.
- **Transfer Characteristics block with reserved encoding**: a DisplayID Transfer
  Characteristics block whose encoding byte carried the reserved value `0b11` was silently
  ignored. It now emits `EdidWarning::UnknownTransferEncoding(bits)` before skipping the
  block, consistent with how other undecodable fields are handled.

### Added

- **`display-types` dependency**: `display-types = "0.1.1"` is now a required dependency,
  providing the stable shared vocabulary between piaf and downstream consumers such as
  [concordance](https://crates.io/crates/concordance).
- **`EdidWarning::UnknownTransferEncoding(u8)`**: new warning variant emitted when a DisplayID
  Transfer Characteristics block carries a reserved encoding byte.
- **Code of conduct**: `CODE_OF_CONDUCT.md` added (Contributor Covenant 3.0).

### Internal

- `decode_base_block` gained a `warn: &mut dyn ModeSink` parameter so warnings can be routed
  to the appropriate sink in bare `no_std` builds where `DisplayCapabilities` has no warning
  storage. `NullSink` unified into a single module-level definition.
- `decode_color_bit_depth` and `decode_manufacture_date` re-exported from `capabilities::base`
  so `displayid::metadata` can import them without reaching into the private `header` submodule.
- Decoder methods that were `pub(crate)` on shared types in display-types have been moved to
  free functions inside piaf, keeping the public API of display-types free of parser internals.
- All `VideoMode` construction sites migrated from struct literal syntax to `VideoMode::new` /
  `VideoMode::with_detailed_timing`.
- Unused imports removed following the type extraction.

## [0.2.1] - 2026-03-21

### Fixed

- **alloc-only build** (`--no-default-features --features alloc`): `Vec` was not in scope inside
  the nested `unpack8`/`unpack10`/`unpack12` helpers in the DisplayID transfer characteristics
  decoder. The alloc build silently failed to compile; now covered by CI.

### Added

- **Serde round-trip tests** (`tests/serde.rs`, requires `--features serde`): 31 tests covering
  all public types that derive `Serialize`/`Deserialize`, including panel enums, panel structs
  (constructed via `serde_json::from_str` to work around `#[non_exhaustive]`), transfer types,
  and a fixture-based smoke test of `DisplayCapabilities`.
- **Fuzz targets**: a second target `capabilities_static` exercises the no-alloc pipeline
  (`capabilities_from_edid_static<64>`). The `parse_edid` target is updated to use
  `ExtensionLibrary::with_standard_handlers()` consistently for both parse and capabilities calls.
  The empty `fuzz_target_1` placeholder is removed.
- **Fuzz corpus**: real EDID fixture files seeded into both `fuzz/corpus/parse_edid/` and
  `fuzz/corpus/capabilities_static/`, providing 256-byte inputs with CEA-861 extension blocks
  previously absent from the all-128-byte generated corpus.
- **Fuzz CI workflow** (`.github/workflows/fuzz.yml`): 60-second smoke run on every push and pull
  request; 1-hour deep run on a weekly schedule (Saturdays 02:00 UTC) and on manual dispatch.
  Corpus is cached between runs; crash artifacts are uploaded automatically on failure.

### Documentation

- README: added **DisplayID 1.x coverage** table listing all 20 decoded block types (tags
  `0x00`–`0x13`) with their output fields.
- `doc/testing.md`: updated fuzzing section to cover both targets, the long-campaign workflow
  (`-max_total_time=3600` followed by `fuzz cmin`), and the CI setup.

### Internal

- `#[non_exhaustive]` added to all public enums and output structs. Exhaustive matches in
  `examples/capture_fixture.rs` and `examples/inspect_displays.rs` updated accordingly.
- `examples/inspect_displays.rs` updated to print all new DisplayID panel fields.
- alloc-only build step added to CI (`cargo build --no-default-features --features alloc`).

## [0.2.0] - 2026-03-21

### Breaking changes

**Handler trait signatures**
- `ExtensionHandler::process` now receives `blocks: &[&[u8; 128]]` (all blocks matching the
  handler's registered tag, in stream order) instead of a single `block: &[u8; 128]`. Update
  implementations to iterate or index into the slice; single-block handlers can use `blocks[0]`.
- `StaticExtensionHandler::process` now receives `blocks: &[&[u8; 128]]` and
  `ctx: &mut StaticContext<'_>` instead of `block: &[u8; 128]` and `sink: &mut dyn ModeSink`.
  Replace `sink` with `ctx` at call sites; `StaticContext` implements `ModeSink` and exposes the
  same `push_mode` / `push_warning` methods.

**`EdidWarning` new variants**
- Four new variants were added: `DisplayIdVersionUnknown`, `DisplayIdExtensionCountMismatch`,
  `DisplayIdChecksumMismatch`, `DisplayIdSectionBytesOutOfRange`. Exhaustive `match` arms on
  `EdidWarning` must be updated.

**`DisplayCapabilities` and `StaticDisplayCapabilities` new fields**
- Both structs gained many new `Option` fields for DisplayID data. Code that constructs these
  structs with a struct literal (rather than through the library) must add the new fields or
  use `..Default::default()`.

### Added

**DisplayID 1.x extension**
- `DisplayIdHandler` and `DISPLAYID_HANDLER` — built-in handler for EDID extension tag `0x70`
- `STANDARD_HANDLERS` now includes `DisplayIdHandler` alongside `Cea861Handler`
- `DisplayIdCapabilities` — decoded view of a full DisplayID section (alloc / std only)
- Fragment reassembly: consecutive `0x70` extension blocks are collected and processed as a
  single unit; the `section_byte_count` continuation mechanism is fully implemented
- Checksum verification per section with `DisplayIdChecksumMismatch` warning on failure
- Full coverage of DisplayID 1.x data blocks:
  - **0x01** Display Parameters Block — native resolution, range limits, aspect ratio, audio,
    interlacing, deinterlacing, contiguous frequency flag
  - **0x02** Color Characteristics Block — primary / white point CIE xy coordinates and bit depth
  - **0x03** Product Identification Block — manufacturer ID, product code, serial number, name
  - **0x04** Type I Short Descriptor Video Timings
  - **0x05** CTA Video Timing Block — VIC-keyed timings with native / preferred flags
  - **0x06** VESA Video Timing Block — DMT-ID keyed timings
  - **0x07** Type II Detailed Video Timing
  - **0x08** Type III Short Video Timing
  - **0x09** Type IV Short Video Timing
  - **0x0A** ASCII String Block
  - **0x0B** Product Serial Number Block
  - **0x0C** Display Device Data Block — technology, operating mode, backlight, native pixels,
    aspect ratio, orientation, rotation, scan direction, sub-pixel layout, pixel pitch,
    pixel response time, DE signal polarity
  - **0x0D** Interface Power Sequencing Block — T1–T5 timing parameters
  - **0x0E** Transfer Characteristics Block — luminance curve as an ordered list of encoded
    points (`DisplayIdTransferCharacteristic`, alloc / std only)
  - **0x0F** Display Interface Data Block — interface type, number of lanes/links, content
    protection, color depth per channel, spread-spectrum support
  - **0x10** Stereo Display Interface Data Block — viewing mode, sync interface, frame rate,
    polarity, pattern, eye-separation
  - **0x11** Video Timing Range Descriptor Block — minimum and maximum H/V rates, pixel clock range
  - **0x12** Tiled Display Topology Data Block — tile position/size, total tiled display size,
    pixel overlap, bezel width, topology ID, single-enclosure flag

**New public types (all in `piaf::` unless noted)**
- Panel types: `BacklightType`, `DisplayIdInterface`, `DisplayIdStereoInterface`,
  `DisplayIdTiledTopology`, `DisplayInterfaceType`, `DisplayTechnology`,
  `InterfaceContentProtection`, `OperatingMode`, `PhysicalOrientation`, `PowerSequencing`,
  `RotationCapability`, `ScanDirection`, `StereoSyncInterface`, `StereoViewingMode`,
  `SubpixelLayout`, `TileBezelInfo`, `TileTopologyBehavior`, `ZeroPixelLocation`
- Transfer types: `TransferPointEncoding`; `DisplayIdTransferCharacteristic`, `TransferCurve`
  (alloc / std only)
- `StaticContext` — output context passed to `StaticExtensionHandler::process`; wraps a
  `ModeSink` and is extensible without changing the trait signature

**New `DisplayCapabilities` fields** (all `Option`, default `None`)
- `display_technology`, `display_subtype`, `operating_mode`, `backlight_type`,
  `data_enable_used`, `data_enable_positive`, `native_pixels`, `panel_aspect_ratio_100`,
  `physical_orientation`, `rotation_capability`, `zero_pixel_location`, `scan_direction`,
  `subpixel_layout`, `pixel_pitch_hundredths_mm`, `pixel_response_time_ms`,
  `power_sequencing`, `transfer_characteristic` (alloc / std only),
  `display_id_interface`, `stereo_interface`, `tiled_topology`

**Test fixtures and developer experience**
- `capture_fixture` example — captures EDID binaries from connected displays
- Two new real-world test fixtures: `philips_ftv_phl.bin`, `phl_275e1_phl.bin`
- CI now publishes to crates.io on tag push

---

## [0.1.0] - 2026-03-21

### Added

**Core EDID parsing**
- `ParsedEdid` struct with `DisplayCapabilities`, `EdidWarnings`, and extension data
- `parse_edid` entry point with extensible handler and warning infrastructure
- Manufacturer ID, product code, serial number, manufacture week and year
- Video input definition with bit flags, color bit depth, color type (analog/digital)
- Physical display dimensions and gamma
- Established timings bitmap, standard timings, and 18-byte descriptor block parsing
- Chromaticity coordinates, white point descriptors, and color management data
- Preferred image size, interlacing, CVT, and range limits in `VideoMode`
- Horizontal/vertical front porch and sync width in `VideoMode`
- DTD parsing with out-of-range refresh rate handling

**CEA-861 / CTA-861 extension**
- Full VIC lookup table covering VICs 1–255 (including extended VICs 128–255)
- CEA Audio Descriptors, HDMI SPA, Max TMDS, Deep Color
- Video capability, colorimetry standards, HDR EOTFs/luminance metadata
- HDMI 2.0 Vendor-Specific Data Block (VSDB) and HDMI Forum Sink Capability Data Block
- HDMI Forum EDID Extension Override
- VESA Display Data Block (DDDB) and VTB-EXT
- Type VII (T7VTDB), Type VIII (T8VTDB with full VESA DMT 1.13 table), and Type X (T10VTDB) Video Timing Data Blocks
- VESA Vendor-Specific Audio/Video Data Blocks (VSADB, VSVDB)
- VESA Transfer Characteristic Data Block
- Spatial audio and info frame data decoding
- CEA-861 flags exposed as `bitflags` with `serde` support

**Static / zero-copy pipeline**
- `StaticDisplayCapabilities<const MAX_MODES: usize>` for fixed-size environments
- `ModeSink` trait and `EdidSource` for zero-copy implementation
- `StaticExtensionHandler` trait with `KnownExtensions` for slice-backed dispatch
- `StaticContext` and `capabilities_from_edid_static` entry point

**`no_std` support**
- Full `no_std` + `alloc` build via `std` and `alloc` feature flags
- Serial number string, display name, and unspecified text in `no_std` builds via newtype pattern
- Warnings emitted in `no_std` builds
- `Vec` replaced with slice-compatible patterns for `no_std` compatibility

**Robustness and safety**
- `EdidError` enum via `thiserror`; extensible warnings infrastructure
- Handlers can emit warnings
- Hardened manufacturer ID parsing and early return on malformed DTDs
- Overflow-safe extension block counting with `checked_mul`
- `#![deny(unsafe_code)]`
- Fuzz testing corpus and `cargo fuzz` integration

**Developer experience**
- Example script demonstrating full field extraction
- Test fixtures for real-world EDID binaries with fixture capture script
- Full rustdoc coverage
- CI pipeline with `cargo test`, `cargo rustdoc`, and `cargo fmt`
- Published to crates.io with docs.rs integration
