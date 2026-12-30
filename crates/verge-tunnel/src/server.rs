//! Разговор с одним клиентом.

use std::io::{Read, Write};
use std::sync::{Mutex, MutexGuard};

use crate::protocol::{Cmd, PROTOCOL_VERSION, Rep, read_frame, write_frame};
use crate::tunnel::Tunnel;

fn lock(tunnel: &Mutex<Tunnel>) -> MutexGuard<'_, Tunnel> {
    tunnel.lock().unwrap_or_else(|e| e.into_inner())
}

/// Обслуживает клиента до обрыва. Обрыв того, кто поднял туннель, гасит его:
/// приложение умерло, а трафик системы не должен остаться в туннеле.
pub fn serve(mut stream: impl Read + Write, tunnel: &Mutex<Tunnel>, client: u64) {
    while let Ok((tag, payload)) = read_frame(&mut stream) {
        let reply = match tag {
            t if t == Cmd::Version as u8 => Ok(PROTOCOL_VERSION.to_string()),
            t if t == Cmd::Start as u8 => start(tunnel, client, &payload),
            t if t == Cmd::Stop as u8 => {
                lock(tunnel).stop();
                Ok(String::new())
            }
            t if t == Cmd::Status as u8 => Ok(lock(tunnel).status()),
            t if t == Cmd::Logs as u8 => Ok(lock(tunnel).take_logs()),
            _ => {
                let _ = write_frame(&mut stream, Rep::Error as u8, b"unknown command");
                break;
            }
        };
        let (rep, text) = match reply {
            Ok(text) => (Rep::Ok, text),
            Err(text) => (Rep::Error, text),
        };
        if write_frame(&mut stream, rep as u8, text.as_bytes()).is_err() {
            break;
        }
    }
    let mut tunnel = lock(tunnel);
    if tunnel.owner == Some(client) {
        tunnel.stop();
    }
}

fn start(tunnel: &Mutex<Tunnel>, client: u64, payload: &[u8]) -> Result<String, String> {
    let (service, config) = std::str::from_utf8(payload)
        .ok()
        .and_then(|text| text.split_once('\n'))
        .ok_or("bad start request")?;
    let mut tunnel = lock(tunnel);
    tunnel.start(service, config)?;
    tunnel.owner = Some(client);
    Ok(String::new())
}
