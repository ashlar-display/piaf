use piaf::{
    EdidWarning, ExtensionLibrary, ExtensionTagRegistry, KnownExtensions, MAX_STATIC_WARNINGS,
    ParsedEdid, RefreshRate, STANDARD_HANDLERS, StaticDisplayCapabilities, capabilities_from_edid,
    capabilities_from_edid_static, parse_edid,
};

fn load(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("Failed to read fixture {path}: {e}"))
}

/// Build a minimal valid base-only EDID (128 bytes).
fn minimal_base_edid() -> [u8; 128] {
    let mut bytes = [0u8; 128];
    bytes[0..8].copy_from_slice(&piaf::parser::EDID_HEADER);
    bytes[0x12] = 1; // EDID 1.x
    // Fix checksum
    let sum: u8 = bytes[..127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    bytes[127] = 0u8.wrapping_sub(sum);
    bytes
}

/// Build a 256-byte EDID with one CEA extension block containing a VDB with the given VICs.
fn edid_with_cea_vdb(vics: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; 256];
    bytes[0..8].copy_from_slice(&piaf::parser::EDID_HEADER);
    bytes[0x12] = 1; // EDID 1.x
    bytes[126] = 1; // 1 extension block

    // Base block checksum
    let base_sum: u8 = bytes[..127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    bytes[127] = 0u8.wrapping_sub(base_sum);

    // CEA extension block at offset 128
    bytes[128] = 0x02; // CEA-861 tag
    bytes[129] = 0x03; // CEA version 3
    bytes[130] = 4 + 1 + vics.len() as u8; // dtd_offset = after data blocks
    bytes[131] = 0x00; // no flags

    // Video Data Block header: tag=2 (bits 7:5), length=vics.len() (bits 4:0)
    bytes[132] = (0x02 << 5) | (vics.len() as u8 & 0x1F);
    for (i, &vic) in vics.iter().enumerate() {
        bytes[133 + i] = vic;
    }

    // Extension block checksum (last byte)
    let ext_sum: u8 = bytes[128..255].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    bytes[255] = 0u8.wrapping_sub(ext_sum);
    bytes
}

// ---------------------------------------------------------------------------
// test_static_base_block_modes
// Established timings (byte 0x23) set → modes appear in StaticDisplayCapabilities
// ---------------------------------------------------------------------------
#[test]
fn test_static_base_block_modes() {
    let mut bytes = minimal_base_edid();
    // Byte 0x23: established timings I — bit 0 = 800×600 @ 60 Hz
    bytes[0x23] = 0b0000_0001;
    // Re-fix checksum
    let sum: u8 = bytes[..127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    bytes[127] = 0u8.wrapping_sub(sum);

    let registry = ExtensionTagRegistry::new();
    let parsed = parse_edid(&bytes, &registry).unwrap();

    let caps: StaticDisplayCapabilities<64> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);

    assert!(
        caps.iter_modes().any(|m| m.width == 800
            && m.height == 600
            && m.refresh_rate == Some(RefreshRate::integral(60))),
        "expected 800×600@60 from established timings"
    );
}

// ---------------------------------------------------------------------------
// test_static_cea861_svds
// VIC 16 (1920×1080@60) from a Video Data Block → mode in static caps
// ---------------------------------------------------------------------------
#[test]
fn test_static_cea861_svds() {
    let bytes = edid_with_cea_vdb(&[16]);

    let registry = ExtensionTagRegistry::new();
    let parsed = parse_edid(&bytes, &registry).unwrap();

    let caps: StaticDisplayCapabilities<64> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);

    assert!(
        caps.iter_modes().any(|m| m.width == 1920
            && m.height == 1080
            && m.refresh_rate == Some(RefreshRate::integral(60))
            && !m.is_interlaced()),
        "expected VIC 16 (1080p60) in static caps"
    );
}

