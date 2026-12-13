use serde::{Deserialize, Serialize};

const KNOWN_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "mov", "wmv", "flv", "webm", "m4v", "ts", "nfo", "srt", "ass", "sub",
];

/// Structured metadata extracted from a media filename or release title.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ParsedMediaInfo {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_channels: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_group: Option<String>,
}

/// Parses a media filename or release title into structured metadata.
pub fn parse(filename: &str) -> ParsedMediaInfo {
    let base = strip_known_extension(filename.trim());

    // Normalize compound hyphenated tokens before splitting out a trailing `-Group`.
    let (stem, release_group) = split_release_group(base);

    // Split on dots, underscores, spaces, brackets, and parentheses while preserving
    // compound tokens like `WEB-DL`, `Blu-Ray`, `DTS-HD`, `H.264`, `5.1`.
    let raw_tokens = tokenize(stem);

    let mut info = ParsedMediaInfo {
        release_group,
        ..Default::default()
    };

    let mut first_meta_idx: Option<usize> = None;
    let mut mark_meta = |idx: usize| {
        first_meta_idx = Some(first_meta_idx.map_or(idx, |prev| prev.min(idx)));
    };

    let mut i = 0;
    while i < raw_tokens.len() {
        let tok = raw_tokens[i];
        let next = raw_tokens.get(i + 1).copied();

        // Compound audio/source/codec two-token sequences (e.g. "H" + "265", "5" + "1", "DTS-HD" + "MA").
        if let Some(n) = next {
            if let Some(codec) = match_two_token_video_codec(tok, n) {
                info.video_codec.get_or_insert_with(|| codec.to_owned());
                mark_meta(i);
                i += 2;
                continue;
            }
            if let Some(ch) = match_two_token_channels(tok, n) {
                info.audio_channels.get_or_insert_with(|| ch.to_owned());
                mark_meta(i);
                i += 2;
                continue;
            }
            if let Some(audio) = match_two_token_audio(tok, n) {
                info.audio_codec.get_or_insert_with(|| audio.to_owned());
                mark_meta(i);
                i += 2;
                continue;
            }
        }

        // Season / episode token (S01E01, S01, 1x01).
        if let Some((season, episode)) = parse_season_episode(tok) {
            info.season.get_or_insert(season);
            if let Some(ep) = episode {
                info.episode.get_or_insert(ep);
            }
            mark_meta(i);
            i += 1;
            continue;
        }

        // Resolution.
        if let Some(res) = match_resolution(tok) {
            info.resolution.get_or_insert_with(|| res.to_owned());
            mark_meta(i);
            i += 1;
            continue;
        }

        // Source.
        if let Some(src) = match_source(tok) {
            info.source.get_or_insert_with(|| src.to_owned());
            mark_meta(i);
            i += 1;
            continue;
        }

        // Streaming provider (only treat short acronyms like NF/MAX as provider after title start).
        if i > 0 {
            if let Some(prov) = match_provider(tok) {
                info.provider.get_or_insert_with(|| prov.to_owned());
                mark_meta(i);
                i += 1;
                continue;
            }
        }

        // Video codec.
        if let Some(codec) = match_video_codec(tok) {
            info.video_codec.get_or_insert_with(|| codec.to_owned());
            mark_meta(i);
            i += 1;
            continue;
        }

        // Audio codec.
        if let Some(audio) = match_audio_codec(tok) {
            info.audio_codec.get_or_insert_with(|| audio.to_owned());
            mark_meta(i);
            i += 1;
            continue;
        }

        // Audio channels (single token like "5.1" or "7.1").
        if let Some(ch) = match_channels(tok) {
            info.audio_channels.get_or_insert_with(|| ch.to_owned());
            mark_meta(i);
            i += 1;
            continue;
        }

        // Release year (only after index 0 so titles starting with a year like "2001 A Space Odyssey"
        // keep "2001" in the title).
        if i > 0 {
            if let Some(year) = parse_year(tok) {
                info.year = Some(year);
                mark_meta(i);
                i += 1;
                continue;
            }
        }

        // Secondary quality tags that mark the end of the title even if not stored separately.
        if is_boundary_tag(tok) {
            mark_meta(i);
        }

        i += 1;
    }

    let title_end = first_meta_idx.unwrap_or(raw_tokens.len());
    info.title = raw_tokens[..title_end]
        .iter()
        .copied()
        .filter(|t| *t != "-")
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned();

    info
}

fn strip_known_extension(s: &str) -> &str {
    if let Some((stem, ext)) = s.rsplit_once('.') {
        if KNOWN_EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
        {
            return stem;
        }
    }
    s
}

