# Data model

PIAF keeps a clear separation between parsed source data and normalized capability output.

## Parsed representation

Two types represent the parsed EDID. Both implement `EdidSource` and are accepted by the
capability pipelines.

**`ParsedEdidRef<'a>`** — the zero-copy output of `parse_edid`. Borrows block data directly
from the input slice; no bytes are copied. Extension blocks are accessible at all build tiers
including bare `no_std`, because they are borrowed rather than allocated.

```rust
pub struct ParsedEdidRef<'a> {
    pub base_block: &'a [u8; 128],
    pub num_extensions: usize,
    // warnings: private; see the accessors below
}
```

**`ParsedEdid`** (`alloc`/`std`) — the owned output of `parse_edid_owned`. Copies block bytes
out of the input so the result can outlive the input buffer.

```rust
pub struct ParsedEdid {
    pub base_block: [u8; 128],
    pub extensions: Vec<[u8; 128]>,
    // warnings: private; see the accessors below
}
```

Without `alloc` there is no owned form: keep the input buffer and use `ParsedEdidRef`, which
borrows the extension blocks and needs no allocator.

Both types offer the parse-phase warnings through the same accessors, in every build:

```rust
let all: &[EdidWarning] = parsed.warnings();
for warn in parsed.iter_warnings() { /* &EdidWarning */ }
let lost: u16 = parsed.warnings_dropped();
```

With `alloc` every warning is kept and `warnings_dropped()` is 0. Without it, `parse_edid`
stores up to `MAX_PARSE_WARNINGS` (8) and counts the rest.

Both structures are useful for:

- debugging,
- inspecting exact decoded content,
- preserving information that may not fit neatly into a simplified model,
- supporting future extensions.

## Capability representation

PIAF provides two output types depending on the pipeline used.

### `DisplayCapabilities` (dynamic pipeline, `alloc`/`std`)

The consumer-facing output for the dynamic pipeline. Fields are `Option` where the source
data may be absent or undecodable. `set_extension_data` and `get_extension_data` allow handlers to attach
typed custom data without modifying the struct.

```rust
pub struct DisplayCapabilities {
    // Identity
    pub manufacturer: Option<ManufacturerId>,
    pub manufacture_date: Option<ManufactureDate>,
    pub edid_version: Option<EdidVersion>,
    pub product_code: Option<u16>,
    pub serial_number: Option<u32>,
    pub serial_number_string: Option<MonitorString>,
    pub display_name: Option<MonitorString>,
    pub unspecified_text: [Option<MonitorString>; 4],
    // Input
    pub digital: bool,
    pub color_bit_depth: Option<ColorBitDepth>,
    pub base_color_bit_depth: Option<ColorBitDepth>, // the base block's own
    pub video_interface: Option<VideoInterface>,
    pub analog_sync_level: Option<AnalogSyncLevel>,
    // Color
    pub chromaticity: Chromaticity,
    pub gamma: Option<DisplayGamma>,
    pub display_features: Option<DisplayFeatureFlags>,
    pub digital_color_encoding: Option<DigitalColorEncoding>,
    pub analog_color_type: Option<AnalogColorType>,
    pub color_management: Option<ColorManagementData>,
    pub white_points: [Option<WhitePoint>; 2],
    // Physical
    pub screen_size: Option<ScreenSize>,
    pub preferred_image_size_mm: Option<(u16, u16)>,
    // Timing
    pub min_v_rate: Option<u16>,
    pub max_v_rate: Option<u16>,
    pub min_h_rate_khz: Option<u16>,
    pub max_h_rate_khz: Option<u16>,
    pub max_pixel_clock_mhz: Option<u16>,
    pub timing_formula: Option<TimingFormula>,
    pub preferred_timing: Option<VideoMode>, // every build, unlike supported_modes
    pub timing_bits: Option<BaseTimingBits>, // the base block's timing bits, as read
    // The mode list is private: `supported_modes()` (every declaration, in `modes_order()`,
    // empty without `alloc`), `push_mode`, `sort_modes`; `set_modes`, `take_modes` with `alloc`.
    // Panel (from DisplayID, alloc/std only):
    pub display_technology: Option<DisplayTechnology>,
    pub operating_mode: Option<OperatingMode>,
    pub backlight_type: Option<BacklightType>,
    pub native_pixels: Option<(u16, u16)>,
    pub physical_orientation: Option<PhysicalOrientation>,
    pub rotation_capability: Option<RotationCapability>,
    pub zero_pixel_location: Option<ZeroPixelLocation>,
    pub scan_direction: Option<ScanDirection>,
    pub subpixel_layout: Option<SubpixelLayout>,
    pub pixel_pitch_hundredths_mm: Option<u16>,
    pub pixel_response_time_ms: Option<u8>,
    pub data_enable_used: Option<bool>,
    pub panel_aspect_ratio_100: Option<u32>,
    pub power_sequencing: Option<PowerSequencing>,
    // `transfer_characteristic()` and `set_transfer_characteristic`, alloc/std only.
    pub display_id_interface: Option<DisplayIdInterface>,
    pub tiled_topology: Option<DisplayIdTiledTopology>,
    // Diagnostics and extension data are private too: `push_warning`, `iter_warnings()` and
    // `warnings_dropped()` in every build, `warnings()`, `get_extension_data` and the rest
    // with `alloc`.
}
```

