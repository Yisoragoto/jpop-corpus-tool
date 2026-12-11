//! Export a library snapshot with its local assets and restore it as a new library.

mod archive;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use sha2::{Digest, Sha256};

use archive::{DATABASE, DICTIONARY, DIRECTORIES, Entries, LYRIC_PREFERENCES};

const EXTENSION: &str = "jpcorpus";
const MEDIA_COLUMNS: &[(&str, &str, bool)] = &[
    ("songs", "audio_path", true),
    ("audio_files", "path", true),
    ("songs", "cover_path", false),
    ("albums", "artwork_path", false),
    ("artists", "image_path", false),
];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub files: usize,
    pub missing_audio: usize,
    pub missing_images: usize,
}

/// Export the selected database and local assets, including referenced music
/// outside the library folder. Paths and metadata in the source are read-only.
pub fn export(database: &Path, search_roots: &[PathBuf], package: &Path) -> Result<ExportReport> {
    ensure!(database.is_file(), "Library database was not found");
    let source_root = dunce::canonicalize(database.parent().context("Library database has no parent")?)?;
    let output_parent = dunce::canonicalize(package.parent().context("Package has no parent")?)?;
    let output_name = package.file_name().context("Package has no file name")?;
    let output_path = output_parent.join(output_name);
    ensure!(
        output_path.extension().and_then(|value| value.to_str()).is_some_and(|value| value.eq_ignore_ascii_case(EXTENSION)),
        "Use the .{EXTENSION} extension for the library package"
    );
    let staging = Staging::new(&output_parent)?;
    let snapshot = staging.0.join(DATABASE);
    snapshot_database(database, &snapshot)?;
    let mut entries = Entries::from([(DATABASE.to_owned(), snapshot.clone())]);
    let dictionaries = source_root.join(DICTIONARY);
    if dictionaries.is_file() {
        let snapshot = staging.0.join(DICTIONARY);
        snapshot_database(&dictionaries, &snapshot)?;
        entries.insert(DICTIONARY.to_owned(), snapshot);
    }
    for directory in DIRECTORIES {
        collect(&source_root, directory, &staging.0, &mut entries)?;
    }
    if !entries.keys().any(|name| name.starts_with("sudachi/"))
        && jp_setup::sudachi::copy_from_library(&source_root, &staging.0)?.is_some()
    {
        collect(&staging.0, "sudachi", &output_path, &mut entries)?;
    }
    collect(&source_root, LYRIC_PREFERENCES, &staging.0, &mut entries)?;

    let mut missing_audio = BTreeSet::new();
    let mut missing_images = BTreeSet::new();
    {
        let mut db = Connection::open(&snapshot)?;
        edit_paths(&mut db, |stored, is_audio| {
            let Some(found) = jp_corpus::media::resolve(stored, Some(&source_root), search_roots) else {
                let missing = if is_audio { &mut missing_audio } else { &mut missing_images };
                missing.insert(stored.to_owned());
                return Ok(None);
            };
            let found = dunce::canonicalize(found)?;
            let local = found.strip_prefix(&source_root).ok().map(relative_name).transpose()?;
            if let Some(name) = local.filter(|path| entries.contains_key(path)) {
                return Ok(Some(name));
            }
            let extension = found.extension().and_then(|value| value.to_str()).unwrap_or("");
            let extension = extension
                .chars()
                .all(|c| c.is_ascii_alphanumeric())
                .then_some(extension)
                .filter(|value| !value.is_empty() && value.len() <= 12)
                .map_or_else(String::new, |value| format!(".{}", value.to_ascii_lowercase()));
            let hash = Sha256::digest(stored.as_bytes());
            let name = format!("raw/portable-media/{hash:x}{extension}");
            entries.insert(name.clone(), found);
            Ok(Some(name))
        })?;
    }

    let output = File::options().write(true).create_new(true).open(&output_path)
        .with_context(|| format!("Create a new package at {}", output_path.display()))?;
    if let Err(error) = archive::write(output, &entries) {
        let _ = fs::remove_file(&output_path);
        return Err(error).context("Export library package");
    }
    Ok(ExportReport { files: entries.len(), missing_audio: missing_audio.len(), missing_images: missing_images.len() })
}

