//! 扫描目录，读出每个音频文件「看起来是什么」。
//!
//! **只读取，不判断。** 「这首歌该不该导入」「和库里哪首重复」属于
//! `plan` 的职责——分开是为了让扫描能在没有数据库的情况下测试。
//!
//! 内嵌 tag 优先，读不到就退到文件名和目录结构。Python 版的
//! `_read_tags` 只读 tag，读不到就把整个文件丢掉；这里不丢。
//!
//! 内嵌歌词也在这一步读（见 [`crate::embedded`]）。封面不读进来：一张图动辄几百 KB，
//! 几百首歌的扫描结果要在内存里放到用户点「导入」为止，导完再按路径去取就行。

use std::path::{Path, PathBuf};

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use serde::Serialize;

use crate::filename::{folder_hints, parse_filename};

/// 能导入的音频扩展名：**`jp-audio` 真的解得开的那几种**。
///
/// 这里以前还有 `opus` 和 `wma`，但依赖树里没有这两种的解码器（拿和播放同一个入口
/// 实测，报「认不出格式」）：它们能被导进库，却放不出声、也切不出 Anki 片段。
/// 现在放到 [`UNSUPPORTED_AUDIO`]，扫得到、计划里说明原因、不入库。
///
/// `.m4a` 里可能是 AAC，也可能是 ALAC（苹果无损），两种都解得开；`.wav` 里的
/// IMA / MS ADPCM 也解得开。`aif`/`aiff` 是 AIFF。每一种在 `jp-app/tests/formats.rs` 里
/// 都有一个真文件夹具。
pub const AUDIO_EXTS: &[&str] = &["flac", "mp3", "wav", "m4a", "ogg", "aac", "aif", "aiff"];

const NO_APE: &str = "不支持 APE：播放器没有这种格式的解码器。转成 FLAC 再导入（无损转无损，音质不变）";
const NO_WAVPACK: &str = "不支持 WavPack：播放器没有这种格式的解码器。转成 FLAC 再导入（无损转无损，音质不变）";
const NO_TAK: &str = "不支持 TAK：播放器没有这种格式的解码器。转成 FLAC 再导入（无损转无损，音质不变）";
const NO_TTA: &str = "不支持 TTA：播放器没有这种格式的解码器。转成 FLAC 再导入（无损转无损，音质不变）";
const NO_DSD: &str = "不支持 DSD（DSF / DFF）：播放器没有这种格式的解码器。转成 FLAC 再导入";
const NO_MATROSKA: &str = "不支持 MKA / WebM：播放器没有这种格式的解码器。转成 FLAC 或 MP3 再导入";
const NCM: &str = "不支持 NCM：这是网易云音乐客户端的加密下载格式，别的播放器打不开。导入这首歌不加密的 FLAC 或 MP3";
const QQ_MUSIC: &str = "不支持 QQ 音乐的加密下载格式（qmc、mflac、mgg 等），别的播放器打不开。导入这首歌不加密的 FLAC 或 MP3";
const KUGOU: &str = "不支持酷狗音乐的加密下载格式（kgm、vpr），别的播放器打不开。导入这首歌不加密的 FLAC 或 MP3";
const KUWO: &str = "不支持酷我音乐的加密下载格式（kwm），别的播放器打不开。导入这首歌不加密的 FLAC 或 MP3";

/// 认得出是音频、但放不了的扩展名，和要告诉用户的话。
///
/// 不直接当成「不是音频」悄悄跳过：一个文件夹里十首歌只导进去七首，
/// 用户得知道剩下三首是格式的问题，而不是去猜是不是没扫到。
/// 以前这里只有 opus 和 wma，网易云的 `.ncm` 之类都是悄悄跳过的——
/// 网易云下载目录里常常一大半是 `.ncm`。
///
/// 加密格式只说明是哪家客户端的、该导什么，不教怎么解密。
pub const UNSUPPORTED_AUDIO: &[(&str, &str)] = &[
    ("opus", "不支持 Opus：播放器没有这种格式的解码器。转成 FLAC 或 MP3 再导入"),
    ("wma", "不支持 WMA：播放器没有这种格式的解码器。转成 FLAC 或 MP3 再导入"),
    ("ape", NO_APE),
    ("wv", NO_WAVPACK),
    ("tak", NO_TAK),
    ("tta", NO_TTA),
    ("dsf", NO_DSD),
    ("dff", NO_DSD),
    ("mka", NO_MATROSKA),
    ("webm", NO_MATROSKA),
    ("ncm", NCM),
    ("qmc0", QQ_MUSIC),
    ("qmc2", QQ_MUSIC),
    ("qmc3", QQ_MUSIC),
    ("qmc4", QQ_MUSIC),
    ("qmc6", QQ_MUSIC),
    ("qmc8", QQ_MUSIC),
    ("qmcflac", QQ_MUSIC),
    ("qmcogg", QQ_MUSIC),
    ("tkm", QQ_MUSIC),
    ("mflac", QQ_MUSIC),
    ("mflac0", QQ_MUSIC),
    ("mgg", QQ_MUSIC),
    ("mgg0", QQ_MUSIC),
    ("mgg1", QQ_MUSIC),
    ("bkcmp3", QQ_MUSIC),
    ("bkcflac", QQ_MUSIC),
    ("kgm", KUGOU),
    ("kgma", KUGOU),
    ("vpr", KUGOU),
    ("kwm", KUWO),
];