Rate fields (`min_v_rate`, `max_v_rate`, `min_h_rate_khz`, `max_h_rate_khz`) are `u16`
rather than `u8` because the `0xFD` range limits descriptor can add a 255-unit offset to
extend beyond the 8-bit range.

`preferred_timing` is the base block's first timing descriptor, with its full timing and
source `Dtd { block: 0, area: DtdArea::Descriptors, index: 0 }`: EDID 1.4 and later always
have one, EDID 1.3 and earlier only with the preferred-timing feature bit set (as
edid-decode, libdisplay-info and Linux's DRM read it). `preferred_image_size_mm` is that
descriptor's image size, under the same rule, except a size of 16 × 9 or 4 × 3 mm: that
declares the mode's `picture_aspect` and is no size (`dtd_aspect_image_size`, which reads such a
size as millimetres instead). Every timing descriptor, in the base block or a CTA extension,
declares its aspect so. Known gap until each descriptor's own size is
decoded: an EDID 1.3 or earlier without the feature bit reports no size, even when its first
timing descriptor gives one; the field's documentation in display-types says where to read
it meanwhile. Extension blocks never fill either. Only the base block's handler sets them; a
base handler that corrects them is registered after it ([extensibility](extensibility.md)).

### `StaticDisplayCapabilities<const MAX_MODES: usize>` (static pipeline, all tiers)

The output type for `capabilities_from_edid_static`. Contains all the same scalar fields as
`DisplayCapabilities` (same names, same types), plus a fixed-capacity array for modes and
private, fixed-capacity warning storage:

```rust
pub struct StaticDisplayCapabilities<const MAX_MODES: usize> {
    // All scalar fields identical to DisplayCapabilities
    pub manufacturer: Option<ManufacturerId>,
    // ...
    pub preferred_timing: Option<VideoMode>, // set even when supported_modes is full
    pub timing_bits: Option<BaseTimingBits>,

    // Mode storage: the first MAX_MODES declarations by the order
    pub supported_modes: [Option<VideoMode>; MAX_MODES],
    pub num_modes: usize,

    // Warning storage, the dropped-mode count and the order's kind (private; see the
    // accessors below)
}
```

Access modes through the iterator rather than indexing directly; warnings are only
reachable through accessors, which are the same in every build:

```rust
for mode in caps.iter_modes() { /* &VideoMode */ }
for warn in caps.iter_warnings() { /* &EdidWarning */ }
let all: &[EdidWarning] = caps.warnings();
let lost: u16 = caps.warnings_dropped(); // beyond MAX_STATIC_WARNINGS (8)
let missed: u16 = caps.modes_dropped(); // beyond MAX_MODES (an upper bound)
```

### `VideoMode` construction

`VideoMode` is `#[non_exhaustive]`. Use the constructors provided by `display-types` rather
than struct literal syntax:

```rust
// A mode known by its size and rate only (a standard timing, or an established format
// VESA DMT does not list):
let mode = VideoMode::new(1920, 1080, 60, false);

// Full DTD mode with pixel clock, blanking-interval, and sync fields:
let mode = VideoMode::new(1920, 1080, 60, false)
    .with_detailed_timing(148500, 88, 44, 4, 5, 0, 0, StereoMode::None,
                          Some(SyncDefinition::DigitalSeparate {
                              h_sync_positive: true,
                              v_sync_positive: true,
                          }));
```

