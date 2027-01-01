//! Минимальный HLS: разбор m3u8-плейлистов и извлечение аудио из MPEG-TS
//! (используется для SoundCloud-треков, у которых нет progressive-потока).

#[derive(Debug, Clone, PartialEq)]
pub enum TsAudioKind {
    /// AAC в ADTS-кадрах.
    AdtsAac,
    /// MPEG-аудио (mp3).
    MpegAudio,
}

pub enum M3u8 {
    /// Master-плейлист: список вариантов (bandwidth, url).
    Master { variants: Vec<(u64, String)> },
    /// Media-плейлист: init-сегмент (fMP4) + сегменты.
    Media {
        init: Option<String>,
        segments: Vec<String>,
    },
}

pub fn parse_m3u8(text: &str) -> Result<M3u8, String> {
    let mut variants: Vec<(u64, String)> = Vec::new();
    let mut segments: Vec<String> = Vec::new();
    let mut init: Option<String> = None;
    let mut pending_bw: Option<u64> = None;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXT-X-STREAM-INF") {
            pending_bw = attr_u64(line, "BANDWIDTH");
            continue;
        }
        if line.starts_with("#EXT-X-MAP") {
            if let Some(u) = attr_str(line, "URI") {
                init = Some(u);
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(bw) = pending_bw.take() {
            variants.push((bw, line.to_string()));
        } else {
            segments.push(line.to_string());
        }
    }

    if !variants.is_empty() {
        Ok(M3u8::Master { variants })
    } else if !segments.is_empty() {
        Ok(M3u8::Media { init, segments })
    } else {
        Err("m3u8 не содержит сегментов".into())
    }
}

fn attr_str(line: &str, key: &str) -> Option<String> {
    let pat = format!("{key}=\"");
    let i = line.find(&pat)? + pat.len();
    let rest = &line[i..];
    let j = rest.find('"')?;
    Some(rest[..j].to_string())
}