// ---------------------------------------------------------------------------
// test_static_mode_cap_exceeded
// More SVDs than MAX_MODES → num_modes == MAX_MODES, no panic
// ---------------------------------------------------------------------------
#[test]
fn test_static_mode_cap_exceeded() {
    // VICs 1–16: 16 distinct entries, all in the table
    let vics: Vec<u8> = (1..=16).collect();
    let bytes = edid_with_cea_vdb(&vics);

    let registry = ExtensionTagRegistry::new();
    let parsed = parse_edid(&bytes, &registry).unwrap();

    // Constrain to only 4 slots
    let caps: StaticDisplayCapabilities<4> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);

    assert_eq!(
        caps.num_modes, 4,
        "expected exactly MAX_MODES modes, got {}",
        caps.num_modes
    );

    // Every declaration a roomy run keeps beyond 4 is counted.
    let roomy: StaticDisplayCapabilities<64> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);
    assert_eq!(roomy.modes_dropped(), 0);
    assert_eq!(usize::from(caps.modes_dropped()), roomy.num_modes - 4);
}

#[test]
fn static_modes_dropped_counts_every_declaration_that_does_not_fit() {
    let mut caps = StaticDisplayCapabilities::<1>::default();
    caps.insert_mode(
        piaf::VideoMode::new(640, 480, 60u32, false),
        &piaf::ListOrder,
    )
    .unwrap();
    // The same mode again is a declaration of its own: no room for it.
    caps.insert_mode(
        piaf::VideoMode::new(640, 480, 60u32, false),
        &piaf::ListOrder,
    )
    .unwrap();
    assert_eq!(caps.modes_dropped(), 1);
    caps.insert_mode(
        piaf::VideoMode::new(800, 600, 60u32, false),
        &piaf::ListOrder,
    )
    .unwrap();
    caps.insert_mode(
        piaf::VideoMode::new(1024, 768, 60u32, false),
        &piaf::ListOrder,
    )
    .unwrap();
    assert_eq!((caps.num_modes, caps.modes_dropped()), (1, 3));
}

// ---------------------------------------------------------------------------
// test_static_warning_cap
// A malformed CEA data block (length overflows the collection) → MalformedDataBlock warning
// ---------------------------------------------------------------------------
#[test]
fn test_static_warning_cap() {
    let mut bytes = vec![0u8; 256];
    bytes[0..8].copy_from_slice(&piaf::parser::EDID_HEADER);
    bytes[0x12] = 1; // EDID 1.x
    bytes[126] = 1;
    let base_sum: u8 = bytes[..127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    bytes[127] = 0u8.wrapping_sub(base_sum);

    // CEA extension block with a data block whose declared length runs past the collection end.
    bytes[128] = 0x02; // CEA tag
    bytes[129] = 0x03;
    // dtd_offset = 4 + 1 (collection bytes only) = 5
    bytes[130] = 5; // collection ends at offset 5 (1 byte: just the header)
    bytes[131] = 0x00;
    // Data block header: tag=2, length=10 — but collection only has 0 more bytes
    bytes[132] = (0x02 << 5) | 10;
    // (No payload bytes follow — length 10 > 0 remaining → malformed)
    let ext_sum: u8 = bytes[128..255].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    bytes[255] = 0u8.wrapping_sub(ext_sum);

    let registry = ExtensionTagRegistry::new();
    let parsed = parse_edid(&bytes, &registry).unwrap();

    let caps: StaticDisplayCapabilities<64> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);

    assert!(
        caps.iter_warnings()
            .any(|w| *w == EdidWarning::MalformedDataBlock),
        "expected MalformedDataBlock warning in static caps"
    );
}

