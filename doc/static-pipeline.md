# Static Extension Handler Pipeline

The static pipeline is a zero-allocation alternative to the dynamic `capabilities_from_edid`
pipeline. It produces `StaticDisplayCapabilities` — a fixed-capacity output type — and works
at all build tiers, including bare `no_std` without an allocator.

## Motivation

The dynamic pipeline relies on `Vec<Box<dyn ExtensionHandler>>` for handler registration and
`Vec<VideoMode>` for output. Neither is available in bare `no_std` builds. Firmware targets with
an RTOS allocator (the `alloc` feature tier) can allocate, but still cannot register handlers
without `Box`.

The static pipeline solves both problems at once.

## Usage

```rust
let parsed = piaf::parse_edid(&bytes, piaf::STANDARD_HANDLERS)?;
let caps: piaf::StaticDisplayCapabilities<64> =
    piaf::capabilities_from_edid_static(&parsed, piaf::STANDARD_HANDLERS);

for mode in caps.iter_modes() {
    // ...
}
```

`STANDARD_HANDLERS` is a `&[&dyn StaticExtensionHandler]` covering CEA-861 and DisplayID. It also implements
`KnownExtensions`, so it can be passed directly to `parse_edid` — no separate
`ExtensionTagRegistry` needed.

## Public API

### `capabilities_from_edid_static`

```rust
pub fn capabilities_from_edid_static<const N: usize, T: EdidSource>(
    parsed: &T,
    handlers: &[&dyn StaticExtensionHandler],
) -> StaticDisplayCapabilities<N>
```

Available unconditionally. Decodes the base block through the same logic as
`capabilities_from_edid`, then dispatches each extension block to the first handler whose
`tag()` matches. In bare `no_std` builds, pass the `ParsedEdidRef` from `parse_edid`: it
borrows the extension blocks, so they are processed at every tier.

The result's warnings are the parser's first, then the base block's, then the handlers'.
`warnings_dropped()` includes the warnings the parser could not store.

`capabilities_from_edid_static` is a **replacement** for `capabilities_from_edid`, not a
complement. Calling both on the same EDID will process extension blocks twice.

### `capabilities_from_edid_static_with_options`

```rust
pub fn capabilities_from_edid_static_with_options<
    const N: usize,
    T: EdidSource,
    O: ModeOrder + ?Sized,
>(
    parsed: &T,
    handlers: &[&dyn StaticExtensionHandler],
    options: DecodeOptions,
    order: &O,
) -> StaticDisplayCapabilities<N>
```

`capabilities_from_edid_static` with the caller's `DecodeOptions` and `ModeOrder`, which it
calls with the defaults and `ListOrder`. The options apply to the base block and reach every
handler through `StaticContext::options()`, so one setting covers the whole EDID.

