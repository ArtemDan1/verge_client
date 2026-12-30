//! Клиент привилегированной части. Соединение держится всё время туннеля:
//! его обрыв — приложение умерло, и туннель гасится.

use std::io;
use std::path::Path;
use std::time::Duration;

use crate::protocol::{Cmd, PROTOCOL_VERSION, Rep, read_frame, write_frame};

#[cfg(unix)]
pub const ADDRESS: &str = "/var/run/com.singboxclient.helper.sock";
#[cfg(windows)]
pub const ADDRESS: &str = r"\\.\pipe\verge-tunnel";

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Stopped(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// Нет демона (службы) или он не отвечает.
    Unavailable,
    /// Отвечает, но протокол старый.
    Outdated,
    Refused(String),
}

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = pipe::Pipe;

#[cfg(unix)]
fn open(path: &Path, reply: Duration) -> io::Result<Stream> {
    let stream = Stream::connect(path)?;
    stream.set_read_timeout(Some(reply))?;
    stream.set_write_timeout(Some(reply))?;
    Ok(stream)
}

#[cfg(unix)]
fn set_timeout(stream: &mut Stream, timeout: Duration) -> io::Result<()> {
    stream.set_read_timeout(Some(timeout))
}

#[cfg(windows)]
fn open(path: &Path, reply: Duration) -> io::Result<Stream> {
    pipe::Pipe::open(path, reply)
}

#[cfg(windows)]
fn set_timeout(stream: &mut Stream, timeout: Duration) -> io::Result<()> {
    stream.timeout = timeout;
    Ok(())
}

pub struct Client {
    stream: Stream,
    reply: Duration,
    start: Duration,
}

impl Client {
    pub fn connect() -> Result<Self, Error> {
        // Запуск включает паузу на проверку, что движок не упал сразу.
        Self::connect_to(Path::new(ADDRESS), Duration::from_secs(3), Duration::from_secs(30))
    }

    pub fn connect_to(path: &Path, reply: Duration, start: Duration) -> Result<Self, Error> {
        let stream = open(path, reply).map_err(|_| Error::Unavailable)?;
        let mut client = Self { stream, reply, start };
        if client.call(Cmd::Version, b"")? != PROTOCOL_VERSION {
            return Err(Error::Outdated);
        }
        Ok(client)
    }

    fn call(&mut self, cmd: Cmd, payload: &[u8]) -> Result<String, Error> {
        let timeout = if cmd == Cmd::Start { self.start } else { self.reply };
        let exchange = |stream: &mut Stream| -> io::Result<(u8, Vec<u8>)> {
            set_timeout(stream, timeout)?;
            write_frame(stream, cmd as u8, payload)?;
            read_frame(stream)
        };
        let (tag, reply) = exchange(&mut self.stream).map_err(|_| Error::Unavailable)?;
        let reply = String::from_utf8_lossy(&reply).into_owned();
        if tag == Rep::Ok as u8 { Ok(reply) } else { Err(Error::Refused(reply)) }
    }

    pub fn start(&mut self, service: &str, config: &str) -> Result<(), Error> {
        self.call(Cmd::Start, format!("{service}\n{config}").as_bytes()).map(drop)
    }

    pub fn stop(&mut self) -> Result<(), Error> {
        self.call(Cmd::Stop, b"").map(drop)
    }

    pub fn status(&mut self) -> Result<State, Error> {
        let status = self.call(Cmd::Status, b"")?;
        Ok(match status.strip_prefix("stopped:") {
            Some(reason) => State::Stopped(reason.into()),
            None if status == "running" => State::Running,
            None => State::Stopped(status),
        })
    }

    pub fn logs(&mut self) -> Result<Vec<String>, Error> {
        Ok(self.call(Cmd::Logs, b"")?.lines().filter(|l| !l.is_empty()).map(Into::into).collect())
    }
}

/// Пайп Windows как поток с таймаутом чтения: у `File` его нет, поэтому перед
/// чтением ждём данные через `PeekNamedPipe`.
#[cfg(windows)]
mod pipe {
    use std::fs::File;
    use std::io::{self, Read, Write};
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;

    pub struct Pipe {
        file: File,
        pub timeout: Duration,
    }

    impl Pipe {
        pub fn open(path: &Path, timeout: Duration) -> io::Result<Self> {
            /// Все экземпляры пайпа заняты: служба как раз принимает другого.
            const BUSY: i32 = 231;
            let started = Instant::now();
            loop {
                match File::options().read(true).write(true).open(path) {
                    Ok(file) => return Ok(Self { file, timeout }),
                    Err(e) if e.raw_os_error() == Some(BUSY) && started.elapsed() < timeout => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }

    impl Read for Pipe {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let started = Instant::now();
            loop {
                let mut available = 0;
                // SAFETY: дескриптор принадлежит открытому файлу, выходной
                // параметр один и живёт на стеке.
                let ok = unsafe {
                    PeekNamedPipe(
                        self.file.as_raw_handle() as HANDLE,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut available,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    return Err(io::Error::last_os_error());
                }
                if available > 0 {
                    return self.file.read(buf);
                }
                if started.elapsed() >= self.timeout {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    impl Write for Pipe {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.file.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
}