fn lowercase_ext(path: &Path) -> Option<String> {
    path.extension().and_then(|e| e.to_str()).map(str::to_lowercase)
}

pub fn is_audio_file(path: &Path) -> bool {
    lowercase_ext(path).is_some_and(|e| AUDIO_EXTS.contains(&e.as_str()))
}

/// 是音频但放不了时，返回原因；能放的、不是音频的都返回 None。
pub fn unsupported_reason(path: &Path) -> Option<&'static str> {
    let ext = lowercase_ext(path)?;
    UNSUPPORTED_AUDIO.iter().find(|(e, _)| *e == ext).map(|(_, reason)| *reason)
}

/// 扫描要不要收这个文件：能放的，加上放不了但要向用户交代的。
fn is_scannable(path: &Path) -> bool {
    is_audio_file(path) || unsupported_reason(path).is_some()
}

/// 扫到的一个文件。原值和推断值都保留——
/// 需求「永远不要覆盖原始 metadata」从扫描这一步就开始。
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedTrack {
    pub path: String,
    pub file_name: String,
    // ── 内嵌 tag 的原值 ──
    pub tag_title: String,
    pub tag_artist: String,
    pub tag_album: String,
    pub tag_album_artist: String,
    pub tag_year: String,
    pub tag_genre: String,
    pub isrc: String,
    pub recording_mbid: String,
    // ── 从文件名/目录推断的 ──
    pub guess_title: String,
    pub guess_artist: String,
    pub folder_artist: String,
    pub folder_album: String,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration_sec: Option<f64>,
    pub size: Option<u64>,
    /// 修改时间（Unix 秒）。和大小一起判断重扫时文件变没变
    #[serde(default)]
    pub mtime: Option<f64>,
    // ── 文件本身（写进 audio_files，和曲目元数据分开）──
    #[serde(default)]
    pub sample_rate: Option<u32>,
    #[serde(default)]
    pub channels: Option<u8>,
    #[serde(default)]
    pub bit_depth: Option<u8>,
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    /// 库里已经有这个文件、大小和修改时间都没变：**没读标签**，只有路径、大小、修改时间。
    /// 计划直接判「已在库中」，不拿它的空标签去比对
    #[serde(default)]
    pub unchanged: bool,
    /// 旁边找到的 .lrc 文件
    pub lyrics_path: Option<String>,
    /// 文件里内嵌的歌词。不送给界面（界面只要知道有没有歌词，见 [`Self::lyrics_pick`]）
    #[serde(skip)]
    pub embedded_lyrics: Option<crate::embedded::EmbeddedLyrics>,
    /// 读 tag 时出的问题。为空表示一切正常。
    pub warning: Option<String>,
    /// 这种格式放不了（见 [`UNSUPPORTED_AUDIO`]）。有值的条目不入库，也不当补音频的候选
    pub unsupported: Option<String>,
}

/// 导入时这首歌的歌词用哪一份。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsPick<'a> {
    /// 文件里内嵌的歌词原文
    Embedded(&'a str),
    /// 外挂 .lrc 的路径
    File(&'a str),
}

/// 有效歌手是从哪儿来的，按可信程度从高到低。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ArtistSource {
    Tag,
    FileName,
    Folder,
    None,
}

impl ScannedTrack {
    /// 有效曲名：tag 优先，其次文件名。
    pub fn title(&self) -> &str {
        if !self.tag_title.trim().is_empty() {
            &self.tag_title
        } else {
            &self.guess_title
        }
    }