/// Validate and restore into a new directory. Existing libraries are never replaced.
pub fn import(package: &Path, parent: &Path) -> Result<PathBuf> {
    let parent = dunce::canonicalize(parent)?;
    let stem = package.file_stem().and_then(|value| value.to_str()).context("Invalid package name")?;
    ensure!(archive::safe_path(&format!("raw/{stem}")), "Invalid library folder name: {stem}");
    let staging = Staging::new(&parent)?;
    let files = archive::extract(package, &staging.0)?;
    ensure!(files.contains(DATABASE), "Package is missing corpus.db");
    let db_path = staging.0.join(DATABASE);
    let mut database = Connection::open(&db_path)?;
    database.execute_batch("PRAGMA trusted_schema=OFF")?;
    check_database(&database)?;
    let version = jp_corpus::migrations::version(&database)?;
    ensure!(version <= jp_corpus::migrations::CURRENT, "This library requires a newer version of JPOP Corpus");
    let songs: bool = database.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='songs')", [], |row| row.get(0),
    )?;
    ensure!(songs, "Package does not contain a JPOP Corpus database");
    if files.contains(DICTIONARY) {
        let dictionary = Connection::open_with_flags(staging.0.join(DICTIONARY), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        check_database(&dictionary)?;
    }

    // Reserve the output directory without clobbering an existing library,
    // then publish the validated staging directory inside it with one rename.
    let destination = Staging::reserve_library(&parent, stem)?;
    let installed = destination.0.join("Library");
    edit_paths(&mut database, |stored, _| {
        Ok(files.contains(stored).then(|| installed.join(stored).to_string_lossy().into_owned()))
    })?;
    // Source folders are machine-local. Retain their records for review while
    // preventing a scan of an old path on the destination machine.
    database.execute("UPDATE library_sources SET enabled=0", [])?;
    drop(database);
    fs::rename(&staging.0, &installed)?;
    destination.keep();
    Ok(installed)
}

