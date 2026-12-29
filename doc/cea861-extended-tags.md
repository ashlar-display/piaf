# CEA-861 / CTA-861 Extended Tag Codes

The assignments are those three independent implementations read: edid-decode (v4l-utils
`d2e8924`, `utils/edid-decode/parse-cta-block.cpp:2850`–`:2878`), libdisplay-info (`548330b`,
`cta.c:2468`–`:2577`) and NVIDIA's open-gpu-kernel-modules (`a4b95f6`,
`src/common/modeset/timing/nvtiming.h:484`–`:519`); Linux (`4dce97c`,
`drivers/gpu/drm/drm_edid.c:4213`–`:4219`) names the tags it decodes. They agree on every
tag below except where the table says otherwise.

Extended tag data blocks use outer CTA tag `0x07`, with the first payload byte as the extended tag code. Max 30 payload bytes (after the outer length byte).

## Tag assignments

| Extended Tag | Block | Status |
|---|---|---|
| `0x00` | Video Capability Data Block (VCDB) | ✓ implemented |
| `0x01` | Vendor-Specific Video Data Block (VSVDB) | ✓ implemented (`VendorSpecificBlock`) |
| `0x02` | VESA Display Device Data Block (DDDB) | ✓ implemented |
| `0x03` | VESA Video Timing Block Extension (named by edid-decode only; see below) | ✓ implemented |
| `0x04` | Reserved for HDMI Video Data Block (HDMI Forum) | — reserved, no public structure |
| `0x05` | Colorimetry Data Block (CDB) | ✓ implemented |
| `0x06` | HDR Static Metadata Data Block | ✓ implemented |
| `0x07` | HDR Dynamic Metadata Data Block | ✓ implemented |
| `0x08` | Native Video Resolution Data Block (NVRDB) | — not decoded |
| `0x09`–`0x0C` | Reserved for video-related blocks | — reserved |
| `0x0D` | Video Format Preference Data Block (VFPDB) | ✓ implemented |
| `0x0E` | YCbCr 4:2:0 Video Data Block (Y420VDB) | ✓ implemented |
| `0x0F` | YCbCr 4:2:0 Capability Map Data Block (Y420CMDB) | ✓ implemented |
| `0x10` | Reserved for CTA Miscellaneous Audio Fields (MAF) | — reserved |
| `0x11` | Vendor-Specific Audio Data Block (VSADB) | ✓ implemented |
| `0x12` | HDMI Audio Data Block | ✓ implemented |
| `0x13` | Room Configuration Data Block (RCDB) | ✓ implemented |
| `0x14` | Speaker Location Data Block (SLDB) | ✓ implemented |
| `0x15`–`0x1F` | Reserved for audio-related blocks | — reserved |
| `0x20` | InfoFrame Data Block (IFDB) | ✓ implemented |
| `0x21` | Product Information Data Block in edid-decode (`:2870`); reserved in NVIDIA (`nvtiming.h:506`) and libdisplay-info | — not decoded |
| `0x22` | DisplayID Type VII Video Timing Data Block (T7VTDB) | ✓ implemented (`T7VtdbBlock`) |
| `0x23` | DisplayID Type VIII Video Timing Data Block (T8VTDB) | ✓ implemented (`T8VtdbBlock`) |
| `0x24`–`0x29` | Reserved | — reserved |
| `0x2A` | DisplayID Type X Video Timing Data Block (T10VTDB) | ✓ implemented (`T10VtdbBlock`) |
| `0x2B`–`0x77` | Reserved | — reserved |
| `0x78` | HDMI Forum EDID Extension Override Data Block | ✓ implemented (`hf_eeodb_extension_count`) |
| `0x79` | HDMI Forum Sink Capability Data Block (HF-SCDB) | ✓ implemented (`HdmiForumSinkCap`) |
| `0x7A` | HDMI Forum Source-Based Tone Mapping Data Block in edid-decode (`:2878`); reserved for HDMI in NVIDIA (`nvtiming.h:516`) and libdisplay-info | — not decoded |
| `0x7B`–`0x7F` | Reserved for HDMI | — reserved |
| `0x80`–`0xFF` | Reserved | — reserved |

## Block structures

### VSVDB — Vendor-Specific Video Data Block (`0x01`)

The OUI is read least significant byte first, as edid-decode (`edid-decode.cpp:861`, from
`parse-cta-block.cpp:2900`), libdisplay-info (`cta.c:2364`) and NVIDIA
(`nvt_edidext_861.c:1999`–`:2001`) read it.

```
Byte 1:  Tag Code (0x07) | Length L
Byte 2:  Extended Tag Code (0x01)
Byte 3:  OUI byte 0 (LSB)
Byte 4:  OUI byte 1
Byte 5:  OUI byte 2 (MSB)
Byte 6…L+1: Vendor-specific payload (L-4 bytes)
```