// ---------------------------------------------------------------------------
// test_static_scalar_fields
// Verifies that base-block scalar fields are correctly populated in the static
// output after the struct-literal → individual-assignment refactor.
// ---------------------------------------------------------------------------
#[test]
#[allow(clippy::identity_op)] // PNP letter-to-bits encoding: (c - 'A' + 1) for symmetry.
fn test_static_scalar_fields() {
    let mut bytes = minimal_base_edid();
    // Manufacturer "SAM" (Samsung):  each letter encodes as (c - 'A' + 1) in 5 bits.
    let ca = (b'S' - b'A' + 1) as u16;
    let cb = (b'A' - b'A' + 1) as u16;
    let cc = (b'M' - b'A' + 1) as u16;
    let packed: u16 = (ca << 10) | (cb << 5) | cc;
    bytes[8] = (packed >> 8) as u8;
    bytes[9] = (packed & 0xFF) as u8;
    // Product code 0x1234 (little-endian)
    bytes[10] = 0x34;
    bytes[11] = 0x12;
    // EDID version 1.4
    bytes[18] = 1;
    bytes[19] = 4;
    // Digital input flag
    bytes[0x14] = 0x80;
    // Re-fix checksum
    let sum: u8 = bytes[..127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    bytes[127] = 0u8.wrapping_sub(sum);

    let registry = ExtensionTagRegistry::new();
    let parsed = parse_edid(&bytes, &registry).unwrap();
    let caps: StaticDisplayCapabilities<64> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);

    assert_eq!(
        caps.manufacturer.map(|m| m.to_string()),
        Some("SAM".to_string()),
        "manufacturer should be SAM"
    );
    assert_eq!(
        caps.product_code,
        Some(0x1234),
        "product code should be 0x1234"
    );
    assert_eq!(
        caps.edid_version.map(|v| (v.version, v.revision)),
        Some((1, 4)),
        "EDID version should be 1.4"
    );
    assert!(caps.digital, "digital flag should be set");
}

// ---------------------------------------------------------------------------
// test_static_base_block_warning
// An invalid manufacturer ID in the base block must appear in StaticDisplayCapabilities
// warnings. In alloc builds this comes from the alloc pipeline's handler warnings
// being dropped intentionally, so this test is only meaningful in bare no_std
// builds; the alloc variant below verifies the warning appears via capabilities_from_edid.
// ---------------------------------------------------------------------------
#[test]
fn test_static_base_block_warning_via_alloc_pipeline() {
    // An all-zero manufacturer ID is invalid (not uppercase ASCII A–Z).
    let bytes = minimal_base_edid(); // bytes 8–9 are 0x00, 0x00 → invalid

    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let alloc_caps = capabilities_from_edid(&parsed, &library);

    assert!(
        alloc_caps
            .iter_warnings()
            .any(|w| w.downcast_ref::<EdidWarning>() == Some(&EdidWarning::InvalidManufacturerId)),
        "expected InvalidManufacturerId warning in alloc caps"
    );
}

// ---------------------------------------------------------------------------
// test_static_known_extensions
// STANDARD_HANDLERS implements KnownExtensions: CEA-861 (0x02) and DisplayID (0x70) are known
// ---------------------------------------------------------------------------
#[test]
fn test_static_known_extensions() {
    assert!(STANDARD_HANDLERS.is_known(0x02), "CEA-861 should be known");
    assert!(
        STANDARD_HANDLERS.is_known(0x70),
        "DisplayID should be known"
    );
}

// ---------------------------------------------------------------------------
// test_static_same_modes_as_alloc
// LG UltraGear fixture: both pipelines produce identical mode sets
// ---------------------------------------------------------------------------
#[test]
fn test_static_same_modes_as_alloc() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");

    let library = ExtensionLibrary::with_standard_handlers();
    let parsed_alloc = parse_edid(&bytes, &library).unwrap();
    let alloc_caps = capabilities_from_edid(&parsed_alloc, &library);

    let registry = ExtensionTagRegistry::new();
    let parsed_static = parse_edid(&bytes, &registry).unwrap();
    let static_caps: StaticDisplayCapabilities<64> =
        capabilities_from_edid_static(&parsed_static, STANDARD_HANDLERS);

    let mut alloc_modes: Vec<_> = alloc_caps.supported_modes().iter().collect();
    let mut static_modes: Vec<_> = static_caps.iter_modes().collect();

    // Sort both by (width, height, refresh_rate, interlaced) for stable comparison
    alloc_modes.sort_by_key(|m| (m.width, m.height, m.refresh_rate, m.is_interlaced()));
    static_modes.sort_by_key(|m| (m.width, m.height, m.refresh_rate, m.is_interlaced()));

    assert_eq!(
        alloc_modes, static_modes,
        "alloc and static pipelines produced different mode lists"
    );
}

// --- Warning storage ---

