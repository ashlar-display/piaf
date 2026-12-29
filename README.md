# PIAF

[![CI](https://github.com/ashlar-display/piaf/actions/workflows/ci.yml/badge.svg)](https://github.com/ashlar-display/piaf/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/piaf.svg)](https://crates.io/crates/piaf)
[![docs.rs](https://docs.rs/piaf/badge.svg)](https://docs.rs/piaf)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/ashlar-display/piaf/blob/main/LICENSE)
[![Rust 1.85+](https://img.shields.io/badge/rustc-1.85+-orange.svg)](https://blog.rust-lang.org/2025/02/20/Rust-1.85.0.html)
[![SLSA Level 2](https://slsa.dev/images/gh-badge-level2.svg)](https://slsa.dev)
[![trusted publishing only](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fcrates.io%2Fapi%2Fv1%2Fcrates%2Fpiaf&query=%24.crate.trustpub_only&label=trusted%20publishing%20only)](#verifying-releases)

> **Part of [Ashlar](https://ashlar-display.org)** — a display connection stack in Rust,
> HDMI 2.1 first: from EDID parsing through mode negotiation to FRL link training.
> See [all crates](https://ashlar-display.org/crates.html).

A Rust library for decoding binary capability data into a clean, typed model, specialized for EDID.

PIAF reads raw EDID bytes — from a file, a kernel sysfs node, or a direct I²C read —
and produces a `DisplayCapabilities` value with all the information a display or
HDMI-adjacent application typically needs: identity, input type, supported modes,
color characteristics, HDR metadata, audio capabilities, and more.

Decoding happens in two steps. `parse_edid` validates the raw bytes and returns a
`ParsedEdidRef<'_>` — a zero-copy view that borrows the block structure directly from the
input slice. `capabilities_from_edid` then runs the registered extension handlers over that
structure and produces a `DisplayCapabilities` — the typed, stable model your application
works with. Keeping these steps separate means you can inspect the raw parse result for
debugging, or run multiple handler configurations over the same parsed data without re-parsing.
With `alloc` or `std`, use `parse_edid_owned` to get an owned `ParsedEdid` that can outlive the
input buffer.

Reading the bytes from a sink stays the caller's: piaf does no I/O. `read::EdidReadPlan` holds
what a reader needs to know — which block to read next and at which E-DDC segment and offset,
how many blocks the EDID has (byte 126 and the HF-EEODB, the rule `parse_edid` sizes it by),
which blocks came back with a bad checksum — without `alloc` and without keeping the blocks.
A driver runs it over a bus and hands the blocks it read to `parse_edid`.

```rust
# #[cfg(feature = "std")]
# fn example() -> Result<(), Box<dyn std::error::Error>> {
use piaf::{parse_edid, capabilities_from_edid, ExtensionLibrary, ScreenSize};

let bytes = std::fs::read("/sys/class/drm/card0-HDMI-A-1/edid")?;
let library = ExtensionLibrary::with_standard_handlers();
let parsed = parse_edid(&bytes, &library)?;
let caps = capabilities_from_edid(&parsed, &library);

println!("Display: {}", caps.display_name.as_deref().unwrap_or("unknown"));
if let Some(ScreenSize::Physical { width_cm, height_cm }) = caps.screen_size {
    println!("{}×{} cm", width_cm, height_cm);
}
// Every declaration, a mode the EDID lists twice included; "Modes" below groups them.
for mode in caps.supported_modes() {
    match mode.refresh_rate {
        Some(rate) => println!("  {}×{}@{}", mode.width, mode.height, rate),
        None => println!("  {}×{}", mode.width, mode.height),
    }
}
# Ok(())
# }
```

See [`examples/inspect_displays.rs`](examples/inspect_displays.rs) for a more complete example.

```mermaid
flowchart LR
    bytes["&[u8]"]
    ref["ParsedEdidRef&lt;'_&gt;"]

    bytes -->|"parse_edid"| ref

    ref -->|"capabilities_from_edid\n+ ExtensionLibrary"| dc["DisplayCapabilities\nalloc / std"]
    ref -->|"capabilities_from_edid_static\n+ STANDARD_HANDLERS"| sc["StaticDisplayCapabilities&lt;N&gt;\nall tiers"]
```

## Why PIAF

**Complete extension coverage.** Most EDID libraries decode the base block and stop.
PIAF decodes 20+ CEA-861 data block types — HDR static and dynamic metadata, HDMI 1.x
and HDMI Forum VSDBs, colorimetry, speaker allocation, video timing blocks, and the HDMI
Forum Sink Capability block — all 20 defined DisplayID 1.x block types, and the full
DisplayID 2.x block set including Type VII/VIII/IX timings, dynamic timing range, display
interface features, stereo, tiled topology, ContainerID, vendor-specific, and the CTA
DisplayID block (`0x81`) which embeds CTA-861 data inside a DisplayID section. If the
information is in the EDID, PIAF exposes it as typed fields rather than raw bytes.

**Pluggable handlers.** The extension handler system lets you register your own handler
for any extension block tag — override either built-in handler (CEA-861 or DisplayID),
add support for a proprietary block, or attach typed custom data to `DisplayCapabilities`
for downstream consumers. Base block parsing is pluggable too.

**Honest diagnostics.** PIAF distinguishes between hard parse errors (invalid header,
checksum failure, truncated input) and non-fatal warnings (unknown extension block,
malformed data block, out-of-range manufacturer ID). You decide how strict to be;
nothing is silently discarded.

**`no_std` support.** The library runs on bare metal. The static extension handler
pipeline — `capabilities_from_edid_static` with `STANDARD_HANDLERS` — works at all
build tiers, including bare `no_std` without an allocator. Custom handlers implement
`StaticExtensionHandler` using `static` references instead of `Box` — see
[`no_std` builds](#no_std-builds) below.

**Stable consumer model.** `ParsedEdidRef` and `ParsedEdid` preserve raw bytes;
`DisplayCapabilities` is the typed, stable output. Both implement `EdidSource` and work
directly with the capability pipelines. Parser improvements don't change the consumer-facing API.

## Extension system

`Cea861Handler` covers the common case. Write your own handler to support a proprietary
extension block, augment CEA-861 decoding with application-specific logic, or attach typed
custom data to `DisplayCapabilities` for downstream consumers.

### Dynamic handlers (`std`/`alloc`)

Register via `ExtensionLibrary`. Uses `Box<dyn ExtensionHandler>` internally, so requires
heap allocation:

```rust
# #[cfg(feature = "alloc")] {
use piaf::{
    DisplayCapabilities, ExtensionHandler, ExtensionLibrary, ExtensionMetadata, ParseWarning,
};

#[derive(Debug)]
struct MyHandler;

impl ExtensionHandler for MyHandler {
    fn process(&self, blocks: &[&[u8; 128]], caps: &mut DisplayCapabilities, warnings: &mut Vec<ParseWarning>) {
        // inspect blocks, set fields on caps
    }
}

let mut library = ExtensionLibrary::new();
library.register(ExtensionMetadata {
    tag: 0xAB,
    display_name: String::from("My Extension"),
    handler: Some(Box::new(MyHandler)),
});
# }
```

Typed data can be attached to `DisplayCapabilities` and retrieved by tag:

```rust
# #[cfg(feature = "alloc")] {
# #[derive(Debug, Clone)]
# struct MyCeaData { version: u8 }
# let mut caps = piaf::DisplayCapabilities::default();
# let block = [0u8; 128];
caps.set_extension_data(0xAB, MyCeaData { version: block[1] });

if let Some(data) = caps.get_extension_data::<MyCeaData>(0xAB) {
    println!("version: {}", data.version);
}
# }
```

### Static handlers (no-alloc)

Use `StaticExtensionHandler` when heap allocation is unavailable. Pass a `static` slice
to `capabilities_from_edid_static`:

```rust
# fn example(parsed: piaf::ParsedEdidRef<'_>) {
use piaf::{StaticContext, StaticDisplayCapabilities, StaticExtensionHandler, STANDARD_HANDLERS};

struct MyHandler;

impl StaticExtensionHandler for MyHandler {
    fn tag(&self) -> u8 { 0xAB }
    fn process(&self, blocks: &[&[u8; 128]], ctx: &mut StaticContext<'_>) {
        // push modes via ctx.push_mode(...) and warnings via ctx.push_warning(...)
    }
}

static MY_HANDLER: MyHandler = MyHandler;
static HANDLERS: &[&dyn StaticExtensionHandler] = &[STANDARD_HANDLERS[0], &MY_HANDLER];

let caps: StaticDisplayCapabilities<64> =
    piaf::capabilities_from_edid_static(&parsed, HANDLERS);
# }
```

Static handlers extract modes only — audio, VSDB, colorimetry, and similar rich metadata
require the dynamic pipeline.

## Modes

`supported_modes` holds every declaration, each with the `ModeSource` saying where in the
EDID it sits: a mode the EDID declares as an established timing, a DTD and an SVD is three
entries. piaf merges nothing; which declarations are one mode is the caller's rule.

**Order.** Under the default `ListOrder` the list is in address order: blocks by number,
each in byte order, in both pipelines, however the extension blocks interleave. Any other
order is derived from it with `sort_modes`, stably, or chosen when parsing: the
`_with_options` functions take a `ModeOrder` (`ListOrder`, `EEdidOrder`, `DetailOrder`, a
type of the caller's or a closure) and record its kind in `modes_order`. Both pipelines give
the same list in every order. A static list holds `N` declarations and keeps the first `N`
by its order, so one parsed under another order and full enough to drop some cannot give
address order back: parse with `ListOrder` when both are needed, and sort a copy.

**One entry per mode.** `mode_groups` on either output groups the declarations by a
`ModeMatch`: `ExactTiming` (two declarations with a timing are one mode when every timing
field both carry is equal; one without a timing matches by size, scan and rate to the
hertz) or a closure. Each group's representative is read with an order:

```rust
# #[cfg(feature = "alloc")]
# fn example(bytes: &[u8]) -> Result<(), piaf::EdidError> {
use piaf::{capabilities_from_edid, parse_edid, DetailOrder, ExactTiming, ExtensionLibrary};

let library = ExtensionLibrary::with_standard_handlers();
let caps = capabilities_from_edid(&parse_edid(bytes, &library)?, &library);
for group in &caps.mode_groups(&ExactTiming) {
    // A DTD first, then a declaration with a timing, then one with a source: piaf 0.9's
    // ranking (0.9 grouped by its own rule, so its list can differ).
    let mode = group.representative(&DetailOrder);
    println!("{}×{}, declared {} times", mode.width, mode.height, group.len());
}
# Ok(())
# }
```

## Decode options

Where EDID data allows more than one reading, piaf takes the one EDIDs follow in practice
and warns. `DecodeOptions` lets the caller settle the reading instead; both pipelines take
them, through `capabilities_from_edid_with_options` and
`capabilities_from_edid_static_with_options`, and apply them to every block of the EDID.

The first option is the reading of a Detailed Timing Descriptor's borders. EDID 1.3 counts
them in the blanking, EDID 1.4 does not, which changes the refresh rate and `h_blank` of a
DTD with borders. By default piaf reads 1.3 and emits `DtdBordersAmbiguous`;
`DtdBorderPolicy::Fixed` applies the given reading, records it in
`VideoMode::dtd_border_reading` and drops the warning:

```rust
# #[cfg(feature = "alloc")]
# fn example(bytes: &[u8]) -> Result<(), piaf::EdidError> {
use piaf::{
    capabilities_from_edid_with_options, parse_edid, DecodeOptions, DtdBorderPolicy,
    DtdBorderReading, ExtensionLibrary, ListOrder,
};

let library = ExtensionLibrary::with_standard_handlers();
let parsed = parse_edid(&bytes, &library)?;
let options = DecodeOptions::new()
    .with_dtd_border_policy(DtdBorderPolicy::Fixed(DtdBorderReading::Edid14));
let caps = capabilities_from_edid_with_options(&parsed, &library, options, &ListOrder);
# Ok(())
# }
```

EDIDs in practice use the 1.3 reading whatever version they declare, so the declared
version is not evidence of it. To follow it anyway, read it from the base block and set
`Fixed`; the `DtdBorderPolicy` documentation shows how.

## Features

| Feature | Default | Description                                              |
|---------|---------|----------------------------------------------------------|
| `std`   | yes     | Enables `std`-backed types and the full extension system |
| `alloc` | no      | Enables dynamic allocation without `std`                 |
| `serde` | no      | Derives `Serialize`/`Deserialize` on public types        |

All output types (`DisplayCapabilities`, `VideoMode`, `ManufacturerId`, etc.) are defined in
the [`display-types`](https://crates.io/crates/display-types) crate and re-exported from
`piaf`. Importing from `piaf::*` is sufficient; adding `display-types` as a direct dependency
is only needed if you want to use the types in an API shared between piaf and other crates.

## `no_std` builds

Bare `no_std` (neither `std` nor `alloc`) is supported. The dynamic extension handler
pipeline (`ExtensionLibrary`, `capabilities_from_edid`) requires `alloc` or `std`.
The static pipeline (`capabilities_from_edid_static`) is available unconditionally.

In bare `no_std`, `parse_edid` returns a `ParsedEdidRef<'_>` that borrows extension blocks
directly from the input slice — no allocator needed. Both base-block fields and extension-block
modes are available through `capabilities_from_edid_static` at all build tiers.

`parse_edid_owned` and `ParsedEdid`, the owned form that copies the blocks, need `alloc` or
`std`; in bare `no_std`, keep the input buffer and use the `ParsedEdidRef` from `parse_edid`.
The parse warnings are available in every build through `warnings()` / `iter_warnings()`;
without `alloc`, `parse_edid` stores up to `MAX_PARSE_WARNINGS` (8) and `warnings_dropped()`
counts the rest.

### Fields in `DisplayCapabilities` available in all build configurations

| Field                               | Type                                                        |
|-------------------------------------|-------------------------------------------------------------|
| `manufacturer`                      | `Option<ManufacturerId>`                                    |
| `manufacture_date`                  | `Option<ManufactureDate>`                                   |
| `edid_version`                      | `Option<EdidVersion>`                                       |
| `product_code`                      | `Option<u16>`                                               |
| `serial_number`                     | `Option<u32>`                                               |
| `serial_number_string`              | `Option<MonitorString>`                                     |
| `display_name`                      | `Option<MonitorString>`                                     |
| `unspecified_text`                  | `[Option<MonitorString>; 4]`                                |
| `white_points`                      | `[Option<WhitePoint>; 2]`                                   |
| `digital`                           | `bool`                                                      |
| `color_bit_depth`                   | `Option<ColorBitDepth>`                                     |
| `base_color_bit_depth`              | `Option<ColorBitDepth>`                                     |
| `video_interface`                   | `Option<VideoInterface>`                                    |
| `analog_sync_level`                 | `Option<AnalogSyncLevel>`                                   |
| `chromaticity`                      | `Chromaticity`                                              |
| `gamma`                             | `Option<DisplayGamma>`                                      |
| `display_features`                  | `Option<DisplayFeatureFlags>`                               |
| `digital_color_encoding`            | `Option<DigitalColorEncoding>`                              |
| `analog_color_type`                 | `Option<AnalogColorType>`                                   |
| `screen_size`                       | `Option<ScreenSize>`                                        |
| `preferred_image_size_mm`           | `Option<(u16, u16)>`                                        |
| `preferred_timing`                  | `Option<VideoMode>`                                         |
| `min_v_rate` / `max_v_rate`         | `Option<u16>`                                               |
| `min_h_rate_khz` / `max_h_rate_khz` | `Option<u16>`                                               |
| `max_pixel_clock_mhz`               | `Option<u16>`                                               |
| `timing_formula`                    | `Option<TimingFormula>`                                     |
| `color_management`                  | `Option<ColorManagementData>`                               |

Without `alloc` or `std`, `DisplayCapabilities` holds none of these:

| Part           | Without `alloc`                                                          |
|----------------|--------------------------------------------------------------------------|
| modes          | `supported_modes()` is empty; `preferred_timing` holds the preferred one |
| warnings       | counted by `warnings_dropped()`; kept if display-types has `alloc`       |
| extension data | not there: `Arc<dyn ExtensionData>` needs `alloc`                        |

**For supported modes and warnings without heap allocation**, use
`capabilities_from_edid_static` instead. It returns `StaticDisplayCapabilities<N>`, which holds
all the scalar fields above plus a fixed-capacity `[Option<VideoMode>; N]` array accessible via
`iter_modes()` (declarations that do not fit counted by `modes_dropped()`, which are dropped
following the order, as "Modes" says), and up to `MAX_STATIC_WARNINGS` (8) `EdidWarning`s
through `warnings()` / `iter_warnings()`, with `warnings_dropped()` counting any that did not
fit.

Fixed-length string fields (`MonitorString`, `ManufacturerId`) use fixed-size byte
array newtypes with `Display` and `Deref<Target = str>` impls, so they behave like
strings in all build configurations without requiring heap allocation.

## Base block decoding

Fields decoded by `BaseBlockHandler`:

| Field                       | Source                               | Notes                                                                                                |
|-----------------------------|--------------------------------------|------------------------------------------------------------------------------------------------------|
| Manufacturer ID             | bytes `0x08`–`0x09`                  | Three-character PNP code; `InvalidManufacturerId` warning if out of range                            |
| Product code                | bytes `0x0A`–`0x0B`                  | 16-bit little-endian                                                                                 |
| Serial number               | bytes `0x0C`–`0x0F`                  | 32-bit little-endian                                                                                 |
| Manufacture date            | bytes `0x10`–`0x11`                  | Week + year, model year, or unspecified                                                              |
| EDID version                | bytes `0x12`–`0x13`                  | Version and revision                                                                                 |
| Input type                  | byte `0x14`                          | Digital/analog flag; interface type, color bit depth (digital); sync level (analog)                  |
| Screen size                 | bytes `0x15`–`0x16`                  | Physical dimensions in cm, or landscape/portrait aspect ratio                                        |
| Chromaticity                | bytes `0x19`–`0x22`                  | 10-bit CIE xy coordinates for R, G, B, and white point                                               |
| Display gamma               | byte `0x17`                          | Encoded as `(value + 100) / 100`; absent if byte is `0xFF`                                           |
| Display features            | byte `0x18`                          | DPMS states, preferred timing mode, sRGB default, continuous timings                                 |
| Color encoding              | byte `0x18` bits 4–3                 | RGB/YCbCr variants for EDID 1.4+ digital; analog color type otherwise                                |
| Established timings I/II    | bytes `0x23`–`0x25`                  | Bitmap of 17 legacy modes decoded as `VideoMode` entries                                             |
| Established timings III     | descriptor `0xF7`                    | Extended bitmap of 44 additional VESA modes                                                          |
| Standard timings            | bytes `0x26`–`0x35`                  | Up to 8 codes as `VideoMode` entries; a DMT code with its DMT timing                                 |
| Detailed timing descriptors | slots `0x36`, `0x48`, `0x5A`, `0x6C` | Full DTD parameters decoded as `VideoMode`; the first is `preferred_timing`, with its image size in `preferred_image_size_mm` (EDID 1.4+, or 1.3 and earlier with the preferred-timing bit) |
| Monitor name                | descriptor `0xFC`                    | Display name string                                                                                  |
| Serial number string        | descriptor `0xFF`                    | Serial number as text                                                                                |
| Unspecified text            | descriptor `0xFE`                    | Manufacturer-defined ASCII string                                                                    |
| Display range limits        | descriptor `0xFD`                    | Min/max H and V rates, max pixel clock, GTF/CVT timing formula                                       |
| Additional white points     | descriptor `0xFB`                    | Up to two additional white point entries with optional gamma                                         |
| Color management data       | descriptor `0xF9`                    | DCM polynomial coefficients for R, G, and B channels                                                 |

## CEA-861 coverage

Data blocks decoded by `Cea861Handler`:

| Tag               | Block                                         | Notes                                                                    |
|-------------------|-----------------------------------------------|--------------------------------------------------------------------------|
| `0x01`            | Audio Data Block                              | Short Audio Descriptors (SADs)                                           |
| `0x02`            | Video Data Block                              | One SVD per byte: VICs 1–127 and 193–253, native VICs 1–64 (129–192)     |
| `0x03`            | Vendor-Specific Data Block                    | HDMI 1.x VSDB (OUI `0x000C03`); HDMI Forum VSDB (OUI `0xC45DD8`)         |
| `0x04`            | Speaker Allocation Data Block                 | Three-byte channel presence bitmask                                      |
| `0x05`            | VESA Display Transfer Characteristic          | 8/10/12-bit packed luminance points                                      |
| `0x07` ext `0x00` | Video Capability Data Block                   | Quantization range and overscan flags                                    |
| `0x07` ext `0x01` | Vendor-Specific Video Data Block              | IEEE OUI + opaque vendor payload (e.g. Dolby Vision)                     |
| `0x07` ext `0x02` | VESA Display Device Data Block                | Interface type, clock range, native resolution, audio, color depth       |
| `0x07` ext `0x03` | VESA Video Timing Block Extension             | DTBs, CVT, and Standard Timing entries as `VideoMode`                    |
| `0x07` ext `0x05` | Colorimetry Data Block                        | xvYCC, sYCC, opRGB, BT.2020 variants                                     |
| `0x07` ext `0x06` | HDR Static Metadata Data Block                | EOTFs and luminance levels                                               |
| `0x07` ext `0x07` | HDR Dynamic Metadata Data Block               | HDR10+, Dolby Vision application types                                   |
| `0x07` ext `0x0D` | Video Format Preference Data Block            | Short Video References (SVRs)                                            |
| `0x07` ext `0x0E` | YCbCr 4:2:0 Video Data Block                  | 4:2:0-only VICs                                                          |
| `0x07` ext `0x0F` | YCbCr 4:2:0 Capability Map                    | Per-VIC 4:2:0 capability bitmap                                          |
| `0x07` ext `0x12` | HDMI Audio Data Block                         | Multi-stream audio flag and embedded SADs                                |
| `0x07` ext `0x13` | Room Configuration Data Block                 | Speaker count and location availability                                  |
| `0x07` ext `0x14` | Speaker Location Data Block                   | Per-channel assignment and distance                                      |
| `0x07` ext `0x11` | Vendor-Specific Audio Data Block              | IEEE OUI + opaque vendor payload                                         |
| `0x07` ext `0x22` | DisplayID Type VII Video Timing Data Block    | Single 20-byte DisplayID timing descriptor decoded to `VideoMode`        |
| `0x07` ext `0x23` | DisplayID Type VIII Video Timing Data Block   | VESA DMT ID codes decoded via built-in 0x01–0x58 lookup table            |
| `0x07` ext `0x2A` | DisplayID Type X Video Timing Data Block      | CVT formula-based timings; 6/7/8-byte descriptors; refresh up to 1024 Hz |
| `0x07` ext `0x78` | HDMI Forum EDID Extension Override Data Block | 1-byte extension count override for HDMI 2.1 sinks                       |
| `0x07` ext `0x79` | HDMI Forum Sink Capability Data Block         | FRL rate, SCDC, Deep Color 4:2:0, ALLM, VRR range, DSC capabilities      |
| `0x07` ext `0x20` | InfoFrame Data Block                          | Short InfoFrame Descriptors with OUI for VSI                             |

## DisplayID 1.x coverage

Data blocks decoded by `DisplayIdHandler` (extension tag `0x70`):

| Tag    | Block                        | Output                                                                                                                                                                                                                                                                                    |
|--------|------------------------------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `0x00` | Product Identification       | `manufacturer`, `product_code`, `display_name`, `serial_number_string`, `manufacture_date` on `DisplayCapabilities`                                                                                                                                                                       |
| `0x01` | Display Parameters           | `image_size` (0.1 mm) on `DisplayIdCapabilities`; `native_pixels` on `DisplayCapabilities`                                                                                                                                                                                                |
| `0x02` | Color Characteristics        | `chromaticity` on `DisplayCapabilities`                                                                                                                                                                                                                                                   |
| `0x03` | Type I Detailed Timings      | `supported_modes` (20-byte descriptors)                                                                                                                                                                                                                                                   |
| `0x04` | Type II Detailed Timings     | `supported_modes` (10-byte descriptors)                                                                                                                                                                                                                                                   |
| `0x05` | Type III Short Timings       | `supported_modes` (3-byte short descriptors)                                                                                                                                                                                                                                              |
| `0x06` | Type IV DMT/VIC Codes        | `supported_modes` via DMT ID and VIC code lookup                                                                                                                                                                                                                                          |
| `0x07` | VESA Video Timing Bitmap     | `supported_modes` via DMT ID presence bitmap (IDs 0x01–0x50)                                                                                                                                                                                                                              |
| `0x08` | CTA-861 Video Timing Bitmap  | `supported_modes` via VIC presence bitmap (VICs 1–64)                                                                                                                                                                                                                                     |
| `0x09` | Video Timing Range Limits    | `min_v_rate`, `max_v_rate`, `min_h_rate_khz`, `max_h_rate_khz`, `max_pixel_clock_mhz`                                                                                                                                                                                                     |
| `0x0A` | Product Serial Number        | `serial_number_string` on `DisplayCapabilities`                                                                                                                                                                                                                                           |
| `0x0B` | General Purpose ASCII String | collected as additional `unspecified_text` entries                                                                                                                                                                                                                                        |
| `0x0C` | Display Device Data          | `display_technology`, `operating_mode`, `backlight_type`, `native_pixels`, `physical_orientation`, `rotation_capability`, `zero_pixel_location`, `scan_direction`, `subpixel_layout`, `pixel_pitch_hundredths_mm`, `pixel_response_time_ms`, `data_enable_used`, `panel_aspect_ratio_100` |
| `0x0D` | Interface Power Sequencing   | `power_sequencing` (T1–T6 delays, DisplayID 1.3 §4.10)                                                                                                                                                                                                                                           |
| `0x0E` | Transfer Characteristics     | `transfer_characteristic` (8/10/12-bit luminance curve, single or per-channel)                                                                                                                                                                                                            |
| `0x0F` | Display Interface Data       | `display_id_interface` (type, links, colour depths, content protection, spread spectrum)                                                                                                                                                                                                               |
| `0x10` | Stereo Display Interface     | `stereo_interfaces` on `DisplayIdCapabilities` (method, parameters, timing codes; every block)                                                                                                                                                                                            |
| `0x11` | Type V Short Timings         | `supported_modes` (7-byte short descriptors)                                                                                                                                                                                                                                              |
| `0x12` | Tiled Display Topology       | `tiled_topology` (grid dimensions, tile location, optional bezel sizes)                                                                                                                                                                                                                   |
| `0x13` | Type VI Detailed Timings     | `supported_modes` (14-byte descriptors)                                                                                                                                                                                                                                                   |

All fields populated from DisplayID blocks land on `DisplayCapabilities` directly where they
overlap with EDID base block fields, or in the `DisplayIdCapabilities` struct retrievable via
`caps.get_extension_data::<DisplayIdCapabilities>(0x70)`.

## DisplayID 2.x coverage

DisplayID 2.x sections (version byte `0x20`) use a disjoint tag space at `0x20`–`0x29`,
`0x7E`, and `0x81`. Decoded by the same `DisplayIdHandler`:

| Tag    | Block                              | Output                                                                                                                         |
|--------|------------------------------------|--------------------------------------------------------------------------------------------------------------------------------|
| `0x20` | Product Identification             | `manufacturer_oui` (on `DisplayIdCapabilities`); `product_code`, `serial_number`, `manufacture_date`, `display_name` on `DisplayCapabilities` |
| `0x21` | Display Parameters                 | `display_params_v2` (chromaticity, luminance, gamma, display technology, scan orientation, audio routing), `image_size` (0.1 or 1 mm) on `DisplayIdCapabilities`; `native_pixels`, `color_bit_depth` mirrored on `DisplayCapabilities` |
| `0x22` | Type VII Detailed Timing           | `supported_modes` (20-byte descriptors with 24-bit pixel clock)                                                                |
| `0x23` | Type VIII Enumerated Timing Code   | `supported_modes` via DMT/VIC/HDMI VIC lookup                                                                                  |
| `0x24` | Type IX Formula-Based Timing       | `supported_modes` with `cvt_algorithm` (CVT-RB1/RB2/RB3, RB-with-CVT-RB1/RB2) and `y420` flag from byte 0; **CVT-RB v1, v2, and v3** fully expanded to `pixel_clock_khz` + blanking via `display_types::compute_type_ix_timing` (RB-with-CVT-RB1/RB2 variants pending) |
| `0x25` | Dynamic Video Timing Range Limits  | `dynamic_timing_range` (kHz precision pixel clock, VRR flag); `max_pixel_clock_mhz`, `min_v_rate`, `max_v_rate` mirrored        |
| `0x26` | Display Interface Features         | `interface_features` (per-encoding color depth bitmasks, audio flags, color space + EOTF)                                       |
| `0x27` | Stereo Display Interface           | `stereo_interfaces` on `DisplayIdCapabilities` (with the 1.x `0x10` blocks)                                                       |
| `0x28` | Tiled Display Topology             | `tiled_topology` (same wire format as 1.x `0x12`)                                                                              |
| `0x29` | ContainerID                        | `container_id` (raw 16-byte UUID)                                                                                              |
| `0x7E` | Vendor-Specific                    | `vendor_specific` (OUI + opaque payload, multiple records per section)                                                          |
| `0x81` | CTA DisplayID                      | merged into `Cea861Capabilities` at extension tag `0x02` (VICs, audio, HDR, colorimetry, etc.); modes in `supported_modes`     |

The 2.x Product Identification Block uses an IEEE OUI rather than a PNP ID; the OUI is
exposed as `did.manufacturer_oui` and `caps.manufacturer` is left untouched.

The `0x81` CTA DisplayID Block wraps a CTA-861 data block collection. Its decoded
contents merge into the same `Cea861Capabilities` instance the CEA-861 (`0x02`)
extension writes to, regardless of which extension is processed first — see
[`doc/displayid-2x.md`](doc/displayid-2x.md) for the merge semantics.

## Stack position

```mermaid
flowchart LR
    source["EDID bytes\n(a DDC read: hdmi-hal-i2c-dev, a driver, a file)"]
    piaf["piaf"]
    dt["display-types"]
    negotiation["negotiation (concordance)\nthrough the integration layer"]

    source --> piaf
    dt -->|"the types it fills"| piaf
    piaf -->|"DisplayCapabilities"| negotiation
```

piaf depends on [display-types](https://github.com/ashlar-display/display-types) and
re-exports its types. It reads no bytes itself: a backend such as
[hdmi-hal-i2c-dev](https://github.com/ashlar-display/hdmi-hal-i2c-dev) or a driver reads
the EDID, following piaf's read plan. Negotiation does not depend on piaf; it takes
display-types' `DisplayCapabilities`, so any parser that fills it can stand in for piaf.

## Out of scope

- **Reading the EDID** — piaf does no I/O; `read::EdidReadPlan` tells the caller what to
  read, and the caller reads it over DDC, from sysfs or from a file.
- **Choosing a mode** — piaf reports what the display declares; ranking and checking modes
  against source and cable limits belongs to negotiation.
- **Packets and signaling** — InfoFrames, SCDC and the PHY are other crates' concern.
- **Vendor behaviour beyond safe parsing** — vendor-specific blocks are decoded as the
  standards define them, or kept as raw payloads.

## Documentation

Extended documentation lives under [`doc/`](doc/).

**Understanding the library**

- [`doc/architecture.md`](doc/architecture.md) — scope, pipeline structure, layers, and design principles
- [`doc/model.md`](doc/model.md) — data types, field conventions, and the error/warning model

**Using the extension system**

- [`doc/extensibility.md`](doc/extensibility.md) — registering handlers, storing custom data, and emitting warnings
- [`doc/static-pipeline.md`](doc/static-pipeline.md) — static (no-alloc) pipeline API reference and custom handler examples
- [`doc/displayid-handler.md`](doc/displayid-handler.md) — DisplayID handler field mapping and 1.x timing block details
- [`doc/displayid-2x.md`](doc/displayid-2x.md) — DisplayID 2.x block-by-block field mapping, the `0x81` merge semantics, and warning variants

**Wire format reference**

- [`doc/cea861-vsdb.md`](doc/cea861-vsdb.md) — VSDB wire formats (HDMI 1.x and HDMI Forum)
- [`doc/cea861-extended-tags.md`](doc/cea861-extended-tags.md) — extended tag block wire formats
- [`doc/displayid-block-tags.md`](doc/displayid-block-tags.md) — DisplayID 1.x block tag assignments and wire formats
- [`doc/displayid-explained.md`](doc/displayid-explained.md) — DisplayID standard overview

**Contributing**

- [`doc/setup.md`](doc/setup.md) — build, test, and fuzzing setup
- [`doc/testing.md`](doc/testing.md) — testing strategy, fixture corpus, and CI
- [`doc/roadmap.md`](doc/roadmap.md) — planned features and future work
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — how to contribute, and how releases reach the crates
  that depend on piaf

## Verifying releases

Releases are built on GitHub Actions and attested with
[SLSA Build Level 2](https://slsa.dev) provenance (from 0.4.2). To verify a release
`.crate` against its signed provenance, install the
[GitHub CLI](https://cli.github.com/) and run:

```sh
gh attestation verify piaf-X.Y.Z.crate --repo ashlar-display/piaf
```

The release from before the repository moved to the `ashlar-display` organization (0.4.2)
was attested under its previous owner, and verifies against it:

```sh
gh attestation verify piaf-0.4.2.crate --owner DracoWhitefire \
  --signer-repo DracoWhitefire/piaf
```

The attested `.crate` is attached to each
[GitHub release](https://github.com/ashlar-display/piaf/releases).

Those releases are also uploaded through crates.io
[trusted publishing](https://rust-lang.github.io/rfcs/3691-trusted-publishing-cratesio.html): the publish
workflow obtains a short-lived token via OpenID Connect instead of using a stored
API token. crates.io can also reject uploads made with an API token for this crate;
the badge above shows whether that setting is on. Each version's publishing details,
including the workflow run and commit, are available from the crates.io API:

```sh
curl -A "your-tool (contact)" https://crates.io/api/v1/crates/piaf/X.Y.Z
# see .version.trustpub_data
```

Versions up to 0.4.1 were uploaded with an API token (0.1.0 and 0.4.1 by hand, 0.2.0 to
0.4.0 from CI); none of them carries provenance or has a GitHub release.

## License

Licensed under the [Mozilla Public License 2.0](https://github.com/ashlar-display/piaf/blob/main/LICENSE).
