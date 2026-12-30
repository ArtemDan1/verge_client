//! Дочерний процесс движка.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::connection::Event;
use crate::log::LogOrigin;
use crate::message::Msg;

/// За это время вылезает FATAL битого конфига.
const STARTUP_GRACE: Duration = Duration::from_millis(800);
const TAIL_LIMIT: usize = 40;

type Tail = Arc<Mutex<VecDeque<String>>>;

pub(crate) struct Engine {
    name: &'static str,
    child: Child,
    tail: Tail,
    readers: Vec<JoinHandle<()>>,
    /// Движок умирает вместе с приложением, даже если то убили.
    #[cfg(windows)]
    _job: job::Job,
}

/// Убирает ANSI-коды цвета.
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            chars.by_ref().find(|c| c.is_ascii_alphabetic());
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn read_lines(origin: LogOrigin, stream: impl Read + Send + 'static, tail: Tail, events: Sender<Event>) -> JoinHandle<()> {
    thread::spawn(move || {
        for chunk in BufReader::new(stream).split(b'\n') {
            let Ok(chunk) = chunk else { break };
            let line = strip_ansi(&String::from_utf8_lossy(&chunk));
            if line.is_empty() {
                continue;
            }
            let mut tail = tail.lock().unwrap();
            if tail.len() == TAIL_LIMIT {
                tail.pop_front();
            }
            tail.push_back(line.clone());
            drop(tail);
            let _ = events.send(Event::Log(origin, line));
        }
    })
}

impl Engine {
    /// Запускает движок и убеждается, что он не упал сразу.
    pub fn start(
        name: &'static str,
        engines_dir: &Path,
        args: &[&std::ffi::OsStr],
        events: &Sender<Event>,
        pids: &Path,
    ) -> Result<Self, Msg> {
        let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        let mut command = Command::new(engines_dir.join(file));
        command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command.spawn().map_err(|e| Msg::new("engineNotStarted").arg("name", name).arg("error", e))?;
        // Сразу, до стартовой паузы: убитое в это время приложение должно найти
        // свой движок при следующем запуске.
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(pids)
            .and_then(|mut file| std::io::Write::write_all(&mut file, format!("{}\n", child.id()).as_bytes()));
        let tail = Tail::default();
        let origin = if name == "xray" { LogOrigin::Xray } else { LogOrigin::Singbox };
        let readers = vec![
            read_lines(origin, child.stdout.take().expect("piped"), tail.clone(), events.clone()),
            read_lines(origin, child.stderr.take().expect("piped"), tail.clone(), events.clone()),
        ];
        let mut engine = Self {
            name,
            #[cfg(windows)]
            _job: job::Job::attach(&child),
            child,
            tail,
            readers,
        };
        let started = Instant::now();
        while started.elapsed() < STARTUP_GRACE {
            if let Some(reason) = engine.exit_reason() {
                return Err(reason);
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(engine)
    }

    /// `Some`, если процесс завершился: строка FATAL/ERROR из лога или код.
    pub fn exit_reason(&mut self) -> Option<Msg> {
        let status = self.child.try_wait().ok()??;
        // Дочитываем вывод, но не ждём вечно: пайп могли унаследовать.
        let started = Instant::now();
        while !self.readers.iter().all(JoinHandle::is_finished) && started.elapsed() < Duration::from_millis(300) {
            thread::sleep(Duration::from_millis(10));
        }
        let tail = self.tail.lock().unwrap();
        let fatal = tail.iter().rev().find(|l| {
            let upper = l.to_uppercase();
            upper.contains("FATAL") || upper.contains("ERROR")
        });
        Some(match fatal {
            Some(line) => Msg::new("rawError").arg("error", line),
            None => Msg::new("engineExited").arg("name", self.name).arg("code", status.code().unwrap_or(-1)),
        })
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::*;

    pub struct Job(HANDLE);

    unsafe impl Send for Job {}

    impl Job {
        pub fn attach(child: &std::process::Child) -> Self {
            // SAFETY: дескрипторы валидны, структура передаётся со своим размером.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                );
                AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
                Self(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: дескриптор создан в attach и закрывается один раз.
            unsafe { CloseHandle(self.0) };
        }
    }
}