#[test]
fn static_warnings_beyond_capacity_are_counted() {
    let mut caps = StaticDisplayCapabilities::<4>::default();
    assert!(caps.warnings().is_empty());
    assert_eq!(caps.warnings_dropped(), 0);

    for tag in 0..(MAX_STATIC_WARNINGS as u8 + 2) {
        caps.push_warning(EdidWarning::UnknownExtension(tag));
    }

    let expected: Vec<EdidWarning> = (0..MAX_STATIC_WARNINGS as u8)
        .map(EdidWarning::UnknownExtension)
        .collect();
    assert_eq!(caps.warnings(), expected.as_slice());
    assert!(caps.iter_warnings().eq(expected.iter()));
    assert_eq!(caps.warnings_dropped(), 2);
}

#[test]
fn static_warnings_dropped_saturates() {
    let mut caps = StaticDisplayCapabilities::<4>::default();
    for _ in 0..(MAX_STATIC_WARNINGS + u16::MAX as usize + 1) {
        caps.push_warning(EdidWarning::DescriptorParseFailed);
    }
    assert_eq!(caps.warnings().len(), MAX_STATIC_WARNINGS);
    assert_eq!(caps.warnings_dropped(), u16::MAX);
}

/// The unused slots hold a placeholder warning; `Debug` must not print it.
#[test]
fn static_warnings_debug_omits_unused_slots() {
    let mut caps = StaticDisplayCapabilities::<4>::default();
    assert!(!format!("{caps:?}").contains("DescriptorParseFailed"));

    caps.push_warning(EdidWarning::UnknownExtension(0x42));
    let debug = format!("{caps:?}");
    assert!(
        debug.contains("items: [UnknownExtension(66)], dropped: 0"),
        "{debug}"
    );
    assert!(!debug.contains("DescriptorParseFailed"), "{debug}");
}

/// An EDID whose parse emits `SizeMismatch` (one stray byte) and `UnknownExtension(0x55)`;
/// its all-zero manufacturer ID adds the base block's `InvalidManufacturerId`.
fn edid_with_parse_warnings() -> Vec<u8> {
    let mut bytes = edid_with_cea_vdb(&[16]);
    bytes[128] = 0x55;
    let ext_sum: u8 = bytes[128..255].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    bytes[255] = 0u8.wrapping_sub(ext_sum);
    bytes.push(0);
    bytes
}

const PARSE_THEN_BASE_WARNINGS: [EdidWarning; 3] = [
    EdidWarning::SizeMismatch {
        expected: 256,
        actual: 257,
    },
    EdidWarning::UnknownExtension(0x55),
    EdidWarning::InvalidManufacturerId,
];

/// The parser's warnings reach the static output, ahead of the base block's, from
/// `ParsedEdidRef` and `ParsedEdid` alike, and match the dynamic pipeline's.
#[test]
fn static_pipeline_keeps_parse_warnings() {
    let bytes = edid_with_parse_warnings();
    let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();

    let caps: StaticDisplayCapabilities<8> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);
    assert_eq!(caps.warnings(), PARSE_THEN_BASE_WARNINGS);

    let dynamic = capabilities_from_edid(&parsed, &ExtensionLibrary::with_standard_handlers());
    let dynamic: Vec<EdidWarning> = dynamic
        .iter_warnings()
        .filter_map(|w| w.downcast_ref::<EdidWarning>().copied())
        .collect();
    assert_eq!(dynamic, PARSE_THEN_BASE_WARNINGS);

    let owned = ParsedEdid::from(parsed);
    let caps: StaticDisplayCapabilities<8> =
        capabilities_from_edid_static(&owned, STANDARD_HANDLERS);
    assert_eq!(caps.warnings(), PARSE_THEN_BASE_WARNINGS);
}

// --- A DTD is kept beside other declarations of its mode, as in the alloc pipeline ---

/// A 1920×1080 @ 60 Hz Detailed Timing Descriptor (148.5 MHz, CTA VIC 16 timing).
const DTD_1080P60: [u8; 18] = [
    0x02, 0x3A, 0x80, 0x18, 0x71, 0x38, 0x2D, 0x40, 88, 44, 0x45, 0x00, 0, 0, 0, 0, 0, 0x1E,
];