The modes are kept in `order`, and in address order where it ranks them the same: each mode
is stored where it ranks as it arrives, so the list is in that order however the handlers
run and the extension tags interleave. `ListOrder` gives address order; `EEdidOrder` E-EDID's
categories, address order inside each; a caller's type or a closure its own order.
`modes_order()` records which. When more than `N` are declared, the first `N` by the order are
kept and the rest counted in `modes_dropped()`: a full list makes room by dropping the entry
that ranks last. So the order decides which declarations a small `N` keeps (under
`ListOrder`, the extension blocks' last), and a list kept in another order cannot give back
the address order of every declaration: parse with `ListOrder` and derive the other order with
`sort_modes` when both are needed. An order that is not a consistent total order gives a
deterministic but unspecified list, never a panic.

### `StaticDisplayCapabilities<const MAX_MODES: usize>`

Contains all scalar fields from `DisplayCapabilities` (manufacturer, timings, chromaticity,
etc.) plus a fixed-capacity array for modes and private, fixed-capacity warning storage:

```rust
pub supported_modes: [Option<VideoMode>; MAX_MODES],
pub num_modes: usize,
```

Accessors:

```rust
pub fn iter_modes(&self) -> impl Iterator<Item = &VideoMode> + Clone
pub fn warnings(&self) -> &[EdidWarning]
pub fn iter_warnings(&self) -> impl Iterator<Item = &EdidWarning>
pub fn warnings_dropped(&self) -> u16
pub fn modes_dropped(&self) -> u16
pub fn modes_order(&self) -> OrderKind
pub fn mode_groups<M: ModeMatch + ?Sized>(&self, rule: &M)
    -> ModeGroups<impl Iterator<Item = &VideoMode> + Clone, [GroupSlot; MAX_MODES]>
```

`mode_groups` groups the stored declarations into modes by the caller's rule
(`ExactTiming`, or a closure), with display-types' `group_modes`, as
`DisplayCapabilities::mode_groups` does with `alloc`; each group's representative is read
with an order (`group.representative(&DetailOrder)`). Its storage is `MAX_MODES` slots of 2
bytes inside the returned value, so every stored mode is grouped; the declarations
`modes_dropped()` counts are in no group.

Declarations beyond capacity are not stored but counted in `modes_dropped()` (saturating at
`u16::MAX`), each on its own, a repeat of a mode included. 64 is a reasonable default for
`MAX_MODES`: in a corpus of 166 real EDIDs, a display declares 30 modes at the median, 47 at
the 90th percentile and 58 at most, counting every declaration. Up to `MAX_STATIC_WARNINGS`
(8) warnings are stored; `warnings_dropped()` counts the ones that did not fit (saturating
at `u16::MAX`). The warning API is the same in every build.

**Adding modes after the parse.** The list stays in the order `modes_order()` names:

```rust
pub fn insert_mode<O: ModeOrder + ?Sized>(&mut self, mode: VideoMode, order: &O)
    -> Result<(), OrderMismatch>
pub fn sink<'a, O: ModeOrder + ?Sized>(&'a mut self, order: &'a O)
    -> Result<OrderedSink<'a, MAX_MODES, O>, OrderMismatch>
pub fn set_modes<I: IntoIterator<Item = VideoMode>>(&mut self, modes: I, kind: OrderKind)
pub fn push_warning(&mut self, w: EdidWarning)
```

`insert_mode` stores a mode where `order` ranks it, as the pipeline stores each declaration
(a full list drops the entry that ranks last and counts it). `order` must be the list's
order: one of another kind (`order.kind()` is not `modes_order()`) is refused with
`OrderMismatch { kept, given }` and the list is unchanged; an empty list takes the kind of
the order it is first given. Two orders of one kind cannot be told apart, so two unnamed
closures (both `OrderKind::Custom(None)`) pass whatever they rank by; an order that names
itself (`PolicyName`) is checked by its name. `sink` checks the order the same way once and
returns an `OrderedSink`, a `ModeSink` for a `StaticContext` that drives a handler by hand.
`set_modes` is the path for a list the caller orders itself (a fixed panel's modes, a test
fixture): it replaces the list with the modes in the order given, records `kind` as the
caller states it (`OrderKind::Custom(Some(name))` for an order of its own), and counts in
`modes_dropped()` the modes of that list that do not fit. `supported_modes` and `num_modes`
are public fields; writing them directly bypasses the check, and the list is then the
caller's to keep in the order `modes_order()` names.

### `StaticExtensionHandler`

The no-alloc counterpart to `ExtensionHandler`. Object-safe; `&dyn StaticExtensionHandler`
works in a static slice.

```rust
pub trait StaticExtensionHandler: Sync {
    fn tag(&self) -> u8;
    fn process(&self, blocks: &[&[u8; 128]], ctx: &mut StaticContext<'_>);
}
```

`tag()` makes each handler self-describing. A `&[&dyn StaticExtensionHandler]` slice implements
`KnownExtensions` via the same method, so the same slice serves both as a handler list and
an extension tag filter for `parse_edid`.

### `StaticContext`

The output context passed to `StaticExtensionHandler::process`. Handlers write decoded data
through its methods rather than directly to a sink trait object, and read the caller's
`DecodeOptions` and each block's EDID block number from it. This allows new output channels to be added as `Option` fields in the
future without changing the handler trait signature.

```rust
pub struct StaticContext<'a> { /* private */ }

impl<'a> StaticContext<'a> {
    pub fn new(modes: &'a mut dyn ModeSink) -> Self; // default options; caps.sink(&order)?
    pub fn with_options(self, options: DecodeOptions) -> Self;
    pub fn with_block_numbers(self, block_numbers: &'a [u8]) -> Self;
    pub fn options(&self) -> &DecodeOptions;
    pub fn block_number(&self, i: usize) -> Option<u8>; // of blocks[i]
    pub fn push_mode(&mut self, mode: VideoMode);
    pub fn push_warning(&mut self, w: EdidWarning);
}
```

A handler that decodes data the options apply to (such as Detailed Timing Descriptors)
applies them. `block_number(i)` is the EDID block number of `blocks[i]` (0 for the base block,
`n` for the `n`th block after it); the pipeline sets them, and a context built with `new`
alone has none.

### `ModeSink`

Internal trait abstracting mode and warning writes. Implemented by `DisplayCapabilities` (alloc),
`OrderedSink` (`StaticDisplayCapabilities<N>` in an order, every build), and `StaticContext`
(which forwards to whatever sink it wraps). Exposed publicly for custom handler
implementations that need to share logic across build tiers.

```rust
pub trait ModeSink {
    fn push_mode(&mut self, mode: VideoMode);
    fn push_displayid_preferred(&mut self, source: ModeSource);
    fn push_warning(&mut self, w: EdidWarning);
}
```

`push_displayid_preferred` records the source of a DisplayID timing whose preferred bit is
set. `StaticDisplayCapabilities` keeps them in its public `displayid_preferred` field, a
display-types `SourceList` of capacity 8 in every build, in address order, with those that do
not fit counted in `displayid_preferred.dropped()`; `DisplayCapabilities` keeps the same
list. A source is recorded whether or not its timing is in the mode list.

`StaticDisplayCapabilities` keeps every declaration, as `DisplayCapabilities` does (the
architecture document's "Every declaration"): its `OrderedSink` stores each where the order
ranks it, and a declaration that does not fit in the `N` slots is counted in
`modes_dropped()`. The output is not a `ModeSink` itself, so every mode it stores goes in by
an order.

### Pre-built statics

```rust
pub static CEA861_HANDLER: &dyn StaticExtensionHandler = &Cea861Handler;
pub static DISPLAYID_HANDLER: &dyn StaticExtensionHandler = &DisplayIdHandler;
pub static STANDARD_HANDLERS: &[&dyn StaticExtensionHandler] = &[&Cea861Handler, &DisplayIdHandler];
```

These are `static`, not `const` — fat pointer coercions to trait objects are not const-stable
in current Rust.

## Custom handlers

Implement `StaticExtensionHandler` for a unit struct, then pass it alongside the pre-built
handlers:

```rust
struct MyHandler;

impl piaf::StaticExtensionHandler for MyHandler {
    fn tag(&self) -> u8 { 0xAB }
    fn process(&self, blocks: &[&[u8; 128]], ctx: &mut piaf::StaticContext<'_>) {
        // blocks contains all extension blocks with this handler's tag, in stream order.
        // Push modes via ctx.push_mode(...) and warnings via ctx.push_warning(...).
    }
}

static MY_HANDLER: MyHandler = MyHandler;
static HANDLERS: &[&dyn piaf::StaticExtensionHandler] = &[
    piaf::CEA861_HANDLER,
    &MY_HANDLER,
];
```

## What the static pipeline extracts from CEA-861

The static CEA-861 path (`Cea861Handler` via `StaticExtensionHandler::process`) extracts
**modes only**:

- Short Video Descriptors (SVDs) from the Video Data Block, including extended VICs (128–255)
- Y420 Video Data Block VIC lookups
- DTDs from the CEA extension block's detailed timing section
- Mode-producing extended blocks: VTB-EXT, T7VTDB, T8VTDB, T10VTDB, in `alloc` and `std`
  builds. Bare `no_std` decodes none of their timings; it records a T7VTDB's preferred bit
  in `displayid_preferred` (under `t7vtdb_bit_7 = Preferred`), as the other builds do.

It does not extract audio descriptors, VSDB/HF-VSDB fields, colorimetry, HDR metadata, or
speaker allocation — those require the alloc pipeline and are available through
`Cea861Capabilities` via `capabilities_from_edid`.

## Limitations and sizing notes

**Stack size.** Each mode slot takes 64 bytes, and the other fields about 616 bytes on a
32-bit target (696 on a 64-bit one), the base block's timing bit sets (`timing_bits`) 104 of
them. At `MAX_MODES = 64`, `StaticDisplayCapabilities` is about 4.6 KB on the stack: 4,712
bytes on `thumbv7em-none-eabi`, 4,792 on x86-64.
On Cortex-M0 targets with small stacks, place the result in a `static mut` if stack pressure is
a concern.

**`preferred_timing` and `preferred_image_size_mm`.** The preferred timing (the base block's
first timing descriptor; EDID 1.4 and later always have one, 1.3 and earlier only with the
preferred-timing feature bit) and its image size, populated in every build. Other DTDs, CTA
or base, do not set them. `preferred_timing` is set even when `supported_modes` is full, and
is decoded once: the mode in the list, if it fits, is the same value.

**Multi-block formats in bare `no_std`.** In `alloc`/`std` builds, the dispatch layer collects
all fragments for a given tag and calls the handler once with the full slice. In bare `no_std`
builds there is no `Vec`, so each extension block is passed individually as a single-element
slice. Handlers for single-block formats (CEA-861) work correctly at all tiers. Handlers for
multi-block formats (DisplayID) receive one call per fragment and are responsible for handling
that gracefully; full reassembly is not supported at the bare `no_std` tier.
