//! The corpus run for display-types' mode → VIC lookup: every timing of the fixtures in
//! `testdata` through `mode_to_vic`, against VICs written here by hand.
//!
//! The expected values are the CTA numbering as the survey recorded it (1080p60 is VIC 16,
//! 1080i50 is 20, 720p50 is 19, the 720 × 480 and 720 × 576 pairs are 2 and 3, 17 and 18;
//! a 16:9 timing's 64:27 sibling is its pair, as the hand-written list in display-types' tests has it),
//! not the lookup's own output. Panel timings (2560 × 1440, 1360 × 768, a 1080p panel's
//! 144 Hz) are no VIC's. The descriptors are listed in full: a fixture that gains one fails
//! until it is written down here.

use display_types::ModeSource;
use display_types::cea861::{NoVic, VicMatch, mode_to_vic};
use piaf::{DisplayCapabilities, ExtensionLibrary, VideoMode, capabilities_from_edid, parse_edid};

fn caps(path: &str) -> DisplayCapabilities {
    let bytes =
        std::fs::read(format!("testdata/{path}.bin")).unwrap_or_else(|e| panic!("{path}: {e}"));
    let library = ExtensionLibrary::with_standard_handlers();
    let parsed = parse_edid(&bytes, &library).unwrap_or_else(|e| panic!("{path}: {e:?}"));
    capabilities_from_edid(&parsed, &library)
}

/// What a timing is expected to be.
#[derive(Debug, Clone, Copy)]
enum Expect {
    /// This VIC, with this other member of its aspect pair.
    Vic(u8, Option<u8>),
    /// No VIC's timing.
    NotCta,
}

fn check(what: &str, mode: &VideoMode, expect: Expect) {
    let got = mode_to_vic(mode);
    match (expect, &got) {
        (Expect::Vic(vic, pair), Ok(m)) => {
            assert_eq!((m.vic, m.pair), (vic, pair), "{what}: {mode:?}");
        }
        (Expect::NotCta, Err(NoVic::NotACtaTiming { .. })) => {}
        _ => panic!("{what}: expected {expect:?}, got {got:?}"),
    }
}

/// The descriptor modes of `caps` in `(block, index)` order: base block and CTA extension
/// descriptors, not DisplayID's timings.
fn descriptor_modes(caps: &DisplayCapabilities) -> Vec<((u8, u8), &VideoMode)> {
    let mut out: Vec<_> = caps
        .supported_modes()
        .iter()
        .filter_map(|m| match m.source {
            Some(ModeSource::Dtd { block, index, .. }) => Some(((block, index), m)),
            _ => None,
        })
        .collect();
    out.sort_by_key(|(key, _)| *key);
    out
}

/// Every descriptor of the fixture has exactly one expectation, and meets it.
fn check_descriptors(path: &str, expected: &[((u8, u8), Expect)]) {
    let caps = caps(path);
    let modes = descriptor_modes(&caps);
    let keys: Vec<_> = modes.iter().map(|(key, _)| *key).collect();
    let wanted: Vec<_> = expected.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, wanted, "{path}: the descriptors the fixture has");
    for ((key, mode), (_, expect)) in modes.iter().zip(expected) {
        check(&format!("{path} descriptor {key:?}"), mode, *expect);
    }
}

use Expect::{NotCta, Vic};

#[test]
fn a_4k_television_descriptor_is_vic_97_and_a_1440p_panel_timing_is_none() {
    check_descriptors(
        "edge/lg_tv_sscr2_gsm",
        // 3840 x 2160 @ 60 (297 MHz class), then 2560 x 1440 @ 119.99.
        &[((0, 0), Vic(97, Some(107))), ((0, 1), NotCta)],
    );
}

#[test]
fn a_panels_descriptors_are_no_cta_timing() {
    // An eDP panel's 1080p at 144 and at a low-power rate: the nearest VIC is 16 and the
    // timing is not its.
    check_descriptors("valid/auo_978f_auo", &[((0, 0), NotCta), ((0, 1), NotCta)]);
    check_descriptors(
        "valid/lg_ultragear_gsm",
        &[((0, 0), NotCta), ((1, 0), NotCta), ((1, 1), NotCta)],
    );
}

#[test]
fn a_televisions_progressive_and_interlaced_descriptors_are_their_vics() {
    check_descriptors(
        "valid/philips_ftv_phl",
        &[
            ((0, 0), Vic(16, Some(76))), // 1920 x 1080p @ 60
            ((0, 1), NotCta),            // 1360 x 768 @ 60
            ((1, 0), Vic(31, Some(75))), // 1920 x 1080p @ 50
            ((1, 1), Vic(32, Some(72))), // 1920 x 1080p @ 24
            ((1, 2), Vic(20, None)),     // 1920 x 1080i @ 50
            ((1, 3), Vic(19, Some(68))), // 1280 x 720p @ 50
        ],
    );
}