fn edit_paths(
    database: &mut Connection,
    mut map: impl FnMut(&str, bool) -> Result<Option<String>>,
) -> Result<()> {
    let transaction = database.transaction()?;
    for &(table, column, is_audio) in MEDIA_COLUMNS {
        let condition = if table == "audio_files" { " AND status = 'present'" } else { "" };
        let paths = {
            let mut statement = transaction.prepare(&format!(
                "SELECT rowid, {column} FROM {table} WHERE length(trim({column})) > 0{condition}"
            ))?;
            statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut update = transaction.prepare(&format!("UPDATE {table} SET {column}=?1 WHERE rowid=?2"))?;
        for (rowid, previous) in paths {
            if let Some(next) = map(&previous, is_audio)? {
                update.execute(rusqlite::params![next, rowid])?;
            }
        }
    }
    transaction.commit()?;
    Ok(())
}

fn snapshot_database(source: &Path, target: &Path) -> Result<()> {
    let source = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    source.execute("VACUUM INTO ?1", [target.to_str().context("Invalid database path")?])?;
    Ok(())
}

fn check_database(database: &Connection) -> Result<()> {
    let status: String = database.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    ensure!(status == "ok", "Database integrity check failed: {status}");
    Ok(())
}

fn collect(root: &Path, name: &str, excluded: &Path, entries: &mut Entries) -> Result<()> {
    let path = root.join(name);
    if path == excluded {
        return Ok(());
    }
    let kind = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata.file_type(),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if kind.is_dir() {
        for child in fs::read_dir(&path)? {
            let child = child?.path();
            collect(root, &relative_name(child.strip_prefix(root)?)?, excluded, entries)?;
        }
    } else if kind.is_file()
        && !path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
    {
        ensure!(archive::safe_path(name), "Unsupported package path: {name}");
        entries.insert(name.to_owned(), path);
    }
    Ok(())
}

fn relative_name(path: &Path) -> Result<String> {
    Ok(path.iter().map(|part| part.to_str().context("Library path is not UTF-8"))
        .collect::<Result<Vec<_>>>()?.join("/"))
}

struct Staging(PathBuf);

impl Staging {
    fn new(parent: &Path) -> Result<Self> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        Self::reserve(parent, |_| format!(".jpcorpus-{}-{}", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)))
    }

    fn reserve_library(parent: &Path, name: &str) -> Result<Self> {
        Self::reserve(parent, |n| if n == 1 { name.to_owned() } else { format!("{name} ({n})") })
    }

    fn keep(mut self) {
        self.0.clear();
    }

    fn reserve(parent: &Path, name: impl Fn(u32) -> String) -> Result<Self> {
        for n in 1..=1000 {
            let folder = parent.join(name(n));
            match fs::create_dir(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
        anyhow::bail!("Could not reserve a new library directory")
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_wal_data_external_audio_and_library_files_without_overwriting() -> Result<()> {
        let fixture = Staging::new(&std::env::temp_dir())?;
        let source = fixture.0.join("source");
        let external = fixture.0.join("Music");
        fs::create_dir_all(source.join("raw").join("covers"))?;
        fs::create_dir(&external)?;
        let audio = external.join("曲.wav");
        let cover = source.join("raw").join("covers").join("cover.png");
        fs::write(&audio, b"fixture audio")?;
        fs::write(&cover, b"fixture cover")?;
        let path = source.join(DATABASE);
        let live = jp_corpus::Corpus::open_writable(&path)?;
        live.ensure_schema()?;
        live.connection().execute(
            "INSERT INTO songs(id, title, artist, audio_path, cover_path) VALUES ('1','Fixture','Artist',?1,?2)",
            rusqlite::params![audio.to_string_lossy(), cover.to_string_lossy()],
        )?;
        let dictionary = Connection::open(source.join(DICTIONARY))?;
        dictionary.execute_batch("CREATE TABLE fixture(value); INSERT INTO fixture VALUES ('term')")?;
        let package = fixture.0.join("fixture.jpcorpus");
        let report = export(&path, &[], &package)?;
        assert_eq!((report.missing_audio, report.missing_images), (0, 0));
        assert!(export(&path, &[], &package).is_err());
        fs::remove_file(&audio)?;

        let installed = import(&package, &fixture.0)?;
        let restored = Connection::open(installed.join(DATABASE))?;
        let (restored_audio, restored_cover): (String, String) =
            restored.query_row("SELECT audio_path, cover_path FROM songs WHERE id='1'", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
        assert!(Path::new(&restored_audio).starts_with(&installed));
        assert_eq!(fs::read(restored_audio)?.as_slice(), b"fixture audio");
        assert_eq!(fs::read(restored_cover)?.as_slice(), b"fixture cover");
        assert!(installed.join(DICTIONARY).is_file());
        let second = import(&package, &fixture.0)?;
        assert_ne!(second, installed);
        assert!(installed.join(DATABASE).is_file());
        let unchanged: String = live.connection().query_row("SELECT audio_path FROM songs WHERE id='1'", [], |row| row.get(0))?;
        assert_eq!(unchanged, audio.to_string_lossy().as_ref());
        Ok(())
    }

    #[test]
    fn rejects_altered_payload_and_paths_outside_the_library() -> Result<()> {
        let fixture = Staging::new(&std::env::temp_dir())?;
        let original = fixture.0.join("payload");
        fs::write(&original, b"test payload")?;
        let package = fixture.0.join("broken.jpcorpus");
        archive::write(File::create(&package)?, &Entries::from([(DATABASE.into(), original)]))?;
        let mut bytes = fs::read(&package)?;
        let last = bytes.last_mut().context("Empty test package")?;
        *last ^= 1;
        fs::write(&package, bytes)?;
        assert!(import(&package, &fixture.0).is_err());
        assert!(!fixture.0.join("broken").exists());
        for path in ["../x", "raw/../x", "raw/CLIP:stream", "raw/CON.txt", "raw//x", "/raw/x", "settings.json"] {
            assert!(!archive::safe_path(path), "{path}");
        }
        Ok(())
    }
}
