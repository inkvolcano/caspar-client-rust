//! Just enough MPEG transport stream to know what a stream carries before a
//! decoder is started on it: the program map, read for its video and audio
//! tracks.
//!
//! The Live panel receives the server's UDP datagrams itself and hands them to
//! the decoder. Reading the program map on the way through is what lets it
//! list the audio tracks (the Audio Track menu) and start an audio decoder
//! only when there is audio, without asking the decoder to guess.

const PACKET: usize = 188;
const SYNC: u8 = 0x47;

#[derive(Debug, Clone, PartialEq, Eq)]
/// A track in an MPEG transport stream's program map.
pub struct TsTrack {
    /// Its packet id.
    pub pid: u16,
    /// Its stream type.
    pub stream_type: u8,
}

impl TsTrack {
    /// Whether it is audio.
    pub fn is_audio(&self) -> bool {
        // MPEG-1/2 audio, AAC (ADTS and LATM), AC-3, E-AC-3.
        matches!(self.stream_type, 0x03 | 0x04 | 0x0f | 0x11 | 0x81 | 0x87)
    }

    /// Whether it is video.
    pub fn is_video(&self) -> bool {
        // MPEG-1/2 video, MPEG-4 part 2, H.264, HEVC.
        matches!(self.stream_type, 0x01 | 0x02 | 0x10 | 0x1b | 0x24)
    }

    /// Its codec, for the Audio Track menu.
    pub fn codec_name(&self) -> &'static str {
        match self.stream_type {
            0x01 | 0x02 => "MPEG video",
            0x03 | 0x04 => "MPEG audio",
            0x0f | 0x11 => "AAC",
            0x10 => "MPEG-4 video",
            0x1b => "H.264",
            0x24 => "HEVC",
            0x81 => "AC-3",
            0x87 => "E-AC-3",
            _ => "data",
        }
    }
}

/// Fed the stream as it arrives; knows the tracks once a program map has gone
/// past.
#[derive(Debug, Default)]
pub struct ProgramScanner {
    carry: Vec<u8>,
    pmt_pid: Option<u16>,
    tracks: Option<Vec<TsTrack>>,
}

impl ProgramScanner {
    /// A scanner that has seen nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// The tracks, once the program map has been read.
    pub fn tracks(&self) -> Option<&[TsTrack]> {
        self.tracks.as_deref()
    }

    /// Reads `data`, looking for the program map.
    pub fn feed(&mut self, data: &[u8]) {
        if self.tracks.is_some() {
            return;
        }
        self.carry.extend_from_slice(data);

        let mut at = 0;
        while self.carry.len() - at >= PACKET {
            if self.carry[at] != SYNC {
                // Out of step: move on to the next byte that could start a packet.
                at += 1;
                continue;
            }
            let packet: [u8; PACKET] = self.carry[at..at + PACKET]
                .try_into()
                .expect("a whole packet");
            self.packet(&packet);
            at += PACKET;
            if self.tracks.is_some() {
                self.carry.clear();
                return;
            }
        }
        self.carry.drain(..at);
    }

    fn packet(&mut self, packet: &[u8; PACKET]) {
        let payload_start = packet[1] & 0x40 != 0;
        let pid = (((packet[1] & 0x1f) as u16) << 8) | packet[2] as u16;
        let adaptation = (packet[3] >> 4) & 0x3;
        if !payload_start || adaptation & 0x1 == 0 {
            return;
        }

        let mut at = 4;
        if adaptation & 0x2 != 0 {
            at += 1 + packet[4] as usize;
        }
        if at >= PACKET {
            return;
        }
        // A section starts after the pointer field.
        at += 1 + packet[at] as usize;
        if at + 8 > PACKET {
            return;
        }
        let section = &packet[at..];

        if pid == 0 && section[0] == 0x00 {
            self.program_association(section);
        } else if Some(pid) == self.pmt_pid && section[0] == 0x02 {
            self.program_map(section);
        }
    }

    fn program_association(&mut self, section: &[u8]) {
        let length = ((((section[1] & 0x0f) as usize) << 8) | section[2] as usize)
            .min(section.len().saturating_sub(3));
        // Entries run from byte 8 to four bytes (the CRC) before the end.
        let end = (3 + length).saturating_sub(4);
        let mut at = 8;
        while at + 4 <= end {
            let program = ((section[at] as u16) << 8) | section[at + 1] as u16;
            let pid = (((section[at + 2] & 0x1f) as u16) << 8) | section[at + 3] as u16;
            if program != 0 {
                self.pmt_pid = Some(pid);
                return;
            }
            at += 4;
        }
    }