fn split_release_group(s: &str) -> (&str, Option<String>) {
    let Some((left, right)) = s.rsplit_once('-') else {
        return (s, None);
    };

    let candidate = right.trim();
    if left.is_empty()
        || candidate.is_empty()
        || candidate.contains(['.', ' ', '_', '[', ']', '(', ')'])
        || is_known_hyphenated_suffix(left, candidate)
        || match_resolution(candidate).is_some()
        || match_source(candidate).is_some()
        || match_video_codec(candidate).is_some()
        || match_audio_codec(candidate).is_some()
        || parse_year(candidate).is_some()
    {
        return (s, None);
    }

    (left, Some(candidate.to_owned()))
}

fn is_known_hyphenated_suffix(left: &str, right: &str) -> bool {
    let left_tail = left
        .rsplit(['.', ' ', '_', '-', '[', ']', '(', ')'])
        .next()
        .unwrap_or("");
    matches!(
        (
            left_tail.to_ascii_lowercase().as_str(),
            right.to_ascii_lowercase().as_str()
        ),
        ("web", "dl" | "rip")
            | ("blu", "ray")
            | ("dts", "hd" | "x" | "ma")
            | ("h", "264" | "265")
            | ("dd", "p" | "plus")
            | ("10", "bit")
            | ("8", "bit")
    )
}

fn tokenize(s: &str) -> Vec<&str> {
    s.split(['.', '_', ' ', '[', ']', '(', ')'])
        .filter(|tok| !tok.is_empty())
        .collect()
}

fn parse_year(tok: &str) -> Option<u16> {
    if tok.len() != 4 || !tok.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: u16 = tok.parse().ok()?;
    (1900..=2099).contains(&year).then_some(year)
}

fn parse_season_episode(tok: &str) -> Option<(u32, Option<u32>)> {
    let bytes = tok.as_bytes();
    if bytes.len() >= 3 && bytes[0].eq_ignore_ascii_case(&b's') {
        let rest = &tok[1..];
        if let Some(e_pos) = rest.find(['e', 'E']) {
            let season: u32 = rest[..e_pos].parse().ok()?;
            let ep_part = &rest[e_pos + 1..];
            // Handle multi-episode like S01E01E02 or S01E01-E02 by taking the first episode number.
            let ep_digits: String = ep_part.chars().take_while(|c| c.is_ascii_digit()).collect();
            let episode: u32 = ep_digits.parse().ok()?;
            return Some((season, Some(episode)));
        } else if rest.bytes().all(|b| b.is_ascii_digit()) {
            let season: u32 = rest.parse().ok()?;
            return Some((season, None));
        }
    }

    // Handle `1x01` format.
    if let Some((s_str, e_str)) = tok.split_once(['x', 'X']) {
        if !s_str.is_empty()
            && !e_str.is_empty()
            && s_str.len() <= 2
            && e_str.len() <= 3
            && s_str.bytes().all(|b| b.is_ascii_digit())
            && e_str.bytes().all(|b| b.is_ascii_digit())
        {
            return Some((s_str.parse().ok()?, Some(e_str.parse().ok()?)));
        }
    }

    None
}

fn match_resolution(tok: &str) -> Option<&'static str> {
    match tok.to_ascii_lowercase().as_str() {
        "2160p" | "4k" | "uhd" => Some("2160p"),
        "1080p" => Some("1080p"),
        "1080i" => Some("1080i"),
        "720p" => Some("720p"),
        "576p" => Some("576p"),
        "480p" => Some("480p"),
        _ => None,
    }
}

fn match_source(tok: &str) -> Option<&'static str> {
    match tok.to_ascii_lowercase().as_str() {
        "remux" => Some("Remux"),
        "bluray" | "blu-ray" | "bdrip" | "brrip" => Some("BluRay"),
        "web-dl" | "webdl" => Some("WEB-DL"),
        "webrip" | "web-rip" => Some("WEBRip"),
        "hdtv" => Some("HDTV"),
        "dvdrip" | "dvd" => Some("DVDRip"),
        "cam" | "hdcam" => Some("CAM"),
        _ => None,
    }
}

fn match_provider(tok: &str) -> Option<&'static str> {
    match tok.to_ascii_uppercase().as_str() {
        "AMZN" => Some("AMZN"),
        "NF" => Some("NF"),
        "ATVP" => Some("ATVP"),
        "DSNP" => Some("DSNP"),
        "HMAX" | "MAX" => Some("MAX"),
        "HULU" => Some("HULU"),
        "PCOK" => Some("PCOK"),
        "PMTP" => Some("PMTP"),
        "CR" => Some("CR"),
        _ => None,
    }
}

fn match_video_codec(tok: &str) -> Option<&'static str> {
    match tok.to_ascii_lowercase().as_str() {
        "x265" => Some("x265"),
        "h265" | "h-265" | "hevc" => Some("HEVC"),
        "x264" => Some("x264"),
        "h264" | "h-264" | "avc" => Some("AVC"),
        "av1" => Some("AV1"),
        "vp9" => Some("VP9"),
        "xvid" => Some("XviD"),
        _ => None,
    }
}