fn fix_checksums(bytes: &mut [u8]) {
    for block in bytes.chunks_exact_mut(128) {
        let sum = block[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        block[127] = 0u8.wrapping_sub(sum);
    }
}

/// The 1920×1080 @ 60 Hz entries of the static pipeline's mode list.
fn static_1080p60_entries(bytes: &[u8]) -> Vec<piaf::VideoMode> {
    let parsed = parse_edid(bytes, &ExtensionTagRegistry::new()).unwrap();
    let caps: StaticDisplayCapabilities<16> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);
    caps.iter_modes()
        .filter(|m| {
            m.width == 1920 && m.height == 1080 && m.refresh_rate == Some(RefreshRate::integral(60))
        })
        .cloned()
        .collect()
}

/// The same mode list from both pipelines, compared in full and in order.
#[test]
fn test_static_same_modes_as_alloc_with_established_and_standard_timings() {
    // Its established and standard timings name the same modes (640×480, 800×600 and
    // 1024×768 @ 60 Hz): each is two declarations, each with its DMT timing, in both
    // pipelines.
    let bytes = load("testdata/edge/lg_tv_sscr2_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let alloc_caps = capabilities_from_edid(&parse_edid(&bytes, &library).unwrap(), &library);
    let parsed = parse_edid(&bytes, &ExtensionTagRegistry::new()).unwrap();
    let static_caps: StaticDisplayCapabilities<64> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);
    assert_eq!(static_caps.modes_dropped(), 0);
    let alloc_modes: Vec<_> = alloc_caps.supported_modes().iter().collect();
    let static_modes: Vec<_> = static_caps.iter_modes().collect();
    assert_eq!(alloc_modes, static_modes);
    for (w, h) in [(640, 480), (800, 600), (1024, 768)] {
        let at_60: Vec<_> = alloc_modes
            .iter()
            .filter(|m| (m.width, m.height) == (w, h))
            .filter(|m| m.refresh_rate.map(|r| r.rounded_hz()) == Some(60))
            .collect();
        assert_eq!(at_60.len(), 2, "{w}x{h}");
        assert!(at_60.iter().all(|m| m.pixel_clock_khz.is_some()), "{w}x{h}");
    }
}

fn assert_same_modes_as_alloc(bytes: &[u8]) {
    let library = ExtensionLibrary::with_standard_handlers();
    let alloc_caps = capabilities_from_edid(&parse_edid(bytes, &library).unwrap(), &library);
    let parsed = parse_edid(bytes, &ExtensionTagRegistry::new()).unwrap();
    let static_caps: StaticDisplayCapabilities<16> =
        capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);
    assert_eq!(static_caps.modes_dropped(), 0);
    let alloc_modes: Vec<_> = alloc_caps.supported_modes().iter().collect();
    let static_modes: Vec<_> = static_caps.iter_modes().collect();
    assert_eq!(alloc_modes, static_modes);
}

#[test]
fn static_keeps_a_base_dtd_beside_its_standard_timing() {
    let mut bytes = minimal_base_edid();
    bytes[0x26..0x28].copy_from_slice(&[209, 0xC0]); // standard timing 1920×1080 @ 60 Hz
    bytes[0x36..0x48].copy_from_slice(&DTD_1080P60);
    fix_checksums(&mut bytes);

    let entries = static_1080p60_entries(&bytes);
    assert_eq!(entries.len(), 2);
    assert!(matches!(
        entries[0].source,
        Some(piaf::ModeSource::Standard { index: 0, .. })
    ));
    assert_eq!(entries[1].pixel_clock_khz, Some(148_500));
    assert_eq!(entries[1].h_front_porch, 88);
    assert_eq!(
        entries[1].source,
        Some(piaf::ModeSource::Dtd {
            block: 0,
            area: piaf::DtdArea::Descriptors,
            index: 0
        })
    );
    assert_same_modes_as_alloc(&bytes);
}

