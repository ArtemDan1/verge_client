//! Кадр: `[u32 LE длина payload][u8 тег][payload]`. JSON не используется
//! намеренно: служба работает с правами системы, и разбор — лишняя
//! поверхность атаки.

use std::io::{self, Read, Write};

pub const MAX_PAYLOAD: u32 = 8 * 1024 * 1024;
pub const PROTOCOL_VERSION: &str = "2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Cmd {
    Version = 1,
    /// `<сетевой сервис>\n<конфиг>`; на Windows сервис пустой.
    Start = 2,
    Stop = 3,
    Status = 4,
    Logs = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Rep {
    Ok = 1,
    Error = 2,
}

fn too_big() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "кадр больше 8 МиБ")
}

pub fn write_frame(w: &mut impl Write, tag: u8, payload: &[u8]) -> io::Result<()> {
    let length = u32::try_from(payload.len()).ok().filter(|l| *l <= MAX_PAYLOAD).ok_or_else(too_big)?;
    let mut frame = Vec::with_capacity(payload.len() + 5);
    frame.extend_from_slice(&length.to_le_bytes());
    frame.push(tag);
    frame.extend_from_slice(payload);
    w.write_all(&frame)
}

pub fn read_frame(r: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut header = [0; 5];
    r.read_exact(&mut header)?;
    let length = u32::from_le_bytes(header[..4].try_into().expect("4 байта"));
    if length > MAX_PAYLOAD {
        return Err(too_big());
    }
    let mut payload = vec![0; length as usize];
    r.read_exact(&mut payload)?;
    Ok((header[4], payload))
}