- Minimum length: 4 bytes after extended tag (3 OUI + at least 0 payload).
- A sink may include multiple VSVDBs (different OUIs).
- Payload interpretation is vendor-defined. Well-known OUIs include Dolby Vision (`0x00D046`).

### VESA Video Timing Block Extension (`0x03`)

edid-decode names the tag "VESA Video Timing Block Extension" (`parse-cta-block.cpp:2853`) but
has no parser for it; libdisplay-info treats it as reserved (its `default` case), NVIDIA as
"Reserved for VESA Video Data BLock" (`nvtiming.h:487`), and Linux does not name it. VESA's
VTB-EXT Standard (Release A, §2.2) defines a 128-byte EDID extension block with tag `10h`,
not a CTA data block. piaf reads a `0x03` payload with the VTB-EXT layout (a version byte,
the counts of Detailed Timing Blocks, CVT codes and Standard Timings, then those timings);
no public source describes this block, and the implementations above decode none of it.

### VSADB — Vendor-Specific Audio Data Block (`0x11`)

One implementation reads this block's OUI, edid-decode, as the VSVDB's
(`parse-cta-block.cpp:2897`–`:2900`); libdisplay-info rejects the block (`cta.c:2573`) and
NVIDIA names only its tag (`nvtiming.h:499`). piaf reads it as edid-decode does.

```
Byte 1:  Tag Code (0x07) | Length L
Byte 2:  Extended Tag Code (0x11)
Byte 3:  OUI byte 0 (LSB)
Byte 4:  OUI byte 1
Byte 5:  OUI byte 2 (MSB)
Byte 6…L+1: Vendor-specific payload (L-4 bytes)
```

Identical structure to VSVDB; semantics are audio-capability-related rather than video.

### DisplayID Type VII (`0x22`)

DisplayID 2.1a §4.3.1's Type VII Detailed Timing Data Block inside a CTA data block, without
its payload-length byte (§4.3.1): a revision byte, then one 20-byte descriptor, as edid-decode
(`parse-cta-block.cpp:2652`–`:2662`), libdisplay-info (`cta.c:1937`, `:1943`) and NVIDIA
(`nvt_edidext_861.c:2066`–`:2068`) read it. A descriptor of 20 + M bytes (M in bits 6:4 of
the revision byte), which DisplayID tells sources to accommodate, is read for its first 20
as edid-decode reads it (`:2656`); libdisplay-info (`cta.c:1949`) and NVIDIA (`:2068`) take
M = 0 only. Pixel clock in kHz (24-bit LE); 16-bit H/V fields. Byte 3 bit 7 of the descriptor is
"YCC 420 Support" from DisplayID block revision 2 (§4.3.1, Table 4-18) and "Preferred Detailed
Timing" below it; the CTA block's own revision (bits 2:0 of its first byte) does not say
which, and the implementations disagree:
edid-decode (`parse-cta-block.cpp:2662`, decoding with revision 2) reads 4:2:0, NVIDIA
(`nvt_edidext_861.c:4006`) reads 4:2:0 only above a pixel clock of 590,000 kHz, libdisplay-info
(`cta.c:1956`, `:1975`) preferred. piaf reads 4:2:0 and sets the mode's `y420`; the
`t7vtdb_bit_7` setting reads preferred instead (the block's source goes in
`displayid_preferred`, no `y420`), or NVIDIA's `Ycbcr420AboveMinimumPixelClock`. Implemented
as `T7VtdbBlock`.

### DisplayID Type VIII (`0x23`)

DisplayID 2.1a §4.3.2's Type VIII Enumerated Timing Code Data Block inside a CTA data
block, without its payload-length byte: a list of timing codes, 1 byte each when TCS=0 and
2 bytes when TCS=1 (edid-decode `parse-cta-block.cpp:2673`, `:2693`–`:2696`). DisplayID
defines DMT, CTA VIC and HDMI VIC code types; inside a CTA block edid-decode (`:2682`–`:2685`)
and NVIDIA (`nvt_edidext_861.c:4052`–`:4055`) read DMT codes (`Code_Type = 0x00`) only, and so
does piaf. A 1-byte code is a DMT ID in both. What a 2-byte code is differs:

- edid-decode looks it up as a DMT ID through `find_dmt_id(unsigned char)`, so by its first
  (low) byte only (`parse-displayid-block.cpp:549`, `parse-base-block.cpp:335`).
- NVIDIA reads it as a Standard Timing 2-byte code (DMT 1.13 Table 2-1; the E-EDID encoding:
  width in the low byte, aspect ratio and refresh in the high), and looks the timing up in DMT
  (`nvt_displayid20.c:1739`–`:1745`, `nvt_dmt.c:192`–`:225`).
