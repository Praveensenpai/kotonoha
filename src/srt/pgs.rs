use super::pgs_render::compose_cue_image;
use anyhow::{bail, Result};
use std::collections::HashMap;

const SEGMENT_HEADER_LEN: usize = 13;
const PGS_MAGIC: [u8; 2] = *b"PG";
const SEG_PDS: u8 = 0x14;
const SEG_ODS: u8 = 0x15;
const SEG_PCS: u8 = 0x16;
const SEG_END: u8 = 0x80;
const FALLBACK_EOF_DURATION_MS: u64 = 4_000;
const MAX_CUE_DURATION_MS: u64 = 20_000;

#[derive(Debug, Clone)]
pub(super) struct PgsCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub bitmap_hash: u64,
}

#[derive(Debug, Clone)]
pub(super) struct PgsBitmap {
    pub width: u16,
    pub height: u16,
    pub pgm_bytes: Vec<u8>,
}

#[derive(Debug)]
pub(super) struct DecodedSup {
    pub cues: Vec<PgsCue>,
    pub bitmaps: HashMap<u64, PgsBitmap>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct PaletteEntry {
    pub y: u8,
    pub alpha: u8,
}

#[derive(Debug, Clone)]
pub(super) struct CompositionObject {
    pub object_id: u16,
    pub x: u16,
    pub y: u16,
    pub crop: Option<(u16, u16, u16, u16)>,
}

#[derive(Debug, Clone)]
pub(super) struct PcsData {
    pub pts_ms: u64,
    pub composition_state: u8,
    pub palette_id: u8,
    pub objects: Vec<CompositionObject>,
}

#[derive(Debug, Clone)]
pub(super) struct ObjectBuffer {
    pub width: u16,
    pub height: u16,
    pub rle_data: Vec<u8>,
    pub complete: bool,
}

#[derive(Default)]
struct PgsDecoderState {
    palettes: HashMap<u8, [PaletteEntry; 256]>,
    objects: HashMap<u16, ObjectBuffer>,
    current_pcs: Option<PcsData>,
    pending_cue: Option<PendingCue>,
    finished_cues: Vec<PgsCue>,
    bitmaps: HashMap<u64, PgsBitmap>,
}

struct PendingCue {
    start_ms: u64,
    bitmap_hash: u64,
}

pub(super) fn decode_sup_cues(bytes: &[u8]) -> Result<DecodedSup> {
    if bytes.len() < SEGMENT_HEADER_LEN || bytes[0..2] != PGS_MAGIC {
        bail!("Invalid .sup file: missing Blu-ray PGS 'PG' segment header");
    }

    let mut state = PgsDecoderState::default();
    let mut offset = 0;

    while offset + SEGMENT_HEADER_LEN <= bytes.len() {
        if bytes[offset..offset + 2] != PGS_MAGIC {
            bail!("Corrupt PGS segment at byte offset {}", offset);
        }
        let pts_ms = read_u32_be(bytes, offset + 2) as u64 / 90;
        let seg_type = bytes[offset + 10];
        let payload_len = read_u16_be(bytes, offset + 11) as usize;
        let payload_start = offset + SEGMENT_HEADER_LEN;
        let payload_end = payload_start + payload_len;
        if payload_end > bytes.len() {
            break;
        }
        process_segment(
            &mut state,
            seg_type,
            pts_ms,
            &bytes[payload_start..payload_end],
        );
        offset = payload_end;
    }

    if let Some(pending) = state.pending_cue.take() {
        state.finished_cues.push(PgsCue {
            start_ms: pending.start_ms,
            end_ms: pending.start_ms + FALLBACK_EOF_DURATION_MS,
            bitmap_hash: pending.bitmap_hash,
        });
    }

    Ok(DecodedSup {
        cues: state.finished_cues,
        bitmaps: state.bitmaps,
    })
}

fn handle_pcs_segment(state: &mut PgsDecoderState, pts_ms: u64, payload: &[u8]) {
    let Some(pcs) = parse_pcs(pts_ms, payload) else {
        return;
    };
    if pcs.composition_state == 0x80 {
        state.palettes.clear();
        state.objects.clear();
    }
    state.current_pcs = Some(pcs);
}

fn process_segment(state: &mut PgsDecoderState, seg_type: u8, pts_ms: u64, payload: &[u8]) {
    match seg_type {
        SEG_PCS => handle_pcs_segment(state, pts_ms, payload),
        SEG_PDS => parse_pds(payload, &mut state.palettes),
        SEG_ODS => parse_ods(payload, &mut state.objects),
        SEG_END => finalize_display_set(state),
        _ => {}
    }
}

fn parse_pcs(pts_ms: u64, payload: &[u8]) -> Option<PcsData> {
    if payload.len() < 11 {
        return None;
    }
    let composition_state = payload[7];
    let palette_id = payload[9];
    let count = payload[10] as usize;
    let mut objects = Vec::with_capacity(count);
    let mut idx = 11;

    for _ in 0..count {
        if idx + 8 > payload.len() {
            break;
        }
        let object_id = read_u16_be(payload, idx);
        let cropped = (payload[idx + 3] & 0x80) != 0;
        let x = read_u16_be(payload, idx + 4);
        let y = read_u16_be(payload, idx + 6);
        idx += 8;

        let crop = if cropped {
            if idx + 8 > payload.len() {
                break;
            }
            let rect = (
                read_u16_be(payload, idx),
                read_u16_be(payload, idx + 2),
                read_u16_be(payload, idx + 4),
                read_u16_be(payload, idx + 6),
            );
            idx += 8;
            Some(rect)
        } else {
            None
        };

        objects.push(CompositionObject {
            object_id,
            x,
            y,
            crop,
        });
    }

    Some(PcsData {
        pts_ms,
        composition_state,
        palette_id,
        objects,
    })
}

fn parse_pds(payload: &[u8], palettes: &mut HashMap<u8, [PaletteEntry; 256]>) {
    if payload.len() < 2 {
        return;
    }
    let entries = palettes
        .entry(payload[0])
        .or_insert([PaletteEntry::default(); 256]);
    for chunk in payload[2..].as_chunks::<5>().0 {
        entries[chunk[0] as usize] = PaletteEntry {
            y: chunk[1],
            alpha: chunk[4],
        };
    }
}

fn parse_ods(payload: &[u8], objects: &mut HashMap<u16, ObjectBuffer>) {
    if payload.len() < 4 {
        return;
    }
    let object_id = read_u16_be(payload, 0);
    let seq_flag = payload[3];
    let is_first = (seq_flag & 0x80) != 0;
    let is_last = (seq_flag & 0x40) != 0;

    if is_first {
        if payload.len() < 11 {
            return;
        }
        objects.insert(
            object_id,
            ObjectBuffer {
                width: read_u16_be(payload, 7),
                height: read_u16_be(payload, 9),
                rle_data: payload[11..].to_vec(),
                complete: is_last,
            },
        );
    } else if let Some(buf) = objects.get_mut(&object_id) {
        buf.rle_data.extend_from_slice(&payload[4..]);
        if is_last {
            buf.complete = true;
        }
    }
}

fn finalize_display_set(state: &mut PgsDecoderState) {
    let Some(pcs) = state.current_pcs.take() else {
        return;
    };

    if let Some(pending) = state.pending_cue.take() {
        let raw_end = pcs.pts_ms.max(pending.start_ms + 100);
        let end_ms = raw_end.min(pending.start_ms + MAX_CUE_DURATION_MS);
        state.finished_cues.push(PgsCue {
            start_ms: pending.start_ms,
            end_ms,
            bitmap_hash: pending.bitmap_hash,
        });
    }

    if pcs.objects.is_empty() {
        return;
    }

    let Some(palette) = state.palettes.get(&pcs.palette_id) else {
        return;
    };
    if let Some(img) = compose_cue_image(&pcs.objects, palette, &state.objects) {
        let hash = img.bitmap_hash;
        state.bitmaps.entry(hash).or_insert(PgsBitmap {
            width: img.width,
            height: img.height,
            pgm_bytes: img.pgm_bytes,
        });
        state.pending_cue = Some(PendingCue {
            start_ms: pcs.pts_ms,
            bitmap_hash: hash,
        });
    }
}

fn read_u16_be(bytes: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_u32_be(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}