All other fields (`pixel_clock_khz`, `h_front_porch`, `h_sync_width`, etc.) default to
`None` / `0` when not set via `with_detailed_timing`. This matches the sparse data
available for a mode known by its size and rate only, such as a standard timing DMT does not
list.

`dtd_border_reading` is `Some` only when the caller settled the reading of a DTD's borders
with `DtdBorderPolicy::Fixed`: the mode's refresh rate and `h_blank` follow that reading.
`None` means it was not settled; for a DTD with borders, piaf then read EDID 1.3 and emitted
`DtdBordersAmbiguous`, and a consumer may need to consider the 1.4 reading as well.

`scan` is `Scan::Progressive` or `Scan::Interlaced(FieldRule)`. For an interlaced mode `height`
is the frame's active lines, `refresh_rate` is the field rate, and the porches and `v_blank`
are the first field's; `VideoMode::frame_total_lines` gives the frame total. `v_blank` is set
from every DTD and DisplayID detailed timing, and `None` where the source gives no vertical
blanking. `interlace_reading` records how the decoder settled an ambiguous interlaced
descriptor (`Chosen`, `Assumed` or `Agreed`); `None` for progressive modes and modes from
tables. See the Interlaced timings section of the architecture document.

Modes beyond capacity are not stored but counted in `modes_dropped()`. Warnings beyond
`MAX_STATIC_WARNINGS` are not stored but counted in `warnings_dropped()`. 64 is a reasonable default for `MAX_MODES`.

`StaticDisplayCapabilities` does not have an `extension_data` field. Rich extension metadata
(audio, VSDB, colorimetry, HDR) is only available through the dynamic pipeline.

## Why separate them

A parser-oriented structure and a consumer-oriented structure serve different purposes.

`ParsedEdid` prioritizes fidelity to the source data.

`DisplayCapabilities` prioritizes:

- ease of use,
- semantic clarity,
- stability across parser improvements.

Trying to use one structure for both usually produces an API that is awkward for everyone.

## Fixed-capacity fields

When a field has a fixed maximum size defined by the standard, it is represented with a
fixed-capacity type rather than a heap-allocated one. This makes the field available in
all build configurations, including bare `no_std` without `alloc`.

The preferred approach for a bounded string is a newtype over a fixed-size byte array with
a `Display` impl:

```rust
pub struct ManufacturerId(pub [u8; 3]);

impl ManufacturerId {
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.0).unwrap_or("???")
    }
}

impl core::fmt::Display for ManufacturerId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}
```

This gives consumers the same ergonomics as a `String` field — `format!("{}", id)`,
`id.as_str()`, `id.to_string()` — without requiring heap allocation.

Fields with a small fixed bound (like `white_points`, which the EDID `0xFB` descriptor
limits to two entries) use `[Option<T>; N]` directly.

Fields that are genuinely variable in length (display name strings, warnings) remain
`#[cfg(any(feature = "alloc", feature = "std"))]` gated in `DisplayCapabilities`. Mode
lists are the exception: `StaticDisplayCapabilities<N>` provides a fixed-capacity
`[Option<VideoMode>; N]` available at all build tiers.

New fields should follow the fixed-capacity pattern where the bound is derivable from
the standard.

## Error and warning model

Errors and warnings are distinct. The listing below shows every error and a selection of
the warnings; the `EdidWarning` API docs list them all.

