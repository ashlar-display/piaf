use piaf::{AudioFormat, AudioSampleRates, Cea861Capabilities, Cea861Flags, HdmiVsdbFlags};
use piaf::{
    ChromaticityPoint, ColorBitDepth, DigitalColorEncoding, DisplayFeatureFlags, DisplayGamma,
    DisplayIdCapabilities, EdidVersion, EdidWarning, ExtensionLibrary, ExtensionTagRegistry,
    ManufactureDate, RefreshRate, Scan, ScreenSize, VideoInterface, capabilities_from_edid,
    parse_edid,
};

fn load(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("Failed to read fixture {path}: {e}"))
}

// ---------------------------------------------------------------------------
// LG UltraGear (GSM) — HDMI with CEA-861 extension block
// ---------------------------------------------------------------------------

#[test]
fn lg_ultragear_parses_without_error() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    assert!(parse_edid(&bytes, &library).is_ok());
}

#[test]
fn lg_ultragear_identification() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(caps.manufacturer.as_ref().map(|m| m.as_str()), Some("GSM"));
    assert_eq!(caps.display_name.as_deref(), Some("LG ULTRAGEAR"));
    assert_eq!(
        caps.manufacture_date,
        Some(ManufactureDate::Manufactured {
            week: Some(3),
            year: 2021
        })
    );
    assert_eq!(
        caps.edid_version,
        Some(EdidVersion {
            version: 1,
            revision: 3
        })
    );
    assert_eq!(caps.gamma, DisplayGamma::from_edid_byte(0x78));
    assert!(caps.digital);
    assert_eq!(caps.color_bit_depth, None); // undefined in base block
    assert_eq!(caps.video_interface, None); // undefined in base block

    // 0xEA = DPMS_STANDBY | DPMS_SUSPEND | DPMS_ACTIVE_OFF | PREFERRED_TIMING
    let features = caps.display_features.unwrap();
    assert!(features.contains(DisplayFeatureFlags::DPMS_STANDBY));
    assert!(features.contains(DisplayFeatureFlags::DPMS_SUSPEND));
    assert!(features.contains(DisplayFeatureFlags::DPMS_ACTIVE_OFF));
    assert!(features.contains(DisplayFeatureFlags::PREFERRED_TIMING));
    assert!(!features.contains(DisplayFeatureFlags::CONTINUOUS_TIMINGS));
    // EDID 1.3 digital — color encoding field not decoded
    assert_eq!(caps.digital_color_encoding, None);
    // Chromaticity — wide-gamut red, D65 white point
    assert_eq!(
        caps.chromaticity.red,
        ChromaticityPoint {
            x_raw: 702,
            y_raw: 316
        }
    );
    assert_eq!(
        caps.chromaticity.green,
        ChromaticityPoint {
            x_raw: 271,
            y_raw: 684
        }
    );
    assert_eq!(
        caps.chromaticity.blue,
        ChromaticityPoint {
            x_raw: 154,
            y_raw: 59
        }
    );
    assert_eq!(
        caps.chromaticity.white,
        ChromaticityPoint {
            x_raw: 321,
            y_raw: 337
        }
    );
    assert_eq!(
        caps.screen_size,
        Some(ScreenSize::Physical {
            width_cm: 60,
            height_cm: 34
        })
    );
}

#[test]
fn lg_ultragear_range_limits() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(caps.min_v_rate, Some(48));
    assert_eq!(caps.max_v_rate, Some(120));
    assert_eq!(caps.min_h_rate_khz, Some(30));
    assert_eq!(caps.max_h_rate_khz, Some(230));
    assert_eq!(caps.max_pixel_clock_mhz, Some(600));
}

#[test]
fn lg_ultragear_has_audio() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
    assert!(cea.flags.contains(Cea861Flags::BASIC_AUDIO));
}

#[test]
fn lg_ultragear_audio_descriptors() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();

    // The LG UltraGear advertises at least one LPCM descriptor (stereo at 32/44.1/48 kHz).
    let lpcm = cea
        .audio_descriptors
        .iter()
        .find(|s| s.format == AudioFormat::Lpcm);
    assert!(lpcm.is_some(), "expected at least one LPCM SAD");
    let lpcm = lpcm.unwrap();
    assert!(lpcm.sample_rates.contains(AudioSampleRates::HZ_48000));
}

