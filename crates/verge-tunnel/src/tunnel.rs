//! Привилегированный sing-box: запуск, остановка, лог и DNS на время туннеля.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use std::{fs, io};

const LOG_LIMIT: usize = 500;
/// За это время вылезает FATAL битого конфига.
const STARTUP_GRACE: Duration = Duration::from_millis(800);
/// Сколько ждём выхода по просьбе, прежде чем убить.
const STOP_GRACE: Duration = if cfg!(windows) { Duration::from_secs(8) } else { Duration::from_secs(2) };

/// Системный DNS на время туннеля.
pub trait Dns: Send {
    fn set(&mut self, service: &str) -> Result<(), String>;
    fn restore(&mut self);
}

#[derive(Default)]
struct Output {
    /// Строки, которые клиент ещё не забрал.
    pending: VecDeque<String>,
    /// Последняя строка, похожая на причину падения.
    error: Option<String>,
}

struct Running {
    child: Child,
    readers: Vec<JoinHandle<()>>,
    /// Движок умирает вместе со службой, даже если ту убили: на macOS это
    /// делает launchd.
    #[cfg(windows)]
    _job: crate::windows::Job,
}

/// Столько раз перезапускаем движок, заставший живой wintun-адаптер прошлого
/// запуска: драйвер убирает его сам, но не сразу.
const ADAPTER_RETRIES: u32 = 3;

struct Retry {
    at: Instant,
    config: String,
}

pub struct Tunnel {
    pub retry_delay: Duration,
    pub startup_grace: Duration,
    config: String,
    retries: u32,
    retry: Option<Retry>,
    engine: PathBuf,
    work_dir: PathBuf,
    dns: Box<dyn Dns>,
    running: Option<Running>,
    output: Arc<Mutex<Output>>,
    reason: String,
    /// Клиент, поднявший туннель: его обрыв гасит туннель.
    pub(crate) owner: Option<u64>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn read_lines(stream: impl Read + Send + 'static, output: Arc<Mutex<Output>>) -> JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(stream).split(b'\n') {
            let Ok(line) = line else { break };
            let line = String::from_utf8_lossy(&line).trim_end().to_string();
            if line.is_empty() {
                continue;
            }
            let lower = line.to_lowercase();
            let mut output = lock(&output);
            if ["error", "fatal", "panic"].iter().any(|word| lower.contains(word)) {
                output.error = Some(line.clone());
            }
            output.pending.push_back(line);
            if output.pending.len() > LOG_LIMIT {
                output.pending.pop_front();
            }
        }
    })
}

/// Вежливая остановка: убитый sing-box не снимает адаптер и маршруты.
#[cfg(unix)]
fn ask_to_exit(child: &Child) {
    // SAFETY: pid живого потомка, которого ещё не дожидались.
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
}

#[cfg(windows)]
fn ask_to_exit(child: &Child) {
    crate::windows::ask_to_exit(child);
}

/// Конфиг несёт ключи доступа — читать его может только владелец.
fn write_private(path: &std::path::Path, text: &str) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

impl Tunnel {
    pub fn new(engine: PathBuf, work_dir: PathBuf, dns: Box<dyn Dns>) -> Self {
        Self {
            retry_delay: Duration::from_secs(5),
            startup_grace: STARTUP_GRACE,
            config: String::new(),
            retries: 0,
            retry: None,
            engine, work_dir, dns, running: None, output: Arc::default(), reason: String::new(), owner: None }
    }

    fn spawn(&mut self, config: &str) -> io::Result<Running> {
        fs::create_dir_all(&self.work_dir)?;
        let path = self.work_dir.join("tun-config.json");
        write_private(&path, config)?;
        let mut command = Command::new(&self.engine);
        command.arg("run").arg("-c").arg(&path).current_dir(&self.work_dir);
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        crate::windows::prepare(&mut command);
        let mut child = command.spawn()?;
        let readers = vec![
            read_lines(child.stdout.take().expect("piped"), self.output.clone()),
            read_lines(child.stderr.take().expect("piped"), self.output.clone()),
        ];
        Ok(Running {
            #[cfg(windows)]
            _job: crate::windows::Job::attach(&child),
            child,
            readers,
        })
    }

    pub fn start(&mut self, service: &str, config: &str) -> Result<(), String> {
        self.stop();
        *lock(&self.output) = Output::default();
        let running = self.spawn(config).map_err(|e| e.to_string())?;
        self.running = Some(running);
        let started = Instant::now();
        while started.elapsed() < self.startup_grace {
            self.tick();
            if self.running.is_none() {
                return Err(std::mem::take(&mut self.reason));
            }
            thread::sleep(Duration::from_millis(20));
        }
        self.config = config.to_string();
        self.retries = ADAPTER_RETRIES;
        // На Windows сетевых сервисов нет, и сервис приходит пустым.
        if !service.is_empty() {
            if let Err(e) = self.dns.set(service) {
                self.stop();
                return Err(e);
            }
        }
        Ok(())
    }

    pub fn stop(&mut self) {
        self.owner = None;
        self.reason.clear();
        self.retries = 0;
        let pending = self.retry.take().is_some();
        let Some(mut running) = self.running.take() else {
            // Движка нет и при подменённом DNS, пока ждём повтора.
            if pending {
                self.dns.restore();
            }
            return;
        };
        ask_to_exit(&running.child);
        let started = Instant::now();
        while matches!(running.child.try_wait(), Ok(None)) && started.elapsed() < STOP_GRACE {
            thread::sleep(Duration::from_millis(20));
        }
        let _ = running.child.kill();
        let _ = running.child.wait();
        self.dns.restore();
    }

    /// Замечает смерть движка: возвращает DNS и запоминает причину.
    pub fn tick(&mut self) {
        if self.retry.as_ref().is_some_and(|retry| Instant::now() >= retry.at) {
            let config = self.retry.take().expect("проверено").config;
            match self.spawn(&config) {
                Ok(running) => self.running = Some(running),
                Err(e) => self.reason = e.to_string(),
            }
        }
        let Some(running) = &mut self.running else { return };
        let Ok(Some(status)) = running.child.try_wait() else { return };
        // Дочитываем вывод, но не ждём вечно: пайп могли унаследовать.
        let started = Instant::now();
        while !running.readers.iter().all(JoinHandle::is_finished) && started.elapsed() < Duration::from_millis(300) {
            thread::sleep(Duration::from_millis(10));
        }
        self.running = None;
        let reason = lock(&self.output).error.take().unwrap_or_else(|| format!("sing-box: {status}"));
        if self.retries > 0 && reason.contains("already exists") {
            self.retries -= 1;
            self.retry = Some(Retry { at: Instant::now() + self.retry_delay, config: self.config.clone() });
            return;
        }
        self.reason = reason;
        self.dns.restore();
    }

    /// `running` или `stopped:<причина>`.
    pub fn status(&mut self) -> String {
        self.tick();
        if self.running.is_some() || self.retry.is_some() {
            "running".into()
        } else {
            format!("stopped:{}", self.reason)
        }
    }

    pub fn take_logs(&mut self) -> String {
        lock(&self.output).pending.drain(..).map(|line| line + "\n").collect()
    }
}