- piaf reads it as a 16-bit DMT ID, least significant byte first.

DisplayID 2.1a §4.3.2 says only that a DMT timing code may be 2 bytes. Implemented as
`T8VtdbBlock` with a built-in lookup table for DMT IDs 0x01–0x58.

### DisplayID Type X (`0x2A`)

DisplayID 2.1a §4.3.4's Type X Formula-based Timing Data Block inside a CTA data block,
without its payload-length byte: CVT formula-based timing descriptors of 6–8 bytes each
(size = 6 + M, where M = bits[6:4] of the `rev` byte), as edid-decode reads them
(`parse-cta-block.cpp:2709`). NVIDIA reads 6- and 7-byte descriptors only
(`nvt_edidext_861.c:2115`, `:2124`); piaf follows DisplayID and edid-decode. Per
descriptor:

```
[0]     flags: YCC420[7] | Stereo[6:5] | VR_HB[4] | EVS[3] | Formula[2:0]
[1..2]  Horizontal active − 1 (LE u16)
[3..4]  Vertical active − 1 (LE u16)
[5]     Refresh rate LSB (stored − 1)
[6]     (M≥1) bits[1:0] = refresh rate high 2 bits; bits[7:2] = CVT controls
[7]     (M=2) Alt_Min_VBlank and reserved
```

Full refresh Hz = `(x[5] | ((x[6] & 0x03) << 8)) + 1`. Implemented as `T10VtdbBlock`
containing a `Vec<T10VtdbEntry>`. M > 2 is invalid and returns `None`.

### HDMI Forum EDID Extension Override Data Block (`0x78`)

Source: structure reconstructed from Linux kernel `drm_edid.c` and edid-decode.

```
Byte 1:  Tag Code (0x07) | Length = 2
Byte 2:  Extended Tag Code (0x78)
Byte 3:  EDID Extension Block Count (override value; 0 = invalid)
```

Must be the **first data block** in Block 1 (the first CTA-861 extension). Overrides the
1-byte extension count in the base EDID header for HDMI 2.1 sinks whose full E-EDID
exceeds what the base EDID byte can represent. Counts only there, at bytes 4–6 of a
CTA-861 revision 3 block, as Linux and Amlogic read it (`piaf::hf_eeodb_extension_count`);
one elsewhere declares nothing and is reported as `EdidWarning::HfEeodbMisplaced`. `parse_edid` sizes the EDID by it
(`piaf::ExtensionCount`), and it is exposed as
`Cea861Capabilities::hf_eeodb_extension_count: Option<u8>`.

### HDMI Forum Sink Capability Data Block (`0x79`)

Source: structure reconstructed from Linux kernel `drm_edid.c`, edid-decode, and
libdisplay-info.

```
Byte 1:  Tag Code (0x07) | Length
Byte 2:  Extended Tag Code (0x79)
Byte 3:  Reserved = 0x00
Byte 4:  Reserved = 0x00
  -- SCDS (Sink Capability Data Structure) --
Byte 5:  Version (expected 1)
Byte 6:  Max_TMDS_Character_Rate / 5  (MHz; 0 → ≤340 MHz)
Byte 7:  SCDC_Present[7] | RR_Capable[6] | Cable_Status[5] | CCBPCI[4]
         | LTE_340Scramble[3] | Independent_View[2] | Dual_View[1] | OSD_Disparity[0]
Byte 8:  Max_FRL_Rate[7:4] | UHD_VIC[3] | DC_48b_420[2] | DC_36b_420[1] | DC_30b_420[0]
  -- optional extended section (bytes 9–11) --
Byte 9:  FAPA_End_Ext[7] | QMS[6] | M_Delta[5] | CinemaVRR[4](deprecated)
         | Neg_MVRR[3] | FVA[2] | ALLM[1] | FAPA_Start[0]
Byte 10: VRRmax[9:8][7:6] | VRRmin[5:0]
Byte 11: VRRmax[7:0]
  -- optional DSC section (bytes 12–14) --
Byte 12: DSC_1p2[7] | DSC_Native_420[6] | QMS_TFRmax[5] | QMS_TFRmin[4]
         | DSC_All_BPC[3] | DSC_16bpc[2] | DSC_12bpc[1] | DSC_10bpc[0]
Byte 13: DSC_Max_FRL_Rate[7:4] | DSC_MaxSlices[3:0]
Byte 14: Reserved[7:6] | DSC_MaxTotalChunkBytes[5:0]  (1024×(1+field); 0=not reported)
```

Exposed as `Cea861Capabilities::hf_scdb: Option<HdmiForumSinkCap>` with nested
`HdmiForumDsc` for the DSC section. Enums: `HdmiForumFrl` (Max_FRL_Rate values),
`HdmiDscMaxSlices` (DSC slice count levels).