    /// 有效歌手：tag → albumartist → 文件名 → 目录。
    pub fn artist(&self) -> &str {
        for candidate in [
            &self.tag_artist,
            &self.tag_album_artist,
            &self.guess_artist,
            &self.folder_artist,
        ] {
            if !candidate.trim().is_empty() {
                return candidate;
            }
        }
        ""
    }

    /// [`Self::artist`] 用的是哪一个来源。
    ///
    /// 「歌手 - 曲名.flac」这种文件名和内嵌 tag 都是文件自己说的；文件夹名只是它恰好放在哪儿
    /// （`MyMusic/新歌手/曲.flac` 会被读成歌手 MyMusic、专辑 新歌手）。界面拿它决定
    /// 这一条能不能不经复核直接导。
    pub fn artist_source(&self) -> ArtistSource {
        if !self.tag_artist.trim().is_empty() || !self.tag_album_artist.trim().is_empty() {
            ArtistSource::Tag
        } else if !self.guess_artist.trim().is_empty() {
            ArtistSource::FileName
        } else if !self.folder_artist.trim().is_empty() {
            ArtistSource::Folder
        } else {
            ArtistSource::None
        }
    }

    pub fn album(&self) -> &str {
        if !self.tag_album.trim().is_empty() {
            &self.tag_album
        } else {
            &self.folder_album
        }
    }

    /// 歌词用哪一份：**音频旁边的同名文件优先**，其次内嵌歌词。
    ///
    /// 两份都在时另一份不会丢：「歌词来源」里能看到、能换（`jp_lyrics::sources`）。
    pub fn lyrics_pick(&self) -> Option<LyricsPick<'_>> {
        match (&self.embedded_lyrics, &self.lyrics_path) {
            (_, Some(path)) => Some(LyricsPick::File(path)),
            (Some(e), None) => Some(LyricsPick::Embedded(&e.text)),
            (None, None) => None,
        }
    }

    /// 够不够导入。曲名是底线——没有曲名的条目进了库也没法用。
    pub fn has_identity(&self) -> bool {
        !self.title().trim().is_empty()
    }

    /// 文件本身的信息（`audio_files` 那一行）。
    pub fn facts(&self) -> jp_corpus::audio_files::FileFacts {
        jp_corpus::audio_files::FileFacts {
            path: self.path.clone(),
            size: self.size,
            mtime: self.mtime,
            duration_sec: self.duration_sec,
            format: jp_corpus::audio_files::format_of(&self.path),
            sample_rate: self.sample_rate,
            channels: self.channels,
            bit_depth: self.bit_depth,
            bitrate_kbps: self.bitrate_kbps,
        }
    }
}

/// 大小和修改时间（读不出来就是 None）。
pub fn file_stamp(path: &Path) -> (Option<u64>, Option<f64>) {
    let Ok(meta) = std::fs::metadata(path) else { return (None, None) };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64());
    (Some(meta.len()), mtime)
}

/// 「这个路径、这个大小和修改时间，库里已经记过且没变吗」
pub type KnownStamp<'a> = dyn Fn(&str, Option<u64>, Option<f64>) -> bool + 'a;

/// 同 [`scan_file`]，但 `known(路径, 大小, 修改时间)` 说「库里有、没变」的文件不读标签，
/// 只回一条 `unchanged` 的记录。重扫整个曲库时绝大多数文件走这条路。
pub fn scan_file_known(path: &Path, known: &KnownStamp) -> ScannedTrack {
    let (size, mtime) = file_stamp(path);
    let stored = platform_path(path);
    if known(&stored, size, mtime) {
        return ScannedTrack {
            file_name: path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string(),
            path: stored,
            size,
            mtime,
            unchanged: true,
            ..Default::default()
        };
    }
    scan_file(path)
}

/// 只读一个文件的技术信息（大小、修改时间、时长、采样率……），不读标签和歌词。
/// 重新链接音频时用。
pub fn file_facts(path: &Path) -> jp_corpus::audio_files::FileFacts {
    let (size, mtime) = file_stamp(path);
    let mut track = ScannedTrack { path: platform_path(path), size, mtime, ..Default::default() };
    let options = ParseOptions::new().read_cover_art(false).read_tags(false);
    if let Ok(tagged) = Probe::open(path).and_then(|p| p.options(options).read()) {
        read_properties(&mut track, tagged.properties());
    }
    track.facts()
}

