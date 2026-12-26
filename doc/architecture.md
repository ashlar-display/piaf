# Architecture

PIAF is organized as a small library with clear internal boundaries between byte-level parsing and higher-level capability modeling.

## Scope

PIAF reads and interprets EDID data as an input to display capability discovery.

The library covers:

- parsing and validation of raw byte slices — header verification, checksum, EDID version (1.x only), and block structure,
  sized by one block-count rule (`ExtensionCount`: byte 126, and block 1's HF-EEODB when present),
- an I/O-free read plan (`read::EdidReadPlan`) for reading an EDID from a sink: which block to read
  next and at which E-DDC segment and offset, how many blocks, which came back bad — the transport
  stays the caller's,
- full decoding of the EDID base block into typed fields,
- extension block dispatch via a pluggable handler system,
- full CEA-861 extension decoding covering all major data block types,
- full DisplayID 1.x extension decoding covering all 20 defined block types,
- full DisplayID 2.x extension decoding covering all defined metadata, timing, vendor-specific,
  and CTA DisplayID (`0x81`) block types,
- conversion into a stable `DisplayCapabilities` consumer model,
- structured diagnostics: hard errors for structurally invalid input; warnings for malformed, unknown, or suspicious content.

The following are out of scope:

- a full HDMI implementation,
- packet generation or serialization,
- driver development,
- electrical or PHY-level signaling,
- vendor-specific behavior beyond safe parsing,
- broad platform integration.

### Decoding philosophy

PIAF decodes everything a standard defines. No field is omitted because it appears
obscure or unlikely to be needed. Consumers decide which fields matter for their use case;
the library makes no judgement about importance.

`Option` fields communicate *presence or absence* — whether the source data contained a
value — not whether that value is considered significant. A field that is `None` was absent
or undecodable in the source; a field that is `Some` reflects what the display reported,
regardless of whether any particular consumer cares about it.

This principle applies to new block types as they are implemented: once a block's wire
format is specified, all of its defined fields are decoded into the model.

## Core pipeline

Two capability pipelines operate on any `EdidSource` — either `ParsedEdidRef<'_>` (zero-copy,
from `parse_edid`) or `ParsedEdid` (owned, from `parse_edid_owned`; `alloc`/`std`). Choose one pipeline per
call site:

**Dynamic pipeline** (`alloc`/`std`) — full metadata extraction, heap-allocated output:

```mermaid
flowchart LR
    A[Input Bytes] --> B[Block Validation]
    K[KnownExtensions] --> B
    B --> C[Structured Parse]
    C --> D[ParsedEdidRef]
    C --> G[Parse Warnings]
    D --> E[Extension Handlers]
    L[ExtensionLibrary] --> E
    E --> F[DisplayCapabilities]
    E --> H[Handler Warnings]
```

**Static pipeline** (all tiers, including bare `no_std`) — mode extraction, fixed-capacity output:

```mermaid
flowchart LR
    A[Input Bytes] --> B[Block Validation]
    K[KnownExtensions] --> B
    B --> C[Structured Parse]
    C --> D[ParsedEdidRef]
    D --> E[Static Handlers]
    S[StaticExtensionHandler slice] --> E
    E --> F[StaticDisplayCapabilities]
```

## Layers

### Input

The input layer is responsible only for obtaining byte buffers: a caller-provided byte slice, from a
file, a kernel sysfs node, a platform API or a bus.

For reading from a sink over DDC, `read::EdidReadPlan` holds the structure knowledge without the
I/O: the caller reads the block the plan names (its number, E-DDC segment and offset), hands it
over, and repeats until the plan is complete. The plan sizes the read by the same rule as the
parser (`ExtensionCount`), reports bad checksums and blocks beyond the caller's capacity, and
leaves whether to read a block again to the caller. It keeps no copy of the blocks, so it runs
without `alloc`; thin drivers run it over a bus (for example `hdmi-hal`'s planned `DdcBus`).

Future versions may include helpers for reading from platform-specific sources, but transport concerns should remain outside the core parser.

### Parser

The parser is responsible for:

- validating expected block sizes, with the EDID sized by byte 126 or, when block 1 carries one,
  the HF-EEODB count (`ExtensionCount`),
- checking structural markers,
- verifying checksums,
- checking the EDID version (1.x only),
- decoding known fields into structured Rust types.

The parser should avoid embedding higher-level policy decisions where possible.

### Intermediate representation

`ParsedEdidRef<'_>` (zero-copy, borrowed) and `ParsedEdid` (owned, copied; `alloc`/`std`) both preserve the
structure of the decoded data closely enough to support inspection, debugging, and later
refinement. Both implement `EdidSource`, which is the abstraction the capability pipelines
work against.

`ParsedEdidRef<'_>` is the primary output of `parse_edid` — it borrows block data directly
from the input slice without copying, in every build. With `alloc`, `ParsedEdid` is available
via `parse_edid_owned` for cases where the result must outlive the input buffer.

This representation is distinct from the end-user capability model.

### Normalization

The normalization layer converts parsed fields into a consumer-facing output structure. Two
pipelines do this work:

- **Dynamic pipeline** — `capabilities_from_edid` with `ExtensionLibrary`. Produces
  `DisplayCapabilities` with `Vec<VideoMode>`, rich extension metadata (audio, VSDB,
  colorimetry, HDR), and type-erased `Arc<dyn ExtensionData>` slots. Requires `alloc` or
  `std`.

- **Static pipeline** — `capabilities_from_edid_static` with a `&[&dyn StaticExtensionHandler]`
  slice. Produces `StaticDisplayCapabilities<N>` with a fixed-capacity mode array and the same
  scalar fields. Available at all build tiers. When called with a `ParsedEdidRef<'_>`, extension
  blocks are processed even in bare `no_std` — the borrowed slice requires no allocator.

Both pipelines share all internal parsing logic through the `ModeSink` trait abstraction.
Each has a `_with_options` form that takes the caller's `DecodeOptions`, which settle readings
the data leaves ambiguous (such as whether a DTD's blanking includes its borders); the options
reach every handler, so one setting covers the whole EDID.

Normalization does not invent data. If a field cannot be reliably determined, it is left absent
rather than filled with a default.

### Interlaced timings

An interlaced mode follows the convention documented on `display_types::VideoMode`:
`height` is the frame's active lines (1080 for 1080i), `refresh_rate` is the field rate,
`scan` is `Scan::Interlaced(FieldRule)`, and the porches, sync and `v_blank` are the first
field's. A mode decoded from a descriptor with a pixel clock and totals has its rate
computed exactly, half line included; a progressive Detailed Timing Descriptor or
DisplayID detailed timing has an exact rate too (60.004 Hz, not 60), and every one of them
has `v_blank`.

**Readings.** Decoders disagree on what an interlaced descriptor's vertical values mean, so
the decoder takes a reading and records it in `VideoMode::interlace_reading`: `Agreed`
where every reading gives the same mode, `Assumed` where they give different modes (and a
warning follows), `Chosen` where the caller settled it. A policy option is `Unsettled`
(the default) or `Fixed(reading)`; `Fixed` applies the reading, records `Chosen` and does
not warn.

| Option | Default reading | Other readings |
|---|---|---|
| `dtd_interlace_policy` | `FieldLines`: the vertical values are field lines (edid-decode, fbdev, NVIDIA) | `FieldLinesAtCeaSizes`: field lines only at the seven CEA interlaced sizes, frame lines otherwise (Linux DRM, the X server) |
| `displayid_interlace_policy` | `FrameActive`: active and blanking in frame lines, front porch and sync per field | `FieldLines`: every value in field lines (NVIDIA, L4T); `FrameHalved`: front porch, sync and back porch halved (edid-decode) |
| `type_iii_rate_policy` | `Field`: the stored rate is the field rate (NVIDIA) | `Frame`: the stored rate is the frame rate, CVT's input (libdisplay-info's tool) |

Where each reading comes from (file and line at the commits listed below; paths are
relative to each repository):

- DTD `FieldLines`: edid-decode doubles the active lines
  (`utils/edid-decode/parse-base-block.cpp:1092`–`:1094`); fbdev doubles active lines,
  porches and sync (`drivers/video/fbdev/core/fbmon.c:591`–`:596`); NVIDIA keeps the stored
  values as field lines (`src/common/modeset/timing/nvt_edid.c:558`–`:562`).
- DTD `FieldLinesAtCeaSizes`: Linux converts only the seven sizes and takes any other
  interlaced DTD as frame lines (`drivers/gpu/drm/drm_edid.c:3516`–`:3542`); the X server
  does the same (`hw/xfree86/modes/xf86EdidModes.c:536`–`:557`).
- DisplayID `FieldLines`: NVIDIA (`src/common/modeset/timing/nvt_edidext_displayid.c:519`–
  `:533`, the rate from `VTotal * 2 + 1` at `nvt_util.c:326`–`:348`) and L4T
  (`nvidia/drivers/video/tegra/dc/edid_disp_id_ext.c:103`–`:108`). `FrameHalved`:
  edid-decode (`utils/edid-decode/parse-displayid-block.cpp:359`–`:364`).
- Type III `Field`: NVIDIA (`nvt_edidext_displayid.c:704`–`:741`); `Frame`: libdisplay-info's
  tool (`di-edid-decode/displayid.c:280`–`:282`).
- `Omit`: fbdev (`fbmon.c:589`–`:590`) and L4T (`edid_disp_id_ext.c:80`–`:81`); `Include`:
  edid-decode (`utils/edid-decode/edid-decode.cpp:669`–`:674`) and NVIDIA
  (`nvt_edid.c:596`–`:600`).

An unsettled DTD whose size is one of the seven CEA interlaced sizes — (1920, 540),
(720, 240), (1440, 240), (2880, 240), (720, 288), (1440, 288), (2880, 288) — is `Agreed`:
every reading gives the same mode there. Every interlaced DisplayID detailed timing (Types
I, II, VI and VII, and a CTA Type VII video timing block) is `Assumed` when unsettled.
Under `FieldLines` the frame total is `2 × (active + blanking + borders) + 1`, the second
field one line longer; under `FieldLinesAtCeaSizes` outside the seven sizes the stored
values are frame values, halved as Linux halves a frame mode for field hardware
(`drivers/gpu/drm/drm_modes.c:1364`–`:1371`, commit `4dce97c6c265`). That reading
reproduces Linux's mode exactly when the active lines, front porch and sync are even and
the descriptor has no borders (Linux reads none, `hw/xfree86/modes/xf86EdidModes.c:626` in
the X server it shares the conversion with); `InterlacedHalfLineDropped` reports an odd
value, `InterlacedFrameLineDtdHasBorders` the borders.

**Settings.** Thirty-six options choose between behaviours that are all legitimate; they never
warn for their own sake.

| Option | Default | Other |
|---|---|---|
| `vic39_dtd` | `Recognise` | `Never` |
| `established_interlaced` | `Interlaced`: the standard (VESA E-EDID A.2) | `Progressive`: piaf's earlier reading |
| `established_non_dmt` | `SizeAndRate`: the five established formats DMT does not list carry no timing, as E-EDID gives them | `LinuxTimings`: Linux DRM's timings for the four, edid-decode's Macintosh mode for 1152 × 870; `Omit`: no mode, as NVIDIA reads them |
| `established_1152x870` | `AsNamed`: 1152 × 870 @ 75 Hz, as E-EDID names it | `Dmt1152x864`: DMT 0x15, as Linux, the X server and fbdev read it |
| `established_iii_version` | `AnyVersion`: Established Timings III in every EDID version | `FromEdid11`: from EDID 1.1, as Linux reads it; `FromEdid14`: from EDID 1.4, as NVIDIA reads it |
| `interlaced_rate_half_line` | `Include`: the rate counts the half line of the frame total | `Omit`: the field total without the half line |
| `type_iii_interlace` | `Honour`: the standard (DisplayID 1.3) | `Ignore`: the timing is progressive |
| `type_vii_aspect_code_8` | `Calculate`: aspect code 8 on a DisplayID Type VII timing or a CTA video timing block's is the active size reduced, kept when it is one of the eight ratios, the standard (DisplayID 2.1a) and NVIDIA | `Undefined`: no aspect, as edid-decode and libdisplay-info read it |
| `dtd_aspect_image_size` | `AsAspect`: a Detailed Timing Descriptor's image size of 16 × 9 mm or 4 × 3 mm declares the mode's `picture_aspect` (16:9, 4:3) and is no size, so `preferred_image_size_mm` is `None` for it; the standard (VESA E-EDID) and libdisplay-info (which discards the sizes) | `AsMillimetres`: they are sizes, no aspect, as Linux, NVIDIA and edid-decode read every size |
| `standard_248_pixels` | `Unused`: a standard timing with first byte `00h` is unused, as the standard reserves it | `Decode`: 248 pixels wide, as Linux DRM, the X server and NVIDIA read it |
| `standard_256_pixels` | `Decode`: a standard timing with first byte `01h` is 256 pixels wide, the standard (VESA E-EDID A.2) | `Skip`: as edid-decode, fbdev and NVIDIA skip it |
| `standard_ascii_spaces` | `Decode`: the code `20h 20h` is a timing, the standard | `Unused`: as Linux and the X server treat it |
| `standard_aspect_00` | `ByVersion`: aspect `00` is 1:1 before EDID 1.3, the standard | `SixteenTen`: 16:10 in every version, as libdisplay-info reads it |
| `standard_dmt_match` | `ByCode`: a standard timing is its DMT entry by the 2-byte code, the standard | `SizeAndRateReducedWhenSupported`: by size and rate, reduced blanking first when the monitor supports it, as Linux DRM does; `SizeAndRateNormalFirst`: by size and rate, reduced blanking second, as NVIDIA does |
| `cvt_3_byte_unused` | `AllZeroAfterFirst`: a CVT 3 Byte Code descriptor's codes #2–#4 of `00 00 00` are unused, as the standard pads them; code #1 is always read (edid-decode, libdisplay-info) | `AllZero`: any `00 00 00` code, as Linux DRM reads it; `FirstByteZero`: any code whose byte 0 is `00h`, as NVIDIA reads it |
| `cvt_3_byte_codes` | `Read`: the codes are decoded into modes, the standard | `Ignore`: none decoded, as the X server decodes none; the timing bits stay as read |
| `interface_content_protection` | `Bits2To0`: a DisplayID Display Interface block's content protection is bits 2:0, the standard (DisplayID 1.3), as NVIDIA reads it | `Bits3To0`: bits 3:0, as edid-decode reads it |
| `stereo_dual_interface_eye` | `Bit0Left`: a Stereo Display Interface block's dual interface bit 0 = 1 is the left eye, the standard (DisplayID 1.3, 2.x) | `Bit0Right`: the right eye, as edid-decode reads it |
| `stereo_stacked_frame` | `Reserved`: stacked frame bit 0 = 1 is reserved, the standard | `RightOnTop`: the top is the right eye, as edid-decode reads it; `NotRead`: no parameter, as NVIDIA keeps the code |
| `stereo_timing_codes` | `Read`: the timing-code lists are read, the standard | `Ignore`: as NVIDIA does |
| `stereo_reserved_code_type` | `Keep`: a reserved code type's codes are kept as reserved | `Drop`: as edid-decode drops them |
| `stereo_blocks` | `Every`: every block, in order, as the standard allows | `LastOnly`: the last of each tag, as NVIDIA keeps it |
| `displayid_type_i_bit_7` | `Preferred`: a Type I timing's byte 3 bit 7 is preferred in every block revision, the standard (DisplayID 1.3 §4.4.1), as libdisplay-info, Linux and NVIDIA read it | `Ycbcr420FromRevision2`: from revision 2 it is 4:2:0 support (not recorded as preferred, `y420` set), as edid-decode reads it |
| `displayid_short_preferred` | `Read`: Type III and Type V timings' preferred bit (byte 0 bit 7) is read, the standard | `Ignore`: neither is, as NVIDIA reads them |
| `t7vtdb_bit_7` | `Ycbcr420`: the Type VII descriptor in a CTA-861 T7VTDB reads byte 3 bit 7 as 4:2:0 support (`y420`), as edid-decode reads it, at any pixel clock | `Preferred`: as libdisplay-info reads it; the source is recorded as preferred, no `y420`. `Ycbcr420AboveMinimumPixelClock`: as NVIDIA reads it, 4:2:0 only above 590,000 kHz, otherwise neither |
| `displayid_type_vii_bit_7` | `ByRevision`: a DisplayID 2 Type VII timing's byte 3 bit 7 is preferred in revisions 0 and 1 and 4:2:0 support from revision 2, the standard (DisplayID 2.1a §4.3.1), edid-decode and NVIDIA | `AlwaysPreferred`: preferred in every revision, as Linux reads it |
| `svd_221_to_235` | `AsByte`: a Short Video Descriptor byte from 221 to 235 is that VIC, which names no timing (Linux, NVIDIA, libdisplay-info, edid-decode) | `LowSevenBits`: VICs 93–107, as Qualcomm's msm8998 driver reads them |
| `y420_vdb_native_svd` | `Read`: bytes 129–192 of a YCbCr 4:2:0 Video Data Block are VICs 1–64 (Linux, NVIDIA, libdisplay-info) | `Invalid`: no timing, as HiSilicon's driver reads them |
| `svd_zero_byte` | `KeepsPosition`: a 00h byte in a Video Data Block takes a position, which the Capability Map's bits count (Linux, NVIDIA, edid-decode) | `Skipped`: it takes none, as HiSilicon's driver has it |
| `hdr_luminance_zero` | `NotIndicated`: a byte of 0 in the HDR static metadata block's maximum, frame-average or minimum luminance is `None`, and there is no minimum without a maximum, a minimum byte left so being reported as `EdidWarning::HdrMinLuminanceWithoutMax` (libdisplay-info; GStreamer and NVIDIA for the maximum and frame average; for a minimum byte of 0 it is chosen) | `ByFormula`: a maximum or frame average of 0 is 50 cd/m² and the minimum is worked from the maximum, as edid-decode reads them |
| `range_limit_offsets` | `FromEdid14`: the range limits descriptor's rate offset flags add 255 from EDID 1.4, which defines them (E-EDID A.2 §3.10.3.3); flags left unapplied below it are reported as `EdidWarning::RangeLimitOffsetsBeforeEdid14` (Linux DRM, edid-decode, NVIDIA, libdisplay-info) | `AnyVersion`: in every version, as the X server applies them; `Never`: in none, as fbdev, ST's driver and Xilinx read the rates |
| `range_limit_lone_min_offset` | `Ignore`: a minimum rate offset flag without its maximum's, which is reserved (E-EDID A.2 Table 3.26), adds nothing, and is reported as `EdidWarning::RangeLimitMinOffsetWithoutMax` (edid-decode, NVIDIA; chosen, no majority) | `Apply`: it adds 255 to the minimum, as Linux DRM and the X server apply it; `DropDescriptor`: nothing is decoded from the descriptor (its CVT reduced blanking declaration still counts), as libdisplay-info drops it |
| `range_limit_zero_rate` | `NotIndicated`: a minimum or maximum rate byte of 0, which is reserved, is `None`, with its offset flag or without, and is reported as `EdidWarning::RangeLimitZeroRate` (NVIDIA, the X server and i915 for a maximum; chosen for a minimum) | `AsWritten`: the byte is a rate, 0 or with its offset 255, as Linux DRM's inferred modes and ST's driver hold a mode to it; `DropDescriptor`: nothing is decoded from the descriptor (its CVT reduced blanking declaration still counts), as libdisplay-info drops it |
| `range_limit_zero_pixel_clock` | `NotIndicated`: a maximum pixel clock byte of 0, which is reserved, is `None`, and is reported as `EdidWarning::RangeLimitZeroPixelClock` (Linux DRM, edid-decode, NVIDIA, libdisplay-info) | `AsWritten`: a maximum of 0, as ST's driver holds a mode to it and Xilinx stores it |
| `range_limit_inverted_range` | `AsWritten`: a range limits minimum rate above its maximum, which E-EDID does not allow, is given as it stands and reported as `EdidWarning::RangeLimitMinAboveMax` (Linux DRM, NVIDIA, the X server, edid-decode) | `DropDescriptor`: nothing is decoded from the descriptor (its CVT reduced blanking declaration still counts), as libdisplay-info drops it |
| `range_limit_ff_pixel_clock` | `AsWritten`: a maximum pixel clock byte of FFh is 2550 MHz, as E-EDID gives it (edid-decode, libdisplay-info, NVIDIA) | `NotIndicated`: it is `None`, as Linux DRM reads it, and the X server on a descriptor without CVT support |

**VIC 39.** The timing of VIC 39 (1080i50 with 1250 lines: 1920 × 540 per field, 72.00 MHz,
384 blanking pixels, front porch 32, sync 168, 85 blanking lines, front porch 23, sync 5, no
borders, digital separate sync with positive horizontal and negative vertical polarity) is
the one interlaced format whose fields have equal blanking. A DTD with that timing is read
as `FieldsEqual` (1250 lines, exactly 50 Hz) when a CTA Video Data Block of the EDID lists
VIC 39, as edid-decode does (v4l-utils `d2e89246cefc`,
`utils/edid-decode/parse-base-block.cpp:1095`–`:1103`; piaf leaves out its SPWG notebook
exclusion, as it does not decode that layout). Without VIC 39 in the EDID it is an ordinary
interlaced timing with 1251 lines (about 49.96 Hz) and `Vic39TimingWithoutVic39` follows.
`vic39_dtd: Never` always reads it as ordinary. The check covers base-block, CTA and VTB-EXT
DTDs against every CTA block's Video Data Blocks; CTA data inside DisplayID is not scanned.
A CTA block whose DTD offset (byte 2) is 0 is scanned to its end, as piaf's CTA decoder reads
it; edid-decode scans nothing there (`utils/edid-decode/parse-cta-block.cpp:3030`–`:3056`),
so piaf can recognise VIC 39 in such a block where edid-decode does not. `edid_facts` gathers
the facts for a caller that drives handlers itself.

**Facts.** What a decoder needs to know before it reaches the block that carries it is
gathered once, before the base block is decoded, in `EdidFacts` (`cta_lists_vic_39`: an SVD
byte `0x27` or `0xA7` in a Video Data Block of any CTA extension block). Handlers see
the facts through `HandlerContext::facts()` and `StaticContext::facts()`.

**Rates and blanking.** A DTD's or DisplayID detailed timing's rate is exact. A DTD whose
exact rate is above 65 535 Hz (in whole hertz) or does not fit a `RefreshRate` is dropped
with `DtdPixelClockOverflow`. A blanking that cannot hold the front porch and sync leaves
`v_blank` `None` (`DtdVerticalBlankingInconsistent` for a DTD,
`DisplayIdVerticalBlankingInconsistent` for a DisplayID timing, where a stored blanking too
small for the halved reading counts too), and an interlaced mode's field rule is then
`Unknown`.

**Warnings.** `InterlacedDtdOutsideCeaSizes`, `InterlacedDisplayIdTiming`,
`InterlacedTypeIiiRateAmbiguous` and `Vic39TimingWithoutVic39` report an assumed reading
(the first three under an unsettled policy). `InterlacedDisplayIdEvenTotal` reports an
interlaced Type I or II timing whose stored active plus blanking is even, where DisplayID 1.3
§4.4.1.1 requires an odd total, and `InterlacedHalfLineDropped` a reading that halved an odd
stored value. `DtdVerticalBlankingInconsistent` is the vertical twin of
`DtdBlankingInconsistent`: the blanking, less the borders under the border reading, cannot
hold the front porch and sync, and `v_blank` stays `None`.

**Type III, V and IX.** An interlaced DisplayID Type III timing carries a rate and no timing:
it is `Interlaced(FieldRule::Unknown)` with no `v_blank`, and a stored frame rate is doubled
to the field rate. A Type IX timing whose algorithm gives a computed timing has its
`v_blank` from it. The established 1024 × 768 @ 87 Hz timing (byte `0x24`, bit 4) is
VESA DMT 0x0F.

**Established timings.** An Established Timings I or II bit that is a DMT entry, and every
Established Timings III bit (E-EDID A.2 Table 3.36, reduced blanking included), is its DMT
mode with its timing. The five Established Timings I and II formats DMT does not list carry
size and rate only, Linux's timings, or no mode, under `established_non_dmt`. An
established mode's source is its bit: `ModeSource::Established { timing }` for
Established Timings I or II, whatever the options decode it as, and
`ModeSource::EstablishedIii { slot, timing }` for Established Timings III, `slot` being the
descriptor's (0–3).

**Standard timings.** A standard timing, in bytes `0x26`–`0x35` or a Standard Timing
Identifier descriptor (`0xFA`), whose 2-byte code VESA DMT lists (DMT 1.13 Table 2-1,
display-types' `dmt_id_from_std_code`) is that DMT mode, with its timing, in every EDID
version: the code names the entry, so `(81, 00)h` is 0x1C, not the reduced-blanking 0x1B.
Its source is `ModeSource::Standard { place, index, dmt_id }`: `place` `None` for bytes
`0x26`–`0x35` or the FAh descriptor's slot, `index` the code's position there (unused codes
counted), and `dmt_id` the code's Table 2-1 entry, whatever the settings below decode the
code as. Any other code is its size and rate only, its height from the aspect
bits, `00` being 1:1 before EDID 1.3 and 16:10 from 1.3. `01 01` and `00 00` are unused. By
default a first byte `00` is unused too, and a first byte `01` with another second byte is
256 pixels; the settings above (`standard_248_pixels`, `standard_256_pixels`,
`standard_ascii_spaces`, `standard_aspect_00` and `standard_dmt_match`) give the other
readings.

**CVT 3-byte codes.** A CVT 3 Byte Code descriptor (`0xF8`, E-EDID A.2 §3.10.3.8, Table 3.35)
holds four codes. By default a code is unused when it is #2–#4 and `00 00 00`, as the
standard pads an undefined one; code #1 is always read. An unused code is neither in
`timing_bits` nor decoded. A code that is read whose byte 0 is `00h`, the lines value's low
byte the standard reserves, is decoded with `Cvt3ByteReservedLines`. Each supported-rate bit
is a declaration of its own (`ModeSource::Cvt3Byte`). `cvt_3_byte_unused` and
`cvt_3_byte_codes` give the other implementations' readings.

**Every declaration.** `supported_modes` holds one entry per declaration, in both
pipelines and every build: a mode the EDID declares as an established timing, a standard
timing, a DTD and an SVD is four entries, each with its source and its own timing (the
table's for a code, the descriptor's for a DTD). piaf merges nothing: everywhere a mode is
added (`ModeSink::push_mode`, the DTD decoder, the CTA paths) it is kept, appended to
`DisplayCapabilities` and, in the static pipeline, stored where the caller's `ModeOrder`
ranks it (a mode added after the parse too: `insert_mode` refuses one given with another
order than the list's). Which declarations are one mode is a rule the caller chooses, with `mode_groups`
on either output (display-types' `group_modes`) and `ExactTiming` or a rule of its own:
whether a DTD's 60.004 Hz and the established 60 Hz entry are one mode, or VIC 20 and a VIC
39 DTD the EDID does not list as VIC 39, is that rule's answer, not the parser's.

**DisplayID Type II.** The vertical blanking is byte 9 plus one, and the front porch and
sync width are the nibbles of byte 10, each plus one (DisplayID 1.3 §4.4.2; edid-decode
`utils/edid-decode/parse-displayid-block.cpp:426`–`:428` and NVIDIA open-gpu-kernel-modules
`src/common/modeset/timing/nvt_edidext_displayid.c:648`–`:650`).

Sources (repository, commit): edid-decode in v4l-utils `d2e89246cefc`; libdisplay-info
`548330bca9bd`; Linux `4dce97c6c265`; the X server `3e446104fe60`; NVIDIA
open-gpu-kernel-modules `a4b95f6a2db0`; NVIDIA L4T (OE4T linux-tegra-4.9) `ea4853708c52`.

### Diagnostics

Diagnostics should distinguish between:

- **hard errors**, which prevent useful parsing,
- **warnings**, which indicate malformed, unsupported, or suspicious but non-fatal data.

This distinction is important because real display data is often imperfect. Warnings are collected from both the parser and the extension handlers and surfaced on the output structures, in the order they occurred: the parser's first, then each handler's in the order it found them, the same in every pipeline.

The parser's warnings are `EdidWarning` values in every build, behind the same accessors
(`warnings()`, `iter_warnings()`, `warnings_dropped()`) on `ParsedEdidRef` and `ParsedEdid`.
`DisplayCapabilities` (`alloc`/`std`) stores its warnings as `ParseWarning` — a type-erased
`Arc<dyn Error + Send + Sync + 'static>`. This keeps the warning channel open to custom
extension handlers, which can push their own error types without modifying the core
`EdidWarning` enum. Built-in library code emits `EdidWarning` variants; callers use
`downcast_ref` to recover concrete types. `StaticDisplayCapabilities` stores `EdidWarning`
values directly, up to a fixed capacity, and counts the rest. Where storage is fixed, nothing
is lost silently: `warnings_dropped()` reports what did not fit.

## Design principles

- Keep byte parsing deterministic and testable
- Keep capability modeling stable and ergonomic
- Avoid coupling transport, parsing, and policy logic
- Prefer explicit types over loosely structured maps or tuples
- Never invent data — absent information is represented as `None`, not as a guess

### DisplayCapabilities is a data struct, not a decision layer

`DisplayCapabilities` holds decoded values from the EDID — nothing more. Methods that
compute derived results (preferred mode, bandwidth checks, HDR detection, DPI, mode
filtering) do not belong on the struct.

Helpers of this kind belong in [`display-types`](https://crates.io/crates/display-types) as
free functions that accept `&DisplayCapabilities` as input. Keeping them there makes them
available to all consumers of the shared type library without depending on the parser, and
avoids encoding policy or heuristics into what is fundamentally a decoded representation.

## Technical constraints

- **`no_std` compatibility**: The core library avoids the Rust standard library to remain usable in firmware, bootloaders, and embedded systems. `alloc` may be used where dynamic allocation is required (e.g., for extension block storage and the dynamic handler pipeline). The static pipeline and all scalar field decoding are available without any allocator.
- **Zero-copy**: `parse_edid` returns `ParsedEdidRef<'_>`, which borrows the base block and all extension blocks directly from the input slice. No block data is copied unless `parse_edid_owned` is called explicitly.
- **Dead-code warnings in bare `no_std` builds**: Without `alloc` or `std`, the handler layer is absent and the `pub(crate)` decode functions on model types (e.g. `ManufactureDate::from_edid_bytes`) appear unused. These functions are intentionally left available — a consumer with no handler pipeline can still call them directly. A blanket `#![cfg_attr(not(any(feature = "alloc", feature = "std")), allow(dead_code, unused_imports))]` in `lib.rs` suppresses the noise without removing the items.
- **Attested releases.** From 0.4.2, every release is published through a GitHub Actions
  workflow, with crates.io trusted publishing, that signs the `.crate` package with
  [SLSA Build Level 2](https://slsa.dev) provenance. Verify with
  `gh attestation verify <file> --repo ashlar-display/piaf` (0.4.2, from before the move to
  the `ashlar-display` organization: see "Verifying releases" in the README). Versions up
  to 0.4.1 carry no provenance.