#[test]
fn a_monitors_standard_definition_descriptors_name_the_lower_member_of_their_pair() {
    // 720 x 480p @ 59.94 and 720 x 576p @ 50 state no aspect: the 4:3 member by default,
    // with the 16:9 member as its pair.
    let caps = caps("valid/phl_275e1_phl");
    check_descriptors(
        "valid/phl_275e1_phl",
        &[
            ((0, 0), NotCta),            // 2560 x 1440 @ 60
            ((0, 1), NotCta),            // 2560 x 1440 @ 75.0 reduced blanking
            ((1, 0), Vic(16, Some(76))), // 1920 x 1080p @ 60
            ((1, 1), Vic(2, Some(3))),   // 720 x 480p @ 59.94
            ((1, 2), Vic(17, Some(18))), // 720 x 576p @ 50
            ((1, 3), NotCta),            // a 1280 x 1440 half of a split display
        ],
    );
    // The aspect is not known: the lookup said so.
    for (key, mode) in descriptor_modes(&caps) {
        if matches!(key, (1, 1) | (1, 2)) {
            let m: VicMatch = mode_to_vic(mode).unwrap();
            assert!(!m.aspect_known, "{key:?}");
        }
    }
}

#[test]
fn the_qemu_monitors_have_only_displayid_timings_and_those_are_no_vic() {
    for path in [
        "valid/qemu_monitor_rht_2160x3840",
        "valid/qemu_monitor_rht_5120x1440",
        "valid/qemu_monitor_rht_7680x4320",
    ] {
        check_descriptors(path, &[]);
        let caps = caps(path);
        let displayid: Vec<_> = caps
            .supported_modes()
            .iter()
            .filter(|m| matches!(m.source, Some(ModeSource::DisplayId { .. })))
            .collect();
        assert_eq!(displayid.len(), 1, "{path}");
        check(path, displayid[0], NotCta);
    }
}

#[test]
fn a_standard_timing_that_is_a_cta_timing_is_its_vic() {
    // 640 x 480 @ 60 (VIC 1), 1280 x 720 @ 60 (VIC 4) and 1920 x 1080 @ 60 (VIC 16) are in
    // DMT too, and a standard timing or an established timing for them is the same timing.
    let caps = caps("valid/lg_ultragear_gsm");
    let by = |w: u16, h: u16| {
        caps.supported_modes()
            .iter()
            .find(|m| {
                m.width == w
                    && m.height == h
                    && matches!(
                        m.source,
                        Some(ModeSource::Standard { .. } | ModeSource::Established { .. })
                    )
            })
            .unwrap_or_else(|| panic!("{w}x{h}"))
    };
    check("1280 x 720", by(1280, 720), Vic(4, Some(69)));
    check("1920 x 1080", by(1920, 1080), Vic(16, Some(76)));
    check("640 x 480", by(640, 480), Vic(1, None));
    // And the others there are not: 1680 x 1050 and 1280 x 1024 are no VIC's.
    check("1680 x 1050", by(1680, 1050), NotCta);
    check("1280 x 1024", by(1280, 1024), NotCta);
}

#[test]
fn every_short_video_descriptor_is_its_own_vic() {
    // A mode that carries its VIC is that VIC, wherever the table's timing agrees: the
    // lookup's first step. Every fixture's SVDs, 4K and standard definition included.
    let mut seen = 0;
    for path in [
        "edge/lg_tv_sscr2_gsm",
        "valid/lg_ultragear_gsm",
        "valid/philips_ftv_phl",
        "valid/phl_275e1_phl",
        "valid/qemu_monitor_rht_2160x3840",
        "valid/qemu_monitor_rht_5120x1440",
        "valid/qemu_monitor_rht_7680x4320",
    ] {
        let caps = caps(path);
        for mode in caps.supported_modes() {
            let Some(ModeSource::Svd { vic, .. }) = mode.source else {
                continue;
            };
            let m = mode_to_vic(mode).unwrap_or_else(|e| panic!("{path} VIC {vic:?}: {e:?}"));
            assert_eq!(u16::from(m.vic), vic.get(), "{path}: {mode:?}");
            seen += 1;
        }
    }
    // Counted by hand from the fixtures: 29 + 13 + 14 + 11 + 3 x 6.
    assert_eq!(seen, 85, "short video descriptors");
}
