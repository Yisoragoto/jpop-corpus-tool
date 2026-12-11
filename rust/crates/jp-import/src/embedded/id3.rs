use std::fmt::Write as _;
use std::path::Path;

use lofty::config::ParseOptions;
use lofty::file::AudioFile;
use lofty::id3::v2::{
    Frame, GeneralEncapsulatedObject, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame,
    TimestampFormat,
};
use lofty::mpeg::{Layer, MpegFile, MpegVersion};
use lofty::tag::{Tag, TagType};

use super::{EmbeddedLyrics, judge, judge_bytes, lyric_key};

pub(super) fn lyrics(
    tag: &Tag,
    audio: Option<&Path>,
) -> impl Iterator<Item = (u8, EmbeddedLyrics)> {
    let id3 = (tag.tag_type() == TagType::Id3v2 && tag.has_format_specific_items())
        .then(|| Id3v2Tag::from(tag.clone()));
    id3.into_iter().flatten().filter_map(move |frame| {
        let binary = match frame {
            Frame::UserText(text) if lyric_key(&text.description) => return judge(&text.content),
            Frame::Binary(binary) => binary,
            _ => return None,
        };
        match binary.id().as_str() {
            "SYLT" => {
                let frame = SynchronizedTextFrame::parse(&binary.data, binary.flags()).ok()?;
                let (samples, rate) = match frame.timestamp_format {
                    TimestampFormat::MS => (1, 1000),
                    TimestampFormat::MPEG => mpeg_clock(audio?)?,
                };
                sylt_lrc(frame, samples, rate).and_then(|text| judge(&text))
            }
            "GEOB" => {
                let object = GeneralEncapsulatedObject::parse(&binary.data, binary.flags()).ok()?;
                let extension = object
                    .file_name
                    .as_deref()
                    .and_then(|name| Path::new(name).extension())
                    .and_then(|ext| ext.to_str());
                judge_bytes(&object.data, extension)
            }
            _ => None,
        }
    })
}

fn mpeg_clock(audio: &Path) -> Option<(u64, u64)> {
    let mut file = std::fs::File::open(audio).ok()?;
    let mpeg = MpegFile::read_from(&mut file, ParseOptions::new().read_tags(false)).ok()?;
    let properties = mpeg.properties();
    let rate = u64::from(properties.sample_rate());
    let samples = match (properties.layer(), properties.version()) {
        (Layer::Layer1, _) => 384,
        (Layer::Layer3, MpegVersion::V2 | MpegVersion::V2_5) => 576,
        (_, MpegVersion::V4) => return None,
        _ => 1152,
    };
    (rate != 0).then_some((samples, rate))
}

/// ID3 timestamps are absolute onsets. A newline at the start of a fragment
/// begins a new lyric row. Use the next event as the boundary and leave the
/// last end open unless the tag supplies a closing event.
fn sylt_lrc(frame: SynchronizedTextFrame<'_>, samples: u64, rate: u64) -> Option<String> {
    if frame.content_type != SyncTextContentType::Lyrics {
        return None;
    }
    let mut last = 0;
    let mut row = Vec::new();
    let mut output = String::new();
    for (stamp, text) in frame.content {
        if stamp < last {
            return None;
        }
        last = stamp;
        let ms = (u64::from(stamp) * samples * 1000 + rate / 2) / rate;
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        if normalized.is_empty() {
            write_row(&mut output, &mut row, Some(ms));
        }
        for (index, fragment) in normalized.split('\n').enumerate() {
            if index > 0 {
                write_row(&mut output, &mut row, Some(ms));
            }
            if !fragment.is_empty() {
                row.push((ms, fragment.to_string()));
            }
        }
    }
    write_row(&mut output, &mut row, None);
    (!output.is_empty()).then_some(output)
}

fn write_row(output: &mut String, row: &mut Vec<(u64, String)>, end: Option<u64>) {
    let Some(&(start, _)) = row.first() else {
        return;
    };
    let _ = write!(output, "[{}]", clock(start));
    let has_units = row.len() > 1;
    for (stamp, text) in row.drain(..) {
        if has_units {
            let _ = write!(output, "<{}>", clock(stamp));
        }
        output.push_str(&text);
    }
    if has_units && let Some(end) = end {
        let _ = write!(output, "<{}>", clock(end));
    }
    output.push('\n');
}

fn clock(ms: u64) -> String {
    format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}