fn attr_u64(line: &str, key: &str) -> Option<u64> {
    let pat = format!("{key}=");
    let i = line.find(&pat)? + pat.len();
    let rest = &line[i..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Склейка относительного URL с базовым.
pub fn join_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    let scheme_end = match base.find("://") {
        Some(i) => i + 3,
        None => return rel.to_string(),
    };
    let host_end = base[scheme_end..]
        .find('/')
        .map(|i| scheme_end + i)
        .unwrap_or(base.len());
    let origin = &base[..host_end];
    if rel.starts_with('/') {
        return format!("{origin}{rel}");
    }
    let slash = base.rfind('/').unwrap_or(0);
    let dir = if slash >= host_end && slash > scheme_end {
        &base[..slash]
    } else {
        origin
    };
    format!("{dir}/{rel}")
}

/// Разбор заголовка TS-пакета. Возвращает (pid, pusi, afc, начало payload).
#[inline]
fn ts_header(pkt: &[u8]) -> Option<(u16, bool, u8, usize)> {
    if pkt.len() < 4 || pkt[0] != 0x47 {
        return None;
    }
    let pid = (((pkt[1] & 0x1F) as u16) << 8) | pkt[2] as u16;
    let pusi = (pkt[1] & 0x40) != 0;
    let afc = (pkt[3] >> 4) & 0x3;
    let mut p = 4usize;
    if afc & 2 != 0 {
        if pkt.len() < 5 {
            return None;
        }
        let af_len = pkt[4] as usize;
        p = 5 + af_len;
    }
    if p >= pkt.len() {
        return None;
    }
    Some((pid, pusi, afc, p))
}

fn parse_pat(payload: &[u8]) -> Option<u16> {
    if payload.is_empty() {
        return None;
    }
    let ptr = payload[0] as usize;
    let s = payload.get(1 + ptr..)?;
    if s.len() < 12 || s[0] != 0x00 {
        return None;
    }
    let section_len = (((s[1] & 0x0F) as usize) << 8) | s[2] as usize;
    let end = (3 + section_len).min(s.len());
    let mut i = 8;
    while i + 4 <= end {
        let program = ((s[i] as u16) << 8) | s[i + 1] as u16;
        let pid = (((s[i + 2] & 0x1F) as u16) << 8) | s[i + 3] as u16;
        if program != 0 {
            return Some(pid);
        }
        i += 4;
    }
    None
}

fn parse_pmt(payload: &[u8]) -> Option<(u16, TsAudioKind)> {
    if payload.is_empty() {
        return None;
    }
    let ptr = payload[0] as usize;
    let s = payload.get(1 + ptr..)?;
    if s.len() < 16 || s[0] != 0x02 {
        return None;
    }
    let section_len = (((s[1] & 0x0F) as usize) << 8) | s[2] as usize;
    let end = (3 + section_len).min(s.len());
    let pil = (((s[10] & 0x0F) as usize) << 8) | s[11] as usize;
    let mut i = 12 + pil;
    while i + 5 <= end {
        let stream_type = s[i];
        let pid = (((s[i + 1] & 0x1F) as u16) << 8) | s[i + 2] as u16;
        let esil = (((s[i + 3] & 0x0F) as usize) << 8) | s[i + 4] as usize;
        let kind = match stream_type {
            0x0F | 0x11 => Some(TsAudioKind::AdtsAac),
            0x03 | 0x04 => Some(TsAudioKind::MpegAudio),
            _ => None,
        };
        if let Some(k) = kind {
            return Some((pid, k));
        }
        i += 5 + esil;
    }
    None
}

fn strip_pes_header(p: &[u8]) -> Option<&[u8]> {
    if p.len() < 9 || p[0] != 0 || p[1] != 0 || p[2] != 1 {
        return None;
    }
    let stream_id = p[3];
    if !(0xC0..=0xDF).contains(&stream_id) {
        return None;
    }
    let hdr = 9 + (p[8] as usize);
    if hdr > p.len() {
        return None;
    }
    Some(&p[hdr..])
}

fn sniff_kind(p: &[u8]) -> TsAudioKind {
    if p.len() > 1 && p[0] == 0xFF && (p[1] & 0xF0) == 0xF0 {
        // 0xF1.. — типично ADTS (AAC LC), 0xFB/FA/F3/F2 — MPEG-аудио.
        if p[1] == 0xF1 || p[1] == 0xF5 || (p[1] & 0x06) == 0 {
            return TsAudioKind::AdtsAac;
        }
        return TsAudioKind::MpegAudio;
    }
    TsAudioKind::AdtsAac
}

/// Извлекает аудиопоток из MPEG-TS. Возвращает тип и сырые аудиоданные
/// (ADTS-кадры или mp3-кадры), готовые к записи в файл.
pub fn extract_audio(data: &[u8]) -> Result<(TsAudioKind, Vec<u8>), String> {
    // Проход 1: PAT → PMT → аудио PID.
    let mut pmt_pid: Option<u16> = None;
    let mut audio: Option<(u16, TsAudioKind)> = None;
    let mut i = 0usize;
    while i + 188 <= data.len() {
        let pkt = &data[i..i + 188];
        let Some((pid, pusi, _afc, p)) = ts_header(pkt) else {
            i += 1;
            continue;
        };
        let payload = &pkt[p..];
        if pmt_pid.is_none() && pid == 0 && pusi {
            if let Some(pmt) = parse_pat(payload) {
                pmt_pid = Some(pmt);
            }
        } else if let Some(pp) = pmt_pid {
            if pid == pp && pusi && audio.is_none() {
                if let Some(found) = parse_pmt(payload) {
                    audio = Some(found);
                }
            }
        }
        if audio.is_some() {
            break;
        }
        i += 188;
    }

    let (audio_pid, kind) = match audio {
        Some(a) => a,
        None => fallback_find_audio(data)?,
    };

    // Проход 2: сборка PES-нагрузок выбранного PID.
    let mut out: Vec<u8> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut in_pes = false;
    let mut i = 0usize;
    while i + 188 <= data.len() {
        let pkt = &data[i..i + 188];
        let Some((pid, pusi, _afc, p)) = ts_header(pkt) else {
            i += 1;
            continue;
        };
        if pid != audio_pid {
            i += 188;
            continue;
        }
        let payload = &pkt[p..];
        if pusi && payload.len() > 3 && payload[0] == 0 && payload[1] == 0 && payload[2] == 1 {
            if in_pes {
                out.extend_from_slice(&cur);
                cur.clear();
            }
            if let Some(pay) = strip_pes_header(payload) {
                cur.extend_from_slice(pay);
                in_pes = true;
            } else {
                in_pes = false;
            }
        } else if in_pes {
            cur.extend_from_slice(payload);
        }
        i += 188;
    }
    if in_pes && !cur.is_empty() {
        out.extend_from_slice(&cur);
    }

    if out.is_empty() {
        return Err("не удалось извлечь аудио из TS-потока".into());
    }
    let kind = if out.len() > 1 && out[0] == 0xFF {
        sniff_kind(&out)
    } else {
        kind
    };
    Ok((kind, out))
}

fn fallback_find_audio(data: &[u8]) -> Result<(u16, TsAudioKind), String> {
    let mut i = 0usize;
    while i + 188 <= data.len() {
        let pkt = &data[i..i + 188];
        let Some((pid, pusi, _afc, p)) = ts_header(pkt) else {
            i += 1;
            continue;
        };
        let payload = &pkt[p..];
        if pusi
            && payload.len() > 9
            && payload[0] == 0
            && payload[1] == 0
            && payload[2] == 1
            && (0xC0..=0xDF).contains(&payload[3])
        {
            let kind = strip_pes_header(payload)
                .map(sniff_kind)
                .unwrap_or(TsAudioKind::AdtsAac);
            return Ok((pid, kind));
        }
        i += 188;
    }
    Err("аудиопоток в TS не найден".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pes_packet(stream_id: u8, payload: &[u8], seq: u8) -> Vec<u8> {
        // PES: 00 00 01 sid len=0 flags hdr_len=0 payload
        let mut pes = vec![0x00, 0x00, 0x01, stream_id, 0x00, 0x00, 0x80, 0x00, 0x00];
        pes.extend_from_slice(payload);
        let mut ts = vec![0x47u8];
        let pid = 0x101u16;
        ts.push(((pid >> 8) as u8 & 0x1F) | 0x40); // PUSI
        ts.push((pid & 0xFF) as u8);
        let stuff = 184usize.saturating_sub(pes.len());
        if stuff > 0 {
            ts.push(0x30 | (seq & 0x0F)); // AFC = adaptation + payload
            ts.push((stuff - 1) as u8); // длина adaptation field
            for _ in 0..(stuff - 1) {
                ts.push(0xFF); // набивка внутри adaptation field
            }
        } else {
            ts.push(0x10 | (seq & 0x0F)); // только payload
        }
        ts.extend_from_slice(&pes);
        ts
    }

    #[test]
    fn extract_adts() {
        // «ADTS»-кадр + PES-сборка из двух TS-пакетов
        let mut data = vec![];
        data.extend_from_slice(&pes_packet(0xC0, &[0xFF, 0xF1, 0x50, 0x80], 0));
        data.extend_from_slice(&pes_packet(0xC0, &[0xFF, 0xF1, 0x50, 0x81], 1));
        let (kind, out) = extract_audio(&data).expect("extract");
        assert_eq!(kind, TsAudioKind::AdtsAac);
        assert_eq!(out, vec![0xFF, 0xF1, 0x50, 0x80, 0xFF, 0xF1, 0x50, 0x81]);
    }

    #[test]
    fn m3u8_parse() {
        let text = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:4.0,\nseg1.m4s\n#EXTINF:4.0,\nseg2.m4s\n";
        match parse_m3u8(text).unwrap() {
            M3u8::Media { init, segments } => {
                assert_eq!(init.as_deref(), Some("init.mp4"));
                assert_eq!(segments.len(), 2);
            }
            _ => panic!("expected media"),
        }
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=128000\nv128.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=64000\nv64.m3u8\n";
        match parse_m3u8(master).unwrap() {
            M3u8::Master { variants } => assert_eq!(variants.len(), 2),
            _ => panic!("expected master"),
        }
    }

    #[test]
    fn join() {
        assert_eq!(
            join_url("https://x.io/a/b.m3u8", "s0.ts"),
            "https://x.io/a/s0.ts"
        );
        assert_eq!(
            join_url("https://x.io/a/b.m3u8", "/abs"),
            "https://x.io/abs"
        );
        assert_eq!(join_url("https://x.io", "r"), "https://x.io/r");
        assert_eq!(
            join_url("https://x.io/a/b", "https://y.io/z"),
            "https://y.io/z"
        );
    }
}