#[test]
fn static_keeps_a_cta_dtd_beside_its_svd() {
    let mut bytes = edid_with_cea_vdb(&[16]); // VIC 16: 1920×1080 @ 60 Hz
    let dtd_offset = usize::from(bytes[130]);
    bytes[128 + dtd_offset..128 + dtd_offset + 18].copy_from_slice(&DTD_1080P60);
    fix_checksums(&mut bytes);

    let entries = static_1080p60_entries(&bytes);
    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries[0].source.and_then(|s| s.vic()).map(piaf::Vic::get),
        Some(16)
    );
    assert_eq!(entries[1].pixel_clock_khz, Some(148_500));
    assert_eq!(
        entries[1].source,
        Some(piaf::ModeSource::Dtd {
            block: 1,
            area: piaf::DtdArea::Descriptors,
            index: 0
        })
    );
    assert_same_modes_as_alloc(&bytes);
}

#[test]
fn static_keeps_both_of_two_matching_dtds() {
    let mut bytes = minimal_base_edid();
    bytes[0x36..0x48].copy_from_slice(&DTD_1080P60);
    bytes[0x48..0x5A].copy_from_slice(&DTD_1080P60);
    fix_checksums(&mut bytes);

    let entries = static_1080p60_entries(&bytes);
    let dtd = |index| {
        Some(piaf::ModeSource::Dtd {
            block: 0,
            area: piaf::DtdArea::Descriptors,
            index,
        })
    };
    let sources: Vec<_> = entries.iter().map(|m| m.source).collect();
    assert_eq!(sources, [dtd(0), dtd(1)]);
}

#[test]
fn cta_dtd_index_counts_timing_descriptors_only() {
    let mut bytes = edid_with_cea_vdb(&[]);
    let dtd_offset = 128 + usize::from(bytes[130]);
    // A display descriptor (zero pixel clock) in the first slot, the timing in the second.
    bytes[dtd_offset..dtd_offset + 5].copy_from_slice(&[0, 0, 0, 0x10, 0]);
    bytes[dtd_offset + 18..dtd_offset + 36].copy_from_slice(&DTD_1080P60);
    fix_checksums(&mut bytes);

    let entries = static_1080p60_entries(&bytes);
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].source,
        Some(piaf::ModeSource::Dtd {
            block: 1,
            area: piaf::DtdArea::Descriptors,
            index: 0
        })
    );
    assert_same_modes_as_alloc(&bytes);
}

/// A custom `StaticExtensionHandler` can report only `EdidWarning`s, so code outside piaf
/// must be able to construct the struct variants (they are not `#[non_exhaustive]`).
#[test]
fn edid_warning_struct_variants_are_constructible_outside_piaf() {
    let mut caps = StaticDisplayCapabilities::<1>::default();
    caps.push_warning(EdidWarning::DtdGeometryInvalid {
        h_active: 0,
        h_blank: 280,
        v_active: 1080,
        v_blank: 45,
    });
    caps.push_warning(EdidWarning::PreferredTimingNotInFirstSlot {
        timing_slot: Some(1),
    });
    caps.push_warning(EdidWarning::PreferredImageSizeShapeMismatch {
        width_mm: 575,
        height_mm: 323,
        expected_width_mm: 516,
        expected_height_mm: 323,
    });
    assert_eq!(caps.warnings().len(), 3);
}