fn read_properties(track: &mut ScannedTrack, props: &lofty::properties::FileProperties) {
    track.duration_sec = Some(props.duration().as_secs_f64()).filter(|d| *d > 0.0);
    track.sample_rate = props.sample_rate().filter(|r| *r > 0);
    track.channels = props.channels().filter(|c| *c > 0);
    track.bit_depth = props.bit_depth().filter(|b| *b > 0);
    track.bitrate_kbps = props.audio_bitrate().or(props.overall_bitrate()).filter(|b| *b > 0);
}

/// 读一个文件。**任何读取失败都归到 `warning`，不抛出去**——
/// 一个坏文件不该中断整轮扫描。
pub fn scan_file(path: &Path) -> ScannedTrack {
    let mut track = ScannedTrack {
        path: platform_path(path),
        file_name: path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string(),
        size: file_stamp(path).0,
        mtime: file_stamp(path).1,
        lyrics_path: find_lyrics(path).map(|p| platform_path(&p)),
        unsupported: unsupported_reason(path).map(str::to_owned),
        ..Default::default()
    };

    // 封面这一步用不上（见模块注释），别把几百 KB 的图读进来再扔掉
    let options = ParseOptions::new().read_cover_art(false);
    match Probe::open(path).and_then(|p| p.options(options).read()) {
        Ok(tagged) => {
            read_properties(&mut track, tagged.properties());
            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                track.tag_title = tag.title().unwrap_or_default().to_string();
                track.tag_artist = tag.artist().unwrap_or_default().to_string();
                track.tag_album = tag.album().unwrap_or_default().to_string();
                track.tag_genre = tag.genre().unwrap_or_default().to_string();
                track.isrc = tag.get_string(ItemKey::Isrc).unwrap_or_default().to_string();
                track.recording_mbid = tag.get_string(ItemKey::MusicBrainzRecordingId).unwrap_or_default().to_string();
                track.tag_album_artist = tag
                    .get_string(ItemKey::AlbumArtist)
                    .unwrap_or_default()
                    .to_string();
                // 年份取 date 的年那一段。有的文件写的是完整日期。
                track.tag_year = tag
                    .get_string(ItemKey::RecordingDate)
                    .or_else(|| tag.get_string(ItemKey::Year))
                    .map(|d| d.chars().take(4).collect::<String>())
                    .filter(|y| y.chars().all(|c| c.is_ascii_digit()) && y.len() == 4)
                    .unwrap_or_default();
                track.track_number = tag.track();
                track.disc_number = tag.disk();
            }
            track.embedded_lyrics = crate::embedded::lyrics_from_audio(&tagged, Some(path));
        }
        Err(err) => {
            // 读不出 tag 不等于文件没用——文件名往往就够了
            track.warning = Some(format!("读不出元数据：{err}"));
        }
    }

    let (folder_artist, folder_album) = folder_hints(path);
    track.folder_artist = folder_artist;
    track.folder_album = folder_album;

    // 歌手线索优先信 tag，其次信目录。这决定了「A - B」到底是
    // Artist - Title 还是 Title - Artist。
    let hint = if !track.tag_artist.is_empty() {
        track.tag_artist.clone()
    } else if !track.tag_album_artist.is_empty() {
        track.tag_album_artist.clone()
    } else {
        track.folder_artist.clone()
    };
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let parsed = parse_filename(stem, &hint);
    track.guess_title = parsed.title;
    track.guess_artist = parsed.artist;
    track.track_number = track.track_number.or(parsed.track_number);
    track.disc_number = track.disc_number.or(parsed.disc_number);

    track
}

/// 路径字符串，分隔符统一成当前平台的。
///
/// 调用方可能传 `root.join("raw/audio")` 这种混着写的路径，`Path::display`
/// 会原样输出 `D:\jp_corpus\raw/audio\...`。这个串要存进 `songs.audio_path`
/// 并和库里已有的 209 行比对，混着写会让 SQL 里的等值比较全部落空。
fn platform_path(path: &Path) -> String {
    path.components().collect::<PathBuf>().display().to_string()
}

/// [`scan_file`] 会给这个文件记下的 `path`。拿扫描结果反过来找原来那个文件时用它对。
pub fn scan_file_path(path: &Path) -> String {
    platform_path(path)
}