```rust
pub enum EdidError {
    InvalidLength,
    InvalidHeader,
    ChecksumMismatch,
    /// The version byte is not 1: not EDID 1.x (as libdisplay-info and Linux refuse it).
    UnsupportedVersion { version: u8 },
}

pub enum EdidWarning {
    /// Extension block tag not in the registered set.
    UnknownExtension(u8),
    /// An 18-byte descriptor slot could not be decoded.
    DescriptorParseFailed,
    /// Manufacturer ID bytes outside the valid PNP range (1–26 per 5-bit field).
    /// `DisplayCapabilities::manufacturer` is left as `None`.
    InvalidManufacturerId,
    /// A data block inside an extension block declared a length that extends past the
    /// end of the data block collection. Remaining data blocks are skipped.
    MalformedDataBlock,
    /// A DTD slot was skipped because the slice was shorter than the required 18 bytes.
    DtdSlotTooShort,
    /// A DTD slot was skipped because the pixel clock value would overflow during
    /// refresh rate calculation. Indicates a malformed or corrupted EDID.
    DtdPixelClockOverflow,
    /// A DisplayID extension block carries an unrecognised version byte.
    DisplayIdVersionUnknown(u8),
    /// The extension count in a DisplayID section header does not match the number
    /// of `0x70`-tagged blocks present in the EDID stream.
    DisplayIdExtensionCountMismatch { declared: u8, found: u8 },
    /// The DisplayID section checksum does not make the section sum to zero.
    DisplayIdChecksumMismatch,
    /// `section_byte_count` in the DisplayID section header is too large to fit
    /// within the 128-byte extension block.
    DisplayIdSectionBytesOutOfRange(u8),
    /// A DisplayID Transfer Characteristics block carries a reserved encoding byte
    /// (bits 7:6 = `0b11`). The block is skipped.
    UnknownTransferEncoding(u8),
    /// The byte slice is longer than `(1 + count) × 128`, `count` the larger of byte 126
    /// and the HF-EEODB count, or ends in a partial block. Extra bytes are ignored; fewer
    /// blocks than the smaller count is a hard `EdidError::InvalidLength`.
    SizeMismatch { expected: usize, actual: usize },
    /// Block 1's HF-EEODB declares fewer extension blocks than byte 126; the EDID ends at
    /// the HF-EEODB count.
    HfEeodbBelowDeclared { declared: u8, hf_eeodb: u8 },
    /// Block 1's HF-EEODB declares more blocks than the input holds (it holds byte 126's);
    /// the blocks present are parsed.
    HfEeodbBlocksMissing { hf_eeodb: u8, present: u8 },
    /// An HF-EEODB outside the first data block of block 1 (`None`: in a DisplayID CTA
    /// block); it declares nothing.
    HfEeodbMisplaced { block: Option<u8> },
    /// A timing descriptor with a pixel clock but a zero active area or blanking.
    DtdGeometryInvalid { h_active: u16, h_blank: u16, v_active: u16, v_blank: u16 },
    /// The EDID has a preferred timing, but slot 0 is not a timing.
    PreferredTimingNotInFirstSlot { timing_slot: Option<u8> },
    /// EDID 1.3 without the preferred-timing feature bit.
    PreferredTimingBitClear,
    /// The preferred timing's image size does not have the shape of its pixels.
    PreferredImageSizeShapeMismatch {
        width_mm: u16, height_mm: u16, expected_width_mm: u32, expected_height_mm: u32,
    },
    // … and more: see the `EdidWarning` docs.
}
```

This separation allows callers to decide how strict they want to be without losing useful
diagnostic detail. Warnings from the parser (including `UnknownExtension` and `SizeMismatch`)
are propagated into `DisplayCapabilities::iter_warnings()` alongside handler warnings, so consumers
have a single place to inspect all diagnostics.

### Extensible warnings (`alloc`/`std` builds)

In `alloc`/`std` builds, warnings are type-erased behind a `ParseWarning` alias:

```rust
pub type ParseWarning = Arc<dyn core::error::Error + Send + Sync + 'static>;
```

This means custom extension handlers can push their own error types into the warning list
without wrapping them in `EdidWarning`. The built-in library always emits `EdidWarning`
variants, but a third-party handler that detects a protocol-specific anomaly can emit its
own type directly.

Using `Arc` (rather than `Box`) keeps `ParseWarning`, and so `DisplayCapabilities`,
cloneable.

To inspect a specific variant, use `downcast_ref` on the inner error:

```rust
for w in caps.iter_warnings() {
    if let Some(ew) = w.downcast_ref::<EdidWarning>() {
        // handle known library warning
    }
}
```

The parser's warnings (`ParsedEdidRef`, `ParsedEdid`) and those of
`StaticDisplayCapabilities` are `EdidWarning` values directly, in every build, so no downcast
is needed. Their storage is private and fixed-capacity where there is no allocator:
`parse_edid` stores up to `MAX_PARSE_WARNINGS` (8) without `alloc`, and
`StaticDisplayCapabilities` up to `MAX_STATIC_WARNINGS` (8) in every build. Each counts the
rest in `warnings_dropped()`; the static pipeline's count includes the parser's.

