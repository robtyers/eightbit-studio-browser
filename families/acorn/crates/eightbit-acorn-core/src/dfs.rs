//! Acorn DFS SSD encoding, catalogue inspection and exact-byte extraction.
use eightbit_source_core::{Result, digest, error};
use serde::Serialize;

#[cfg(test)]
mod working_tests;

pub const IMAGE_SIZE: usize = 80 * 10 * 256;
pub const MAX_CATALOGUE_ENTRIES: usize = 31;
const SECTOR_SIZE: usize = 256;
const SECTORS: u16 = 800;
const BASIC_BOOT: &[u8] = b"MODE 7\rCHAIN \"PROGRAM\"\r";
const ASSEMBLY_BOOT: &[u8] = b"MODE 7\r*RUN PROGRAM\r";

/// The bounded catalogue of one exact, validated SSD revision.
#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    pub schema_version: u32,
    pub sha256: String,
    pub title: String,
    pub boot_option: u8,
    pub sequence: u8,
    pub entries: Vec<CatalogueEntry>,
}

/// Directory and name are DFS metadata. The caller must not use them as paths.
/// Addresses preserve the 18 catalogue bits without interpreting a Tube address.
#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueEntry {
    pub index: u8,
    pub name: String,
    pub directory: char,
    pub locked: bool,
    pub load_address: u32,
    pub execution_address: u32,
    pub length: u32,
    pub start_sector: u16,
}

/// Decode only the original Acorn single-sided 80-track catalogue layout.
/// Nonempty files must be disjoint and catalogue entries use descending sectors.
pub fn catalogue(image: &[u8]) -> Result<Catalogue> {
    if image.len() != IMAGE_SIZE {
        return Err(catalogue_error());
    }
    let names = &image[..SECTOR_SIZE];
    let details = &image[SECTOR_SIZE..2 * SECTOR_SIZE];
    let layout = details[6];
    let count_bytes = usize::from(details[5]);
    if layout & 0xcc != 0
        || u16::from_be_bytes([layout & 3, details[7]]) != SECTORS
        || count_bytes % 8 != 0
        || count_bytes / 8 > MAX_CATALOGUE_ENTRIES
    {
        return Err(catalogue_error());
    }
    let title = names[..8]
        .iter()
        .chain(&details[..4])
        .map(|&byte| match byte {
            0 => Ok(' '),
            b' '..=b'~' => Ok(char::from(byte)),
            _ => Err(catalogue_error()),
        })
        .collect::<Result<String>>()?;
    let mut entries: Vec<CatalogueEntry> = Vec::with_capacity(count_bytes / 8);
    let mut upper_sector = u32::from(SECTORS);
    for (index, offset) in (8..8 + count_bytes).step_by(8).enumerate() {
        let meta = &details[offset..offset + 8];
        let raw_name = &names[offset..offset + 7];
        let flags = names[offset + 7];
        let directory = flags & 0x7f;
        if !directory.is_ascii_graphic() || !raw_name.iter().all(|b| matches!(b, b' '..=b'~')) {
            return Err(catalogue_error());
        }
        let name = str::from_utf8(raw_name)
            .map_err(|_| catalogue_error())?
            .trim_end_matches(' ');
        if name.trim_start_matches(' ').is_empty()
            || entries.iter().any(|existing| {
                existing
                    .directory
                    .eq_ignore_ascii_case(&char::from(directory))
                    && existing.name.eq_ignore_ascii_case(name)
            })
        {
            return Err(catalogue_error());
        }
        let start_sector = u16::from_be_bytes([meta[6] & 3, meta[7]]);
        let length = catalogue_value(meta, 4, 4);
        let start = u32::from(start_sector);
        let end = start + length.div_ceil(256);
        if start < 2 || end > upper_sector {
            return Err(catalogue_error());
        }
        upper_sector = start;
        entries.push(CatalogueEntry {
            index: u8::try_from(index).map_err(|_| catalogue_error())?,
            name: name.into(),
            directory: char::from(directory),
            locked: flags & 0x80 != 0,
            load_address: catalogue_value(meta, 0, 2),
            execution_address: catalogue_value(meta, 2, 6),
            length,
            start_sector,
        });
    }
    Ok(Catalogue {
        schema_version: 1,
        sha256: digest(image),
        title: title.trim_end_matches(' ').into(),
        boot_option: (layout >> 4) & 3,
        sequence: details[4],
        entries,
    })
}