/// 找同名的歌词文件。先看同目录（几种格式里挑哪一份见 [`jp_lyric_format::external::primary_beside`]），
/// 再看 `raw/lyrics_lrc/{stem}.lrc`（本项目自己的布局）。
fn find_lyrics(audio: &Path) -> Option<PathBuf> {
    let stem = audio.file_stem()?;
    if let Some(found) = jp_lyric_format::external::primary_beside(audio) {
        return Some(found);
    }
    // 往上找项目根，再去 raw/lyrics_lrc 里看
    for ancestor in audio.ancestors().skip(1).take(5) {
        let candidate = ancestor.join("raw/lyrics_lrc").join(stem).with_extension("lrc");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// 递归扫描目录。
///
/// `max_depth` 防止在符号链接成环时无限下去。
pub fn scan_dir(root: &Path, max_depth: usize) -> Vec<ScannedTrack> {
    scan_dir_known(root, max_depth, &|_, _, _| false)
}

/// 同 [`scan_dir`]，库里有、没变的文件不读标签（见 [`scan_file_known`]）。
pub fn scan_dir_known(root: &Path, max_depth: usize, known: &KnownStamp) -> Vec<ScannedTrack> {
    let mut out: Vec<ScannedTrack> =
        list_audio(root, max_depth).iter().map(|path| scan_file_known(path, known)).collect();
    // 按存进库的那个路径串排，和拆出 `list_audio` 之前一样：计划按这个顺序分配 id
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// 扫描会收的那些文件，**只列路径，不读 tag**。顺序稳定：同一个目录列两次结果一致。
///
/// 和 [`scan_dir`] 分开是因为「启动时看看有没有新歌」每次都要过一遍整个曲库的目录，
/// 而其中绝大多数文件早就在库里了——按路径就能排除，犯不着把几百个文件的 tag 再读一遍。
pub fn list_audio(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    list_audio_where(root, max_depth, &|_| true)
}

/// 同 [`list_audio`]，但 `enter` 说不进的子目录整个跳过（`root` 自己不问）。
pub fn list_audio_where(root: &Path, max_depth: usize, enter: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if root.is_file() {
        if is_scannable(root) {
            out.push(root.to_path_buf());
        }
        return out;
    }
    walk(root, max_depth, enter, &mut out);
    // 稳定顺序：同一个目录扫两次结果一致，UI 里也不会跳
    out.sort();
    out
}

fn walk(dir: &Path, depth: usize, enter: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return; // 权限不足之类的目录跳过，不中断整轮
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if enter(&path) {
                walk(&path, depth - 1, enter, out);
            }
        } else if is_scannable(&path) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_extensions_are_recognised() {
        for name in ["a.flac", "a.mp3", "a.M4A", "a.OGG", "a.aif", "a.AIFF"] {
            assert!(is_audio_file(Path::new(name)), "{name}");
        }
        for name in ["cover.jpg", "lyrics.lrc", "notes.txt", "noext"] {
            assert!(!is_audio_file(Path::new(name)), "{name}");
        }
    }

    /// 没有解码器的、客户端加密的：不算「能导入的音频」，但扫描要收下并带上原因，
    /// 这样导入计划里能告诉用户为什么没导，而不是让文件凭空消失。
    #[test]
    fn undecodable_formats_are_scanned_but_marked_unsupported() {
        for name in ["a.opus", "a.OPUS", "a.wma", "a.Wma", "a.ncm", "a.NCM", "a.ape", "a.dsf", "a.mflac", "a.kgm", "a.kwm"] {
            assert!(!is_audio_file(Path::new(name)), "{name} 放不了，不能算可导入");
            let reason = unsupported_reason(Path::new(name)).unwrap_or_else(|| panic!("{name} 要有原因"));
            assert!(reason.contains("不支持"), "{reason}");
        }
        for name in ["a.flac", "a.mp3", "cover.jpg", "noext"] {
            assert_eq!(unsupported_reason(Path::new(name)), None, "{name}");
        }

        let dir = std::env::temp_dir().join(format!("jp-import-unsupported-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["one.opus", "two.wma", "three.flac", "four.ncm", "cover.jpg"] {
            std::fs::write(dir.join(name), b"not really audio").unwrap();
        }
        let found = scan_dir(&dir, 4);
        let _ = std::fs::remove_dir_all(&dir);
        let seen: Vec<(&str, bool)> = found.iter().map(|t| (t.file_name.as_str(), t.unsupported.is_some())).collect();
        assert_eq!(seen, [("four.ncm", true), ("one.opus", true), ("three.flac", false), ("two.wma", true)]);
    }

    /// 一个扩展名只能在一张表里，表里也不能有重复、大写或带点的写法
    /// （`lowercase_ext` 比的是去掉点的小写）。
    #[test]
    fn the_two_extension_tables_do_not_overlap() {
        let mut all: Vec<&str> = AUDIO_EXTS.to_vec();
        all.extend(UNSUPPORTED_AUDIO.iter().map(|(ext, _)| *ext));
        for ext in &all {
            assert_eq!(*ext, ext.to_lowercase(), "{ext}");
            assert!(!ext.starts_with('.') && !ext.is_empty(), "{ext}");
        }
        let mut sorted = all.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len(), "有扩展名出现了两次");
        for (ext, reason) in UNSUPPORTED_AUDIO {
            assert!(reason.starts_with("不支持"), "{ext}：{reason}");
        }
    }

    #[test]
    fn a_missing_file_produces_a_warning_not_a_panic() {
        let track = scan_file(Path::new("完全不存在.flac"));
        assert!(track.warning.is_some());
        // 但文件名信息仍然可用
        assert_eq!(track.file_name, "完全不存在.flac");
    }

    #[test]
    fn effective_values_fall_back_in_order() {
        let track = ScannedTrack {
            tag_artist: String::new(),
            tag_album_artist: "AlbumArtist".into(),
            guess_artist: "FromName".into(),
            folder_artist: "FromFolder".into(),
            ..Default::default()
        };
        assert_eq!(track.artist(), "AlbumArtist");

        let track = ScannedTrack {
            guess_artist: "FromName".into(),
            folder_artist: "FromFolder".into(),
            ..Default::default()
        };
        assert_eq!(track.artist(), "FromName");
    }

    /// 来源要和 `artist()` 取的那一个对得上：界面靠它判断这个歌手名信不信得过。
    #[test]
    fn the_artist_source_names_the_field_the_artist_came_from() {
        let all = ScannedTrack {
            tag_artist: "Tag".into(),
            guess_artist: "FromName".into(),
            folder_artist: "FromFolder".into(),
            ..Default::default()
        };
        assert_eq!((all.artist(), all.artist_source()), ("Tag", ArtistSource::Tag));
        let album_artist = ScannedTrack { tag_album_artist: "AlbumArtist".into(), ..all.clone() };
        let album_artist = ScannedTrack { tag_artist: "  ".into(), ..album_artist };
        assert_eq!((album_artist.artist(), album_artist.artist_source()), ("AlbumArtist", ArtistSource::Tag));
        let name = ScannedTrack { tag_artist: String::new(), ..all.clone() };
        assert_eq!((name.artist(), name.artist_source()), ("FromName", ArtistSource::FileName));
        let folder = ScannedTrack { guess_artist: String::new(), ..name };
        assert_eq!((folder.artist(), folder.artist_source()), ("FromFolder", ArtistSource::Folder));
        let nothing = ScannedTrack::default();
        assert_eq!((nothing.artist(), nothing.artist_source()), ("", ArtistSource::None));
    }

    #[test]
    fn a_track_without_any_title_is_flagged() {
        assert!(!ScannedTrack::default().has_identity());
        let track = ScannedTrack {
            guess_title: "群青".into(),
            ..Default::default()
        };
        assert!(track.has_identity());
    }

    /// 只在 Windows 上成立：`\` 只有在 Windows 上才是分隔符，Linux / macOS 上它是
    /// 文件名里的普通字符，「两种分隔符混着写」这件事根本不存在。
    /// 别的平台上的同一条不变量见下面的 `stored_paths_are_normalized`。
    #[cfg(windows)]
    #[test]
    fn stored_paths_use_one_separator() {
        // 调用方混着写也不该漏进库
        let track = scan_file(Path::new(r"D:\jp_corpus\raw/audio\歌手\001.flac"));
        assert_eq!(track.path, r"D:\jp_corpus\raw\audio\歌手\001.flac");
        assert!(
            !(track.path.contains('/') && track.path.contains('\\')),
            "两种分隔符混在一个路径里：{}",
            track.path
        );
    }

    /// 同一条不变量在 Unix 上的样子：多余的 `/` 和 `.` 不该漏进库
    #[cfg(not(windows))]
    #[test]
    fn stored_paths_are_normalized() {
        let track = scan_file(Path::new("/music//歌手/./001.flac"));
        assert_eq!(track.path, "/music/歌手/001.flac");
    }

    #[test]
    fn scanning_a_missing_directory_returns_empty() {
        assert!(scan_dir(Path::new("X:/nope/nope"), 3).is_empty());
    }

    #[test]
    fn depth_limit_is_respected() {
        // depth 0 表示不进入任何目录
        let mut out = Vec::new();
        walk(Path::new("."), 0, &|_| true, &mut out);
        assert!(out.is_empty());
    }
}
