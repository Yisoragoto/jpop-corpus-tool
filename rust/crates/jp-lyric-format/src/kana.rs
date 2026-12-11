//! QQ's kana header is a sequence of one-digit base character counts followed
//! by readings. Optional (start,duration) markers belong to the reading.
use crate::RubyText;

pub(crate) fn readings<'a>(
    header: &str,
    lines: impl Iterator<Item = &'a str>,
) -> Option<Vec<Vec<RubyText>>> {
    let mut groups = Vec::<(usize, String)>::new();
    let mut rest = header.trim();
    while let Some(first) = rest.chars().next() {
        rest = &rest[first.len_utf8()..];
        match first {
            '0'..='9' => groups.push((first.to_digit(10)? as usize, String::new())),
            '(' => {
                let (clock, tail) = rest.split_once(')')?;
                let (start, duration) = clock.split_once(',')?;
                start.parse::<u64>().ok()?;
                duration.parse::<u64>().ok()?;
                rest = tail;
            }
            '\u{3040}'..='\u{30ff}' => groups.last_mut()?.1.push(first),
            _ => return None,
        }
    }

    let mut positions = Vec::new();
    let mut result = Vec::new();
    for (line, text) in lines.enumerate() {
        result.push(Vec::new());
        positions.extend(text.chars().enumerate().filter_map(|(column, c)| {
            matches!(c, '\u{4e00}'..='\u{9fff}' | '々' | '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
                .then_some((line, column))
        }));
    }
    if positions.len() != groups.iter().map(|(count, _)| count).sum::<usize>() {
        return None;
    }
    let mut remaining = positions.as_slice();
    for (count, reading) in groups {
        let (positions, tail) = remaining.split_at(count);
        remaining = tail;
        if reading.is_empty() || positions.is_empty() {
            continue;
        }
        let (line, start) = positions[0];
        if !positions
            .iter()
            .enumerate()
            .all(|(i, &(l, c))| l == line && c == start + i)
        {
            // Keep the rest of an otherwise aligned header. A reading that
            // straddles gaps or rows cannot be represented as one ruby span.
            continue;
        }
        result[line].push(RubyText {
            start,
            end: start + count,
            reading,
        });
    }
    Some(result)
}

pub(crate) fn attach(header: Option<&str>, lines: &mut [crate::TimedLine]) {
    let Some(header) = header else { return };
    if let Some(rubies) = readings(header, lines.iter().map(|line| line.text.as_str())) {
        for (line, rubies) in lines.iter_mut().zip(rubies) {
            line.rubies = rubies;
        }
    } else if let Some(rubies) = readings(
        header,
        lines
            .iter()
            .filter(|line| !crate::lrc::is_credit(&line.text))
            .map(|line| line.text.as_str()),
    ) {
        // Some QRC tags count the timed title but exclude the timed credits.
        for (line, rubies) in lines
            .iter_mut()
            .filter(|line| !crate::lrc::is_credit(&line.text))
            .zip(rubies)
        {
            line.rubies = rubies;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_kana_groups_use_unicode_character_positions() {
        let got = readings(
            "2(20,100)きょう1よ(200,100)る",
            ["🎵今日は", "夜"].into_iter(),
        )
        .unwrap();
        assert_eq!(
            got[0],
            [RubyText {
                start: 1,
                end: 3,
                reading: "きょう".into()
            }]
        );
        assert_eq!(
            got[1],
            [RubyText {
                start: 0,
                end: 1,
                reading: "よる".into()
            }]
        );
        assert!(readings("1よ", ["今日は夜"].into_iter()).is_none());
        assert!(
            readings("2きょう", ["今", "日"].into_iter())
                .unwrap()
                .iter()
                .all(Vec::is_empty)
        );
    }
}