/// Return the exact file bytes from the image and catalogue revision selected.
pub fn extract<'a>(image: &'a [u8], expected_sha256: &str, index: u8) -> Result<&'a [u8]> {
    let catalogue = catalogue(image)?;
    if catalogue.sha256 != expected_sha256 {
        return Err(error("DBBC105", "BBC disc changed; refresh its catalogue"));
    }
    let entry = catalogue
        .entries
        .get(usize::from(index))
        .ok_or_else(|| error("DBBC105", "Choose a file in the BBC disc catalogue"))?;
    let start = usize::from(entry.start_sector) * SECTOR_SIZE;
    let length = usize::try_from(entry.length).map_err(|_| catalogue_error())?;
    image.get(start..start + length).ok_or_else(catalogue_error)
}

fn catalogue_value(details: &[u8], offset: usize, shift: u32) -> u32 {
    u32::from(u16::from_le_bytes([details[offset], details[offset + 1]]))
        | (u32::from((details[6] >> shift) & 3) << 16)
}

fn catalogue_error() -> eightbit_source_core::Error {
    error(
        "DBBC104",
        "Choose a valid 80-track, single-sided BBC DFS disc",
    )
}

/// Recover source only from the exact Studio BASIC disc subset.
pub fn recover_basic(image: &[u8]) -> Result<String> {
    let invalid = || {
        error(
            "DBBC103",
            "Choose a BASIC SSD generated by Eightbit Studio for BBC Model B",
        )
    };
    let (program, assembly) = generated_program(image).ok_or_else(invalid)?;
    if assembly {
        return Err(invalid());
    }
    crate::basic::decompile(program)
}

/// Admit only the exact generated catalogue, boot script and padding. Both
/// source routes use this layout; arbitrary disc ingestion stays separate.
pub(crate) fn generated_program(image: &[u8]) -> Option<(&[u8], bool)> {
    if image.len() != IMAGE_SIZE {
        return None;
    }
    let length = usize::from(u16::from_le_bytes([image[268], image[269]]))
        | (usize::from((image[270] >> 4) & 3) << 16);
    if length == 0 || length > crate::PROGRAM_LIMIT {
        return None;
    }
    let program = &image[768..768 + length];
    let assembly = image[512..].starts_with(ASSEMBLY_BOOT);
    let expected = package(program, assembly).ok()?;
    (expected == image).then_some((program, assembly))
}

pub fn package(program: &[u8], assembly: bool) -> Result<Vec<u8>> {
    if program.is_empty() || program.len() > crate::PROGRAM_LIMIT {
        return Err(error(
            "DBBC102",
            "Programme exceeds the supported BBC memory range",
        ));
    }
    let boot = if assembly { ASSEMBLY_BOOT } else { BASIC_BOOT };
    let mut image = vec![0; IMAGE_SIZE];
    image[..8].copy_from_slice(b"EIGHTBIT");
    image[256..260].copy_from_slice(b"BBC ");
    image[261] = 16; // Two catalogue entries.
    image[262] = 0x33; // *OPT 4,3 (EXEC), plus the high bits of 800 sectors.
    image[263] = 0x20;
    // DFS catalogue entries descend by start sector; no image input is accepted.
    entry(
        &mut image,
        8,
        *b"PROGRAM",
        3,
        program,
        u32::from(crate::ORIGIN),
    )?;
    entry(&mut image, 16, *b"!BOOT  ", 2, boot, 0)?;
    Ok(image)
}
fn entry(
    image: &mut [u8],
    index: usize,
    name: [u8; 7],
    sector: u16,
    bytes: &[u8],
    address: u32,
) -> Result<()> {
    let length = u32::try_from(bytes.len()).map_err(|_| error("DBBC102", "DFS length overflow"))?;
    let start = usize::from(sector) * 256;
    let destination = image
        .get_mut(start..start + bytes.len())
        .ok_or_else(|| error("DBBC102", "DFS disc is full"))?;
    destination.copy_from_slice(bytes);
    image[index..index + 7].copy_from_slice(&name);
    image[index + 7] = b'$';
    let meta = 256 + index;
    image[meta..meta + 2].copy_from_slice(&address.to_le_bytes()[..2]);
    image[meta + 2..meta + 4].copy_from_slice(&address.to_le_bytes()[..2]);
    image[meta + 4..meta + 6].copy_from_slice(&length.to_le_bytes()[..2]);
    image[meta + 6] = u8::try_from(
        (u32::from(sector) >> 8)
            | ((address >> 16) << 2)
            | ((length >> 16) << 4)
            | ((address >> 16) << 6),
    )
    .map_err(|_| error("DBBC102", "DFS catalogue address overflow"))?;
    image[meta + 7] = sector.to_le_bytes()[0];
    Ok(())
}

