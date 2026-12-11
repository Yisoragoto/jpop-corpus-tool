use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

// Version 1: magic, entry count (u32 LE), then path length (u16 LE), UTF-8
// relative path, payload size (u64 LE), payload and SHA-256 for each entry.
const MAGIC: &[u8] = b"JPOP-CORPUS-PACKAGE\x00\x01";
const MAX_PATH_BYTES: usize = 4096;
pub(super) const DIRECTORIES: &[&str] = &["raw", "metadata", "fonts", "sudachi"];
pub(super) const DATABASE: &str = "corpus.db";
pub(super) const DICTIONARY: &str = "dictionaries.db";
pub(super) const LYRIC_PREFERENCES: &str = "lyric-sources.json";

pub(super) type Entries = BTreeMap<String, PathBuf>;

pub(super) fn safe_path(path: &str) -> bool {
    fn portable_component(part: &str) -> bool {
        let stem = part.split('.').next().unwrap_or_default().to_ascii_uppercase();
        let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || (stem.starts_with("COM") || stem.starts_with("LPT"))
                && matches!(&stem[3..], "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³");
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part.chars().any(|c| c.is_control() || "<>:\"\\|?*".contains(c))
            && !device
    }

    if path.is_empty() || path.len() > MAX_PATH_BYTES || !path.split('/').all(portable_component) {
        return false;
    }
    match path.split_once('/') {
        Some((dir, _)) => DIRECTORIES.contains(&dir),
        None => [DATABASE, DICTIONARY, LYRIC_PREFERENCES].contains(&path),
    }
}

pub(super) fn write(output: File, entries: &Entries) -> Result<()> {
    let mut output = BufWriter::new(output);
    output.write_all(MAGIC)?;
    output.write_all(&u32::try_from(entries.len())?.to_le_bytes())?;
    for (name, path) in entries {
        ensure!(safe_path(name), "Unsupported package path: {name}");
        let file = File::open(path).with_context(|| format!("Open {}", path.display()))?;
        let original = file.metadata()?;
        output.write_all(&u16::try_from(name.len())?.to_le_bytes())?;
        output.write_all(name.as_bytes())?;
        output.write_all(&original.len().to_le_bytes())?;
        let mut input = (&file).take(original.len());
        let digest = copy_and_hash(&mut input, &mut output, name.as_bytes())?;
        let after = file.metadata()?;
        ensure!(
            input.limit() == 0 && original.len() == after.len() && original.modified()? == after.modified()?,
            "File changed during export: {}",
            path.display()
        );
        output.write_all(&digest)?;
    }
    output.flush()?;
    output.get_ref().sync_all()?;
    Ok(())
}

pub(super) fn extract(package: &Path, target: &Path) -> Result<BTreeSet<String>> {
    let file = File::open(package)?;
    let size = file.metadata()?.len();
    let mut input = BufReader::new(file);
    let mut magic = vec![0; MAGIC.len()];
    input.read_exact(&mut magic)?;
    ensure!(magic.as_slice() == MAGIC, "Unsupported JPOP Corpus package");
    let count = u32::from_le_bytes(read_array(&mut input)?);
    let mut remaining = size.saturating_sub(MAGIC.len() as u64 + 4);
    let mut names = BTreeSet::new();
    for _ in 0..count {
        let length = usize::from(u16::from_le_bytes(read_array(&mut input)?));
        ensure!((1..=MAX_PATH_BYTES).contains(&length), "Invalid package path length");
        let mut name = vec![0; length];
        input.read_exact(&mut name)?;
        let name = String::from_utf8(name)?;
        let bytes = u64::from_le_bytes(read_array(&mut input)?);
        let overhead = 42 + length as u64;
        ensure!(remaining >= overhead && bytes <= remaining - overhead, "Truncated package");
        remaining -= overhead + bytes;
        ensure!(safe_path(&name), "Invalid package path: {name}");
        ensure!(!names.contains(&name), "Duplicate package path: {name}");
        let path = target.join(&name);
        fs::create_dir_all(path.parent().context("Package path has no parent")?)?;
        let mut output = File::options().write(true).create_new(true).open(&path)?;
        let mut payload = (&mut input).take(bytes);
        let actual = copy_and_hash(&mut payload, &mut output, name.as_bytes())?;
        ensure!(payload.limit() == 0, "Truncated package file: {name}");
        let expected: [u8; 32] = read_array(&mut input)?;
        ensure!(actual == expected, "Package checksum mismatch: {name}");
        names.insert(name);
    }
    let mut trailing = [0];
    ensure!(remaining == 0 && input.read(&mut trailing)? == 0, "Unexpected trailing package data");
    Ok(names)
}

fn read_array<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut buffer = [0; N];
    input.read_exact(&mut buffer)?;
    Ok(buffer)
}

fn copy_and_hash(input: &mut impl Read, output: &mut impl Write, name: &[u8]) -> io::Result<[u8; 32]> {
    let mut digest = Sha256::new();
    digest.update((name.len() as u64).to_le_bytes());
    digest.update(name);
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            return Ok(digest.finalize().into());
        }
        let chunk = &buffer[..count];
        output.write_all(chunk)?;
        digest.update(chunk);
    }
}