fn match_two_token_video_codec(a: &str, b: &str) -> Option<&'static str> {
    if a.eq_ignore_ascii_case("h") {
        match b {
            "265" => return Some("HEVC"),
            "264" => return Some("AVC"),
            _ => {}
        }
    }
    None
}

fn match_audio_codec(tok: &str) -> Option<&'static str> {
    match tok.to_ascii_lowercase().as_str() {
        "truehd" => Some("TrueHD"),
        "dts-hd" | "dtshd" => Some("DTS-HD"),
        "dts-x" | "dtsx" => Some("DTS-X"),
        "dts" => Some("DTS"),
        "eac3" | "ddp" | "dd+" | "ddp5" | "ddp7" => Some("EAC3"),
        "ac3" | "dd" | "dd5" => Some("AC3"),
        "aac" => Some("AAC"),
        "flac" => Some("FLAC"),
        "opus" => Some("Opus"),
        "atmos" => Some("Atmos"),
        _ => None,
    }
}

fn match_two_token_audio(a: &str, b: &str) -> Option<&'static str> {
    if a.eq_ignore_ascii_case("dts-hd") && b.eq_ignore_ascii_case("ma") {
        return Some("DTS-HD MA");
    }
    None
}

fn match_channels(tok: &str) -> Option<&'static str> {
    match tok {
        "7.1" => Some("7.1"),
        "5.1" => Some("5.1"),
        "2.0" => Some("2.0"),
        "1.0" => Some("1.0"),
        _ => None,
    }
}

fn match_two_token_channels(a: &str, b: &str) -> Option<&'static str> {
    match (a, b) {
        ("7", "1") => Some("7.1"),
        ("5", "1") => Some("5.1"),
        ("2", "0") => Some("2.0"),
        ("1", "0") => Some("1.0"),
        _ => None,
    }
}

fn is_boundary_tag(tok: &str) -> bool {
    matches!(
        tok.to_ascii_lowercase().as_str(),
        "hdr"
            | "hdr10"
            | "hdr10+"
            | "dv"
            | "dovi"
            | "10bit"
            | "10-bit"
            | "proper"
            | "repack"
            | "extended"
            | "unrated"
            | "hybrid"
            | "multi"
            | "dual"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movie_release() {
        let info = parse("The.Matrix.1999.2160p.UHD.BluRay.x265-FraMeSToR.mkv");
        assert_eq!(info.title, "The Matrix");
        assert_eq!(info.year, Some(1999));
        assert_eq!(info.resolution.as_deref(), Some("2160p"));
        assert_eq!(info.source.as_deref(), Some("BluRay"));
        assert_eq!(info.video_codec.as_deref(), Some("x265"));
        assert_eq!(info.release_group.as_deref(), Some("FraMeSToR"));
    }

    #[test]
    fn parses_tv_show_episode() {
        let info = parse("Breaking.Bad.S01E01.1080p.BluRay.DTS.x264-CtrlHD.mkv");
        assert_eq!(info.title, "Breaking Bad");
        assert_eq!(info.season, Some(1));
        assert_eq!(info.episode, Some(1));
        assert_eq!(info.resolution.as_deref(), Some("1080p"));
        assert_eq!(info.audio_codec.as_deref(), Some("DTS"));
        assert_eq!(info.video_codec.as_deref(), Some("x264"));
        assert_eq!(info.release_group.as_deref(), Some("CtrlHD"));
    }

    #[test]
    fn parses_web_dl_with_provider_and_channels() {
        let info = parse("Dune.Part.Two.2024.2160p.AMZN.WEB-DL.DDP5.1.H.265-FLUX.mkv");
        assert_eq!(info.title, "Dune Part Two");
        assert_eq!(info.year, Some(2024));
        assert_eq!(info.resolution.as_deref(), Some("2160p"));
        assert_eq!(info.provider.as_deref(), Some("AMZN"));
        assert_eq!(info.source.as_deref(), Some("WEB-DL"));
        assert_eq!(info.video_codec.as_deref(), Some("HEVC"));
        assert_eq!(info.release_group.as_deref(), Some("FLUX"));
    }

    #[test]
    fn keeps_leading_year_in_title() {
        let info = parse("2001.A.Space.Odyssey.1968.2160p.UHD.BluRay.Remux.HEVC-CiNEPHiLES.mkv");
        assert_eq!(info.title, "2001 A Space Odyssey");
        assert_eq!(info.year, Some(1968));
        assert_eq!(info.source.as_deref(), Some("BluRay"));
        assert_eq!(info.video_codec.as_deref(), Some("HEVC"));
        assert_eq!(info.release_group.as_deref(), Some("CiNEPHiLES"));
    }
}