/// Both pipelines keep the same list in every order and record its kind, on every test EDID:
/// the presets and a caller's closure. Each order's list is also the address-ordered list
/// sorted by it, so any order can be derived from `ListOrder`'s.
#[test]
fn both_pipelines_keep_the_same_list_in_every_order() {
    use piaf::{
        DecodeOptions, DetailOrder, EEdidOrder, ListOrder, ModeOrder,
        capabilities_from_edid_static_with_options, capabilities_from_edid_with_options,
        sort_modes,
    };
    let widest_first = |a: &piaf::VideoMode, b: &piaf::VideoMode| b.width.cmp(&a.width);
    let orders: [&dyn ModeOrder; 4] = [&ListOrder, &EEdidOrder, &DetailOrder, &widest_first];
    let paths = test_edids();

    let library = ExtensionLibrary::with_standard_handlers();
    let registry = ExtensionTagRegistry::new();
    // How many EDIDs each order reorders: a check that the comparisons are not vacuous.
    let mut reordered = [0usize; 4];
    for path in &paths {
        let bytes = std::fs::read(path).unwrap();
        let parsed = parse_edid(&bytes, &library).unwrap();
        let parsed_static = parse_edid(&bytes, &registry).unwrap();
        let address = capabilities_from_edid(&parsed, &library)
            .supported_modes()
            .to_vec();
        for (i, &order) in orders.iter().enumerate() {
            let options = DecodeOptions::new();
            let alloc = capabilities_from_edid_with_options(&parsed, &library, options, order);
            let fixed: StaticDisplayCapabilities<64> = capabilities_from_edid_static_with_options(
                &parsed_static,
                STANDARD_HANDLERS,
                options,
                order,
            );
            let kind = order.kind();
            assert_eq!(fixed.modes_dropped(), 0, "{path:?}");
            assert!(
                fixed.iter_modes().eq(alloc.supported_modes().iter()),
                "{path:?} {kind:?}"
            );
            assert_eq!((alloc.modes_order(), fixed.modes_order()), (kind, kind));
            let mut derived = address.clone();
            sort_modes(&mut derived, order);
            assert_eq!(derived, alloc.supported_modes(), "{path:?} {kind:?}");
            reordered[i] += usize::from(alloc.supported_modes() != address);
        }
    }
    assert_eq!(reordered[0], 0, "ListOrder keeps address order");
    assert!(reordered[1..].iter().all(|&n| n > 0), "{reordered:?}");
}

/// Every EDID in `testdata/`, sorted by path.
fn test_edids() -> Vec<std::path::PathBuf> {
    let mut paths: Vec<_> = ["testdata/valid", "testdata/edge"]
        .iter()
        .flat_map(|dir| std::fs::read_dir(dir).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "bin"))
        .collect();
    paths.sort();
    assert!(paths.len() >= 8, "{paths:?}");
    paths
}

/// Both outputs group the same declarations into the same modes, on every test EDID: the
/// same leaders, each with the same members, by `ExactTiming` and by a caller's closure. At
/// least one EDID declares a mode twice, so the groups are not all of one.
#[test]
fn both_outputs_group_their_modes_alike() {
    use piaf::{ExactTiming, ModeGroups, VideoMode};
    // Each group as its leader and its members' sources, the declarations it holds.
    fn summary<'a, I, S>(
        groups: &ModeGroups<I, S>,
    ) -> Vec<(VideoMode, Vec<Option<piaf::ModeSource>>)>
    where
        I: Iterator<Item = &'a VideoMode> + Clone,
        S: piaf::GroupStorage,
    {
        groups
            .iter()
            .map(|g| (g.leader().clone(), g.members().map(|m| m.source).collect()))
            .collect()
    }
    let same_size =
        |a: &VideoMode, b: &VideoMode| ((a.width, a.height) != (b.width, b.height)).then_some(());
    let library = ExtensionLibrary::with_standard_handlers();
    let registry = ExtensionTagRegistry::new();
    let mut shared = 0;
    for path in test_edids() {
        let bytes = std::fs::read(&path).unwrap();
        let alloc = capabilities_from_edid(&parse_edid(&bytes, &library).unwrap(), &library);
        let parsed = parse_edid(&bytes, &registry).unwrap();
        let fixed: StaticDisplayCapabilities<64> =
            capabilities_from_edid_static(&parsed, STANDARD_HANDLERS);
        let (a, f) = (
            alloc.mode_groups(&ExactTiming),
            fixed.mode_groups(&ExactTiming),
        );
        assert_eq!(summary(&a), summary(&f), "{path:?}");
        assert_eq!((a.ungrouped(), f.ungrouped()), (0, 0));
        shared += usize::from(a.len() < alloc.supported_modes().len());
        let (a, f) = (alloc.mode_groups(&same_size), fixed.mode_groups(&same_size));
        assert_eq!(summary(&a), summary(&f), "{path:?}");
    }
    assert!(shared > 0, "no test EDID declares a mode twice");
}