#[test]
fn lg_ultragear_hdmi_vsdb() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();
    let vsdb = cea
        .hdmi_vsdb
        .as_ref()
        .expect("LG UltraGear should have an HDMI VSDB");

    // LG UltraGear is an HDMI display — expect deep color and a reasonable TMDS clock.
    assert!(
        vsdb.flags.contains(HdmiVsdbFlags::DC_36BIT)
            || vsdb.flags.contains(HdmiVsdbFlags::DC_30BIT),
        "expected at least one deep color flag"
    );
    assert!(
        vsdb.max_tmds_clock_mhz.is_some_and(|c| c >= 300),
        "expected max TMDS clock >= 300 MHz"
    );
}

#[test]
fn lg_ultragear_cea_vics() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    let cea = caps.get_extension_data::<Cea861Capabilities>(0x02).unwrap();

    // VICs present in the LG UltraGear Video Data Block
    let vic_nums: Vec<u8> = cea.vics.iter().map(|(v, _)| *v).collect();
    for expected in [1u8, 3, 4, 16, 18, 19, 31, 63] {
        assert!(vic_nums.contains(&expected), "VIC {expected} missing");
    }

    // Each in-table VIC should have a corresponding entry in supported_modes
    assert!(caps.supported_modes().iter().any(|m| m.width == 1920
        && m.height == 1080
        && m.refresh_rate == Some(RefreshRate::integral(60))
        && !m.is_interlaced())); // VIC 16
    assert!(caps.supported_modes().iter().any(|m| m.width == 1280
        && m.height == 720
        && m.refresh_rate == Some(RefreshRate::integral(60)))); // VIC 4
    assert!(caps.supported_modes().iter().any(|m| m.width == 1920
        && m.height == 1080
        && m.refresh_rate == Some(RefreshRate::integral(120))
        && !m.is_interlaced())); // VIC 63

    // 4K UHD VICs are now in the extended table (VICs 93–97)
    assert!(caps.supported_modes().iter().any(|m| m.width == 3840
        && m.height == 2160
        && m.refresh_rate == Some(RefreshRate::integral(24)))); // VIC 93
    assert!(caps.supported_modes().iter().any(|m| m.width == 3840
        && m.height == 2160
        && m.refresh_rate == Some(RefreshRate::integral(30)))); // VIC 95
    assert!(caps.supported_modes().iter().any(|m| m.width == 3840
        && m.height == 2160
        && m.refresh_rate == Some(RefreshRate::integral(60)))); // VIC 97
}