#[cfg(test)]
mod portable_tests {
    use super::*;

    #[test]
    fn catalogue_and_extraction_keep_legacy_payloads_and_revision_bounds() {
        let image = package(&[0xa9, 42, 0x60], true).unwrap();
        let parsed = catalogue(&image).unwrap();
        assert_eq!(parsed.title, "EIGHTBITBBC");
        assert_eq!(parsed.boot_option, 3);
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].name, "PROGRAM");
        assert_eq!(parsed.entries[0].directory, '$');
        assert_eq!(parsed.entries[0].load_address, 0x1900);
        assert_eq!(parsed.entries[0].start_sector, 3);
        assert_eq!(
            extract(&image, &parsed.sha256, 0).unwrap(),
            [0xa9, 42, 0x60]
        );
        assert_eq!(extract(&image, &parsed.sha256, 1).unwrap(), ASSEMBLY_BOOT);
        assert!(extract(&image, &parsed.sha256, 2).is_err());

        let mut changed = image.clone();
        changed[15] |= 0x80;
        changed[270] |= 0xc4;
        let updated = catalogue(&changed).unwrap();
        assert!(updated.entries[0].locked);
        assert_eq!(updated.entries[0].load_address, 0x1_1900);
        assert_eq!(updated.entries[0].execution_address, 0x3_1900);
        assert_eq!(
            extract(&changed, &parsed.sha256, 0).unwrap_err().code,
            "DBBC105"
        );
        assert_eq!(
            extract(&changed, &updated.sha256, 0).unwrap(),
            [0xa9, 42, 0x60]
        );
    }

    #[test]
    fn catalogue_rejects_bad_geometry_names_duplicates_and_overlapping_extents() {
        let image = package(&[0; 257], false).unwrap();
        assert!(catalogue(&image[..IMAGE_SIZE - 1]).is_err());
        for edits in [
            &[(261, 15)][..],       // catalogue size must be a multiple of eight
            &[(262, 0x34)],         // unsupported volume flags / sector count
            &[(271, 1)],            // extent in the catalogue
            &[(271, 2)],            // overlapping files
            &[(270, 3), (271, 31)], // multi-sector extent past the end
            &[(8, 0xff)],           // non-printable file name
            &[(15, 0x00)],          // invalid directory
        ] {
            let mut malformed = image.clone();
            for &(offset, value) in edits {
                malformed[offset] = value;
            }
            assert_eq!(catalogue(&malformed).unwrap_err().code, "DBBC104");
        }
        let mut duplicate = image;
        duplicate[16..23].copy_from_slice(b"program");
        assert!(catalogue(&duplicate).is_err());
    }

    #[test]
    fn disc_recovery_rejects_assembly_extra_content_and_corrupt_catalogues() {
        let source = crate::PROFILES[0].basic_template;
        let bytes = crate::basic::compile(source).unwrap();
        let image = package(&bytes, false).unwrap();
        assert_eq!(recover_basic(&image).unwrap(), source);
        assert!(recover_basic(&package(&bytes, true).unwrap()).is_err());
        for offset in [0, 8, 15, 261, 262, 263, 264, 268, 270, 271, IMAGE_SIZE - 1] {
            let mut bad = image.clone();
            bad[offset] ^= 1;
            assert!(recover_basic(&bad).is_err());
        }
        for size in [0, 512, IMAGE_SIZE - 1] {
            assert!(recover_basic(&image[..size]).is_err());
        }
    }
}