    fn program_map(&mut self, section: &[u8]) {
        if section.len() < 12 {
            return;
        }
        let length = ((((section[1] & 0x0f) as usize) << 8) | section[2] as usize)
            .min(section.len().saturating_sub(3));
        let end = (3 + length).saturating_sub(4);
        let program_info = (((section[10] & 0x0f) as usize) << 8) | section[11] as usize;
        let mut at = 12 + program_info;
        let mut tracks = Vec::new();
        while at + 5 <= end {
            let stream_type = section[at];
            let pid = (((section[at + 1] & 0x1f) as u16) << 8) | section[at + 2] as u16;
            let info = (((section[at + 3] & 0x0f) as usize) << 8) | section[at + 4] as usize;
            tracks.push(TsTrack { pid, stream_type });
            at += 5 + info;
        }
        self.tracks = Some(tracks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section_packet(pid: u16, section: &[u8]) -> Vec<u8> {
        let mut packet = vec![SYNC, 0x40 | (pid >> 8) as u8, pid as u8, 0x10, 0x00];
        packet.extend_from_slice(section);
        packet.resize(PACKET, 0xff);
        packet
    }

    fn pat(pmt_pid: u16) -> Vec<u8> {
        let mut s = vec![0x00, 0xb0, 13, 0x00, 0x01, 0xc1, 0x00, 0x00];
        s.extend_from_slice(&[0x00, 0x01, 0xe0 | (pmt_pid >> 8) as u8, pmt_pid as u8]);
        s.extend_from_slice(&[0, 0, 0, 0]); // CRC, not checked
        section_packet(0, &s)
    }

    fn pmt(pid: u16, streams: &[(u8, u16)]) -> Vec<u8> {
        let length = 9 + streams.len() * 5 + 4;
        let mut s = vec![
            0x02,
            0xb0,
            length as u8,
            0x00,
            0x01,
            0xc1,
            0x00,
            0x00,
            0xe1,
            0x00,
            0xf0,
            0x00,
        ];
        for (stream_type, stream_pid) in streams {
            s.extend_from_slice(&[
                *stream_type,
                0xe0 | (stream_pid >> 8) as u8,
                *stream_pid as u8,
                0xf0,
                0x00,
            ]);
        }
        s.extend_from_slice(&[0, 0, 0, 0]);
        section_packet(pid, &s)
    }

    #[test]
    fn the_tracks_are_known_once_the_program_map_has_passed() {
        let mut scanner = ProgramScanner::new();
        scanner.feed(&pat(0x1000));
        assert!(
            scanner.tracks().is_none(),
            "the association table alone says nothing about tracks"
        );
        scanner.feed(&pmt(0x1000, &[(0x1b, 0x100), (0x03, 0x101)]));

        let tracks = scanner.tracks().expect("the program map was read");
        assert_eq!(tracks.len(), 2);
        assert!(
            tracks[0].is_video() && tracks[0].pid == 0x100 && tracks[0].codec_name() == "H.264"
        );
        assert!(tracks[1].is_audio() && tracks[1].pid == 0x101);
    }

    #[test]
    fn datagrams_that_split_packets_and_start_mid_stream_are_put_back_together() {
        let mut stream = vec![0x12, 0x34, 0x56]; // joined in the middle of a packet
        stream.extend(pat(0x1000));
        stream.extend(pmt(0x1000, &[(0x1b, 0x100)]));

        let mut scanner = ProgramScanner::new();
        for chunk in stream.chunks(50) {
            scanner.feed(chunk);
        }
        assert_eq!(scanner.tracks().map(|t| t.len()), Some(1));
    }

    #[test]
    fn a_video_only_stream_has_no_audio_track() {
        let mut scanner = ProgramScanner::new();
        scanner.feed(&pat(0x20));
        scanner.feed(&pmt(0x20, &[(0x1b, 0x100)]));
        assert!(!scanner.tracks().unwrap().iter().any(TsTrack::is_audio));
    }
}