#[test]
fn lg_ultragear_has_cea_extension() {
    let bytes = load("testdata/valid/lg_ultragear_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();

    assert_eq!(parsed.num_extensions, 1);
    assert_eq!(parsed.extension_block(0).unwrap()[0], 0x02); // CEA-861 tag
}

// ---------------------------------------------------------------------------
// AUO eDP laptop panel — base block only, no extensions
// ---------------------------------------------------------------------------

#[test]
fn auo_edp_parses_without_error() {
    let bytes = load("testdata/valid/auo_978f_auo.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    assert!(parse_edid(&bytes, &library).is_ok());
}

#[test]
fn auo_edp_identification() {
    let bytes = load("testdata/valid/auo_978f_auo.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(caps.manufacturer.as_ref().map(|m| m.as_str()), Some("AUO"));
    assert_eq!(
        caps.manufacture_date,
        Some(ManufactureDate::Manufactured {
            week: Some(3),
            year: 2020
        })
    );
    assert_eq!(
        caps.edid_version,
        Some(EdidVersion {
            version: 1,
            revision: 4
        })
    );
    assert_eq!(caps.gamma, DisplayGamma::from_edid_byte(0x78));
    assert!(caps.digital);
    assert_eq!(caps.color_bit_depth, Some(ColorBitDepth::Depth8));
    assert_eq!(caps.video_interface, Some(VideoInterface::DisplayPort));
    // 0x03 = PREFERRED_TIMING | CONTINUOUS_TIMINGS
    let features = caps.display_features.unwrap();
    assert!(features.contains(DisplayFeatureFlags::PREFERRED_TIMING));
    assert!(features.contains(DisplayFeatureFlags::CONTINUOUS_TIMINGS));
    assert!(!features.contains(DisplayFeatureFlags::DPMS_STANDBY));
    // EDID 1.4 digital, byte 0x18 bits 4-3 = 0b00 → Rgb444
    assert_eq!(
        caps.digital_color_encoding,
        Some(DigitalColorEncoding::Rgb444)
    );
    assert_eq!(caps.analog_color_type, None);
    // Chromaticity — sRGB-ish primaries, D65 white point
    assert_eq!(
        caps.chromaticity.red,
        ChromaticityPoint {
            x_raw: 589,
            y_raw: 355
        }
    );
    assert_eq!(
        caps.chromaticity.green,
        ChromaticityPoint {
            x_raw: 360,
            y_raw: 592
        }
    );
    assert_eq!(
        caps.chromaticity.blue,
        ChromaticityPoint {
            x_raw: 165,
            y_raw: 131
        }
    );
    assert_eq!(
        caps.chromaticity.white,
        ChromaticityPoint {
            x_raw: 321,
            y_raw: 337
        }
    );
    assert_eq!(
        caps.screen_size,
        Some(ScreenSize::Physical {
            width_cm: 38,
            height_cm: 22
        })
    );
    assert_eq!(caps.preferred_image_size_mm, Some((382, 215)));
}

#[test]
fn auo_edp_range_limits() {
    let bytes = load("testdata/valid/auo_978f_auo.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(caps.min_v_rate, Some(60));
    assert_eq!(caps.max_v_rate, Some(144));
    assert_eq!(caps.max_pixel_clock_mhz, Some(370));
}

#[test]
fn auo_edp_supported_modes() {
    let bytes = load("testdata/valid/auo_978f_auo.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert!(!caps.supported_modes().is_empty());
    assert!(caps.supported_modes().iter().any(|m| m.width == 1920
        && m.height == 1080
        && m.refresh_rate.map(RefreshRate::rounded_hz) == Some(144)));
}

#[test]
fn auo_edp_no_extensions() {
    let bytes = load("testdata/valid/auo_978f_auo.bin");
    let registry = ExtensionTagRegistry::new();
    let parsed = parse_edid(&bytes, &registry).unwrap();

    assert_eq!(parsed.num_extensions, 0);
    assert!(caps_have_no_audio(&bytes));
}

fn caps_have_no_audio(bytes: &[u8]) -> bool {
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);
    caps.get_extension_data::<Cea861Capabilities>(0x02)
        .is_none_or(|cea| !cea.flags.contains(Cea861Flags::BASIC_AUDIO))
}
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// PHILIPS FTV (PHL)
// ---------------------------------------------------------------------------

#[test]
fn philips_ftv_phl_parses_without_error() {
    let bytes = load("testdata/valid/philips_ftv_phl.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    assert!(parse_edid(&bytes, &library).is_ok());
}

#[test]
fn philips_ftv_phl_identification() {
    let bytes = load("testdata/valid/philips_ftv_phl.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(caps.manufacturer.as_ref().map(|m| m.as_str()), Some("PHL"));
    assert_eq!(caps.display_name.as_deref(), Some("PHILIPS FTV"));
    assert_eq!(
        caps.manufacture_date,
        Some(ManufactureDate::Manufactured {
            week: Some(30),
            year: 2016
        })
    );
    assert_eq!(
        caps.edid_version,
        Some(EdidVersion {
            version: 1,
            revision: 3
        })
    );
    assert!(caps.digital);
    assert_eq!(
        caps.screen_size,
        Some(ScreenSize::Physical {
            width_cm: 64,
            height_cm: 36
        })
    );
    assert_eq!(caps.preferred_image_size_mm, Some((640, 360)));
    assert_eq!(caps.min_v_rate, Some(56));
    assert_eq!(caps.max_v_rate, Some(76));
}

#[test]
fn philips_ftv_phl_supported_modes() {
    let bytes = load("testdata/valid/philips_ftv_phl.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert!(!caps.supported_modes().is_empty());
    assert!(caps.supported_modes().iter().any(|m| m.width == 1920
        && m.height == 1080
        && m.refresh_rate.map(RefreshRate::rounded_hz) == Some(60)));
    assert!(caps.supported_modes().iter().any(|m| m.width == 1280
        && m.height == 1024
        && m.refresh_rate.map(RefreshRate::rounded_hz) == Some(60)));
    assert!(caps.supported_modes().iter().any(|m| m.width == 1360
        && m.height == 768
        && m.refresh_rate.map(RefreshRate::rounded_hz) == Some(60)));
}

// ---------------------------------------------------------------------------
// PHL 275E1 (PHL)
// ---------------------------------------------------------------------------

#[test]
fn phl_275e1_phl_parses_without_error() {
    let bytes = load("testdata/valid/phl_275e1_phl.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    assert!(parse_edid(&bytes, &library).is_ok());
}

#[test]
fn phl_275e1_phl_identification() {
    let bytes = load("testdata/valid/phl_275e1_phl.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(caps.manufacturer.as_ref().map(|m| m.as_str()), Some("PHL"));
    assert_eq!(caps.display_name.as_deref(), Some("PHL 275E1"));
    assert_eq!(
        caps.manufacture_date,
        Some(ManufactureDate::Manufactured {
            week: Some(13),
            year: 2022
        })
    );
    assert_eq!(
        caps.edid_version,
        Some(EdidVersion {
            version: 1,
            revision: 3
        })
    );
    assert!(caps.digital);
    assert_eq!(
        caps.screen_size,
        Some(ScreenSize::Physical {
            width_cm: 60,
            height_cm: 34
        })
    );
    assert_eq!(caps.preferred_image_size_mm, Some((597, 336)));
    assert_eq!(caps.min_v_rate, Some(48));
    assert_eq!(caps.max_v_rate, Some(75));
}

#[test]
fn phl_275e1_phl_supported_modes() {
    let bytes = load("testdata/valid/phl_275e1_phl.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert!(!caps.supported_modes().is_empty());
    assert!(caps.supported_modes().iter().any(|m| m.width == 2560
        && m.height == 1440
        && m.refresh_rate.map(RefreshRate::rounded_hz) == Some(75)));
    assert!(caps.supported_modes().iter().any(|m| m.width == 1920
        && m.height == 1080
        && m.refresh_rate.map(RefreshRate::rounded_hz) == Some(60)));
    assert!(caps.supported_modes().iter().any(|m| m.width == 1280
        && m.height == 1440
        && m.refresh_rate.map(RefreshRate::rounded_hz) == Some(60)));
}

// ---------------------------------------------------------------------------
// DisplayID section header: data blocks from byte 5, checksum at 5 + N
// ---------------------------------------------------------------------------

/// Asserts that no warning is a DisplayID section checksum or section size warning.
fn assert_displayid_section_clean(caps: &piaf::DisplayCapabilities) {
    for w in caps.warnings() {
        let w = (**w).downcast_ref::<EdidWarning>();
        assert!(
            !matches!(
                w,
                Some(
                    EdidWarning::DisplayIdChecksumMismatch
                        | EdidWarning::DisplayIdSectionBytesOutOfRange(_)
                )
            ),
            "unexpected DisplayID section warning: {w:?}"
        );
    }
}

/// Asserts a mode with these active pixels, blanking and pixel clock was decoded.
fn assert_has_timing(
    caps: &piaf::DisplayCapabilities,
    (width, height): (u16, u16),
    (h_blank, v_blank): (u16, u16),
    pixel_clock_khz: u32,
) {
    assert!(
        caps.supported_modes().iter().any(|m| m.width == width
            && m.height == height
            && m.h_blank == Some(h_blank)
            && m.v_blank == Some(v_blank)
            && m.pixel_clock_khz == Some(pixel_clock_khz)),
        "no {width}x{height} mode with blanking {h_blank}/{v_blank} at {pixel_clock_khz} kHz"
    );
}

fn displayid_of(caps: &piaf::DisplayCapabilities) -> &DisplayIdCapabilities {
    caps.get_extension_data::<DisplayIdCapabilities>(0x70)
        .expect("DisplayID capabilities stored")
}

// QEMU virtio-gpu: `qemu-edid -x <width> -y <height>` from QEMU v11.1.4 (d82d1839),
// whose EDID generator is unchanged from v11.1.3 (005c61c0). These are the bytes
// virtio-gpu returns for a head of that size when the UI reports no size, refresh rate or
// output name, ahead of its zero padding to 1024 bytes.
// At these sizes the preferred timing is only in the DisplayID 1.3 block (block 2), one
// Type I timing at 75 Hz; the base block has no DTD. Expected values from edid-decode.

fn qemu_caps(path: &str) -> piaf::DisplayCapabilities {
    let bytes = load(path);
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    capabilities_from_edid(&parsed, &library)
}

#[test]
fn qemu_virtio_7680x4320_displayid_timing() {
    let caps = qemu_caps("testdata/valid/qemu_monitor_rht_7680x4320.bin");
    assert_displayid_section_clean(&caps);
    let did = displayid_of(&caps);
    assert_eq!((did.version, did.product_type), (0x13, 3)); // standalone display device
    assert_has_timing(&caps, (7680, 4320), (2688, 151), 3_476_650);
}

/// The DisplayID Type I timing is sourced by its EDID block (2: block 1 is a CTA
/// extension), in both pipelines, and grouped as a mode of its own, which it represents.
#[test]
fn qemu_virtio_displayid_timing_is_sourced_in_both_pipelines() {
    use piaf::{
        DetailOrder, DisplayIdContainer, DisplayIdTiming, ExactTiming, ModeSource,
        STANDARD_HANDLERS, capabilities_from_edid_static,
    };
    let expected = Some(ModeSource::DisplayId {
        block: 2,
        container: DisplayIdContainer::Section,
        timing: DisplayIdTiming::TypeI,
        index: 0,
        code: None,
    });
    let bytes = load("testdata/valid/qemu_monitor_rht_7680x4320.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let alloc = capabilities_from_edid(&parsed, &library);
    let stat = capabilities_from_edid_static::<64, _>(&parsed, STANDARD_HANDLERS);
    let is_native = |m: &&piaf::VideoMode| (m.width, m.height) == (7680, 4320);
    let alloc_native = alloc.supported_modes().iter().find(is_native).unwrap();
    let static_native = stat.iter_modes().find(is_native).unwrap();
    assert_eq!(alloc_native.source, expected);
    assert_eq!(static_native.source, expected);

    let alloc_groups = alloc.mode_groups(&ExactTiming);
    let static_groups = stat.mode_groups(&ExactTiming);
    let alloc_group = alloc_groups
        .iter()
        .find(|g| is_native(&g.leader()))
        .unwrap();
    let static_group = static_groups
        .iter()
        .find(|g| is_native(&g.leader()))
        .unwrap();
    assert_eq!((alloc_group.len(), static_group.len()), (1, 1));
    assert_eq!(alloc_group.representative(&DetailOrder).source, expected);
    assert_eq!(static_group.representative(&DetailOrder).source, expected);
}

#[test]
fn qemu_virtio_5120x1440_displayid_timing() {
    let caps = qemu_caps("testdata/valid/qemu_monitor_rht_5120x1440.bin");
    assert_displayid_section_clean(&caps);
    assert_has_timing(&caps, (5120, 1440), (1792, 50), 772_420);
}

#[test]
fn qemu_virtio_2160x3840_displayid_timing() {
    let caps = qemu_caps("testdata/valid/qemu_monitor_rht_2160x3840.bin");
    assert_displayid_section_clean(&caps);
    assert_has_timing(&caps, (2160, 3840), (756, 134), 869_120);
}

// LG TV (GSM 0x82CD, "LG TV SSCR2"), four blocks: base, block map, CTA-861 and DisplayID
// 1.2. The DisplayID section holds 121 data bytes, the most it can, so its checksum is at
// byte 126. Three Type I timings at 144 Hz; expected values from edid-decode.

#[test]
fn lg_tv_sscr2_displayid_timings() {
    let bytes = load("testdata/edge/lg_tv_sscr2_gsm.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(bytes[384 + 2], 121);
    assert_displayid_section_clean(&caps);
    let did = displayid_of(&caps);
    assert_eq!((did.version, did.product_type), (0x12, 0));
    assert_has_timing(&caps, (3840, 2160), (160, 154), 1_332_750);
    assert_has_timing(&caps, (2560, 1440), (160, 103), 604_250);
    assert_has_timing(&caps, (1920, 1080), (160, 77), 346_500);
}

// ---------------------------------------------------------------------------
// SAMSUNG (SAM)
// ---------------------------------------------------------------------------

// Two TVs: `samsung_sam` is model 2900 (2013, 1366×768 preferred), `samsung_sam_01` is
// model 3902 (2018, 3840×2160 preferred).

#[test]
fn samsung_sam_parses_without_error() {
    let bytes = load("testdata/valid/samsung_sam.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    assert!(parse_edid(&bytes, &library).is_ok());
}

#[test]
fn samsung_sam_identification() {
    let bytes = load("testdata/valid/samsung_sam.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(caps.manufacturer.as_ref().map(|m| m.as_str()), Some("SAM"));
    assert_eq!(caps.display_name.as_deref(), Some("SAMSUNG"));
    assert_eq!(
        caps.manufacture_date,
        Some(ManufactureDate::Manufactured {
            week: Some(47),
            year: 2013
        })
    );
    assert_eq!(
        caps.edid_version,
        Some(EdidVersion {
            version: 1,
            revision: 3
        })
    );
    assert!(caps.digital);
    assert_eq!(
        caps.screen_size,
        Some(ScreenSize::Physical {
            width_cm: 61,
            height_cm: 35
        })
    );
    assert_eq!(caps.preferred_image_size_mm, Some((609, 347)));
    assert_eq!(caps.min_v_rate, Some(24));
    assert_eq!(caps.max_v_rate, Some(75));
}

#[test]
fn samsung_sam_supported_modes() {
    let bytes = load("testdata/valid/samsung_sam.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert!(caps.supported_modes().iter().any(|m| m.width == 1920
        && m.height == 1080
        && m.scan == Scan::Progressive
        && m.refresh_rate == Some(RefreshRate::integral(60))));
    // The preferred timing: 85.5 MHz over 1792×798, 59.79 Hz.
    assert!(caps.supported_modes().iter().any(|m| m.width == 1366
        && m.height == 768
        && m.refresh_rate == Some(RefreshRate::fractional(46875, 784))));
    assert!(caps.supported_modes().iter().any(|m| m.width == 1920
        && m.height == 1080
        && matches!(m.scan, Scan::Interlaced(_))
        && m.refresh_rate == Some(RefreshRate::integral(60))));
}

#[test]
fn samsung_sam_01_parses_without_error() {
    let bytes = load("testdata/valid/samsung_sam_01.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    assert!(parse_edid(&bytes, &library).is_ok());
}

#[test]
fn samsung_sam_01_identification() {
    let bytes = load("testdata/valid/samsung_sam_01.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    assert_eq!(caps.manufacturer.as_ref().map(|m| m.as_str()), Some("SAM"));
    assert_eq!(caps.display_name.as_deref(), Some("SAMSUNG"));
    assert_eq!(
        caps.manufacture_date,
        Some(ManufactureDate::Manufactured {
            week: Some(1),
            year: 2018
        })
    );
    assert_eq!(
        caps.edid_version,
        Some(EdidVersion {
            version: 1,
            revision: 3
        })
    );
    assert!(caps.digital);
    assert_eq!(
        caps.screen_size,
        Some(ScreenSize::Physical {
            width_cm: 111,
            height_cm: 62
        })
    );
    assert_eq!(caps.preferred_image_size_mm, Some((1872, 1053)));
    assert_eq!(caps.min_v_rate, Some(24));
    assert_eq!(caps.max_v_rate, Some(75));
}

#[test]
fn samsung_sam_01_supported_modes() {
    let bytes = load("testdata/valid/samsung_sam_01.bin");
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap();
    let caps = capabilities_from_edid(&parsed, &library);

    for (width, height) in [(4096, 2160), (3840, 2160), (1920, 1080)] {
        assert!(
            caps.supported_modes().iter().any(|m| m.width == width
                && m.height == height
                && m.refresh_rate == Some(RefreshRate::integral(60))),
            "{width}x{height} at 60 Hz"
        );
    }
}
