//! Подмена системного DNS на macOS. Зачем: запросы к DNS из локальной сети
//! идут мимо туннеля, и hijack-dns их не видит.

use std::io;
use std::path::PathBuf;

use crate::tunnel::Dns;

pub type Run = Box<dyn FnMut(&[&str]) -> io::Result<String> + Send>;

/// Публичный резолвер: важно лишь, что он не в локальной сети и запрос к нему
/// войдёт в туннель, где его перехватит sing-box.
const OVERRIDE: &str = "1.1.1.1";

pub struct NetworkSetup {
    /// Прежний DNS: `<сервис>`, затем адреса по строке. Переживает смерть демона.
    saved: PathBuf,
    run: Run,
}

impl NetworkSetup {
    /// Возвращает на место DNS, оставшийся подменённым с прошлого запуска.
    pub fn new(saved: PathBuf, run: Run) -> Self {
        let mut setup = Self { saved, run };
        setup.restore();
        setup
    }

    fn servers(&mut self, service: &str) -> io::Result<Vec<String>> {
        let out = (self.run)(&["-getdnsservers", service])?;
        // «There aren't any DNS Servers set on …» — своих адресов нет.
        if out.contains("aren't any") {
            return Ok(Vec::new());
        }
        Ok(out.lines().map(str::trim).filter(|l| !l.is_empty()).map(Into::into).collect())
    }
}

impl Dns for NetworkSetup {
    fn set(&mut self, service: &str) -> Result<(), String> {
        self.restore();
        let failed = |e: io::Error| e.to_string();
        let services = (self.run)(&["-listallnetworkservices"]).map_err(failed)?;
        // Первая строка — пояснение, выключенный сервис помечен звёздочкой.
        if !services.lines().skip(1).any(|l| l.trim_start_matches('*') == service) {
            return Err(format!("unknown network service: {service}"));
        }
        // Прежний DNS вернуть не вышло: нынешний — наша же подмена, и запомнить
        // его значило бы потерять настоящий.
        let pending = std::fs::read_to_string(&self.saved).unwrap_or_default();
        let record: Vec<String> = if pending.lines().next() == Some(service) {
            pending.lines().map(Into::into).collect()
        } else {
            let mut record = vec![service.to_string()];
            record.extend(self.servers(service).map_err(failed)?);
            record
        };
        if let Some(dir) = self.saved.parent() {
            std::fs::create_dir_all(dir).map_err(failed)?;
        }
        std::fs::write(&self.saved, record.join("\n")).map_err(failed)?;
        (self.run)(&["-setdnsservers", service, OVERRIDE]).map_err(failed)?;
        Ok(())
    }

    fn restore(&mut self) {
        let Ok(record) = std::fs::read_to_string(&self.saved) else { return };
        let mut lines = record.lines();
        let Some(service) = lines.next() else { return };
        let mut args = vec!["-setdnsservers", service];
        args.extend(lines);
        // Пустой список networksetup принимает словом `empty`.
        if args.len() == 2 {
            args.push("empty");
        }
        if (self.run)(&args).is_ok() {
            let _ = std::fs::remove_file(&self.saved);
        }
    }
}
