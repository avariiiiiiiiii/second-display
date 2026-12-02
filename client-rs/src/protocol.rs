//! Wire protocol implementation for the SecondDisplay client.
//!
//! Zero dependencies: pure std framing with reusable payload buffers.

use std::io::{self, Read, Write};

pub const HELLO: u8 = 0x01;
pub const READY: u8 = 0x02;
pub const VIDEO: u8 = 0x10;
pub const CURSOR: u8 = 0x11;
pub const TOUCH: u8 = 0x20;
pub const KEY: u8 = 0x22;
pub const PING: u8 = 0x30;

pub const CODEC_H265: u8 = 2;

const HEADER_SIZE: usize = 5;
const MAX_PACKET: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct Ready {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: u32,
    pub codec: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct CursorHeader {
    pub visible: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub fn write_packet(w: &mut impl Write, ty: u8, payload: &[u8]) -> io::Result<()> {
    let mut header = [0u8; HEADER_SIZE];
    header[0] = ty;
    header[1..5].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    w.write_all(&header)?;
    w.write_all(payload)?;
    w.flush()?;
    Ok(())
}

pub fn write_hello(
    w: &mut impl Write,
    width: u32,
    height: u32,
    density: u32,
    refresh_rate: u32,
) -> io::Result<()> {
    let mut buf = [0u8; 16];
    buf[0..4].copy_from_slice(&width.to_le_bytes());
    buf[4..8].copy_from_slice(&height.to_le_bytes());
    buf[8..12].copy_from_slice(&density.to_le_bytes());
    buf[12..16].copy_from_slice(&refresh_rate.to_le_bytes());
    write_packet(w, HELLO, &buf)
}

pub fn write_touch(
    w: &mut impl Write,
    action: u8,
    pointer_id: u8,
    x: f32,
    y: f32,
) -> io::Result<()> {
    let mut buf = [0u8; 10];
    buf[0] = action;
    buf[1] = pointer_id;
    buf[2..6].copy_from_slice(&x.to_le_bytes());
    buf[6..10].copy_from_slice(&y.to_le_bytes());
    write_packet(w, TOUCH, &buf)
}

pub fn write_key(
    w: &mut impl Write,
    action: u8,
    key_code: u16,
    meta_state: u32,
    scan_code: u16,
) -> io::Result<()> {
    let mut buf = [0u8; 9];
    buf[0] = action;
    buf[1..3].copy_from_slice(&key_code.to_le_bytes());
    buf[3..7].copy_from_slice(&meta_state.to_le_bytes());
    buf[7..9].copy_from_slice(&scan_code.to_le_bytes());
    write_packet(w, KEY, &buf)
}

/// Reads the next packet into `payload` without reallocating when `payload` has capacity.
pub fn read_packet_into(
    s: &mut impl Read,
    header: &mut [u8; HEADER_SIZE],
    payload: &mut Vec<u8>,
) -> io::Result<u8> {
    s.read_exact(header)?;
    let ty = header[0];
    let len = u32::from_le_bytes(header[1..5].try_into().unwrap()) as usize;
    if len > MAX_PACKET {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "packet too large"));
    }
    payload.resize(len, 0);
    if len > 0 {
        s.read_exact(payload)?;
    }
    Ok(ty)
}

pub fn parse_ready(p: &[u8]) -> Option<Ready> {
    if p.len() < 13 {
        return None;
    }
    Some(Ready {
        width: u32::from_le_bytes(p[0..4].try_into().ok()?),
        height: u32::from_le_bytes(p[4..8].try_into().ok()?),
        refresh_rate: u32::from_le_bytes(p[8..12].try_into().ok()?),
        codec: p[12],
    })
}

pub fn parse_video_slice(p: &[u8]) -> Option<(i64, bool, &[u8])> {
    if p.len() < 9 {
        return None;
    }
    let pts_micros = i64::from_le_bytes(p[0..8].try_into().ok()?);
    let keyframe = (p[8] & 1) != 0;
    Some((pts_micros, keyframe, &p[9..]))
}

pub fn parse_cursor_slice(p: &[u8]) -> Option<(CursorHeader, &[u8])> {
    if p.len() < 17 {
        return None;
    }
    let visible = p[0] != 0;
    let x = i32::from_le_bytes(p[1..5].try_into().ok()?);
    let y = i32::from_le_bytes(p[5..9].try_into().ok()?);
    let width = i32::from_le_bytes(p[9..13].try_into().ok()?);
    let height = i32::from_le_bytes(p[13..17].try_into().ok()?);
    Some((
        CursorHeader {
            visible,
            x,
            y,
            width,
            height,
        },
        &p[17..],
    ))
}
