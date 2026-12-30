//! Привилегированная часть TUN: демон launchd на macOS, служба на Windows.

#[cfg(unix)]
fn main() -> std::io::Result<()> {
    unix::run()
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    verge_tunnel::windows::run()
}

#[cfg(unix)]
mod unix {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;
    use std::{fs, io};

    use verge_tunnel::client::ADDRESS;
    use verge_tunnel::dns::NetworkSetup;
    use verge_tunnel::server::serve;
    use verge_tunnel::tunnel::Tunnel;

    /// Свой root-копия движка: путь от клиента демон не принимает.
    const ENGINE: &str = "/Library/PrivilegedHelperTools/com.singboxclient.engine/sing-box";
    const WORK_DIR: &str = "/Library/Application Support/com.singboxclient.helper";

    static TERMINATE: AtomicBool = AtomicBool::new(false);

    extern "C" fn on_signal(_: libc::c_int) {
        TERMINATE.store(true, Ordering::Relaxed);
    }

    /// Конфиг исполняется от root, поэтому говорим только с тем, кто сейчас
    /// сидит за машиной.
    fn from_console_user(stream: &UnixStream) -> bool {
        let (mut uid, mut gid) = (0, 0);
        // SAFETY: дескриптор открыт, оба выходных параметра на стеке.
        let ok = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } == 0;
        ok && fs::metadata("/dev/console").is_ok_and(|console| console.uid() == uid)
    }

    fn networksetup(args: &[&str]) -> io::Result<String> {
        let out = Command::new("/usr/sbin/networksetup").args(args).output()?;
        if !out.status.success() {
            return Err(io::Error::other(String::from_utf8_lossy(&out.stdout).trim().to_string()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    pub fn run() -> io::Result<()> {
        let work_dir = PathBuf::from(WORK_DIR);
        fs::create_dir_all(&work_dir)?;
        fs::set_permissions(&work_dir, fs::Permissions::from_mode(0o700))?;
        let dns = NetworkSetup::new(work_dir.join("saved-dns"), Box::new(networksetup));
        let tunnel = Arc::new(Mutex::new(Tunnel::new(ENGINE.into(), work_dir, Box::new(dns))));

        let _ = fs::remove_file(ADDRESS);
        let listener = UnixListener::bind(Path::new(ADDRESS))?;
        // Подключиться может любой, пропускаем по uid.
        fs::set_permissions(ADDRESS, fs::Permissions::from_mode(0o666))?;
        for signal in [libc::SIGTERM, libc::SIGINT] {
            // SAFETY: обработчик только выставляет атомарный флаг.
            unsafe { libc::signal(signal, on_signal as *const () as libc::sighandler_t) };
        }

        let accepting = tunnel.clone();
        thread::spawn(move || {
            for (id, stream) in listener.incoming().enumerate() {
                let Ok(stream) = stream else { continue };
                if !from_console_user(&stream) {
                    continue;
                }
                let tunnel = accepting.clone();
                thread::spawn(move || serve(stream, &tunnel, id as u64));
            }
        });

        // Выгружаемый демон обязан погасить туннель и вернуть DNS.
        while !TERMINATE.load(Ordering::Relaxed) {
            tunnel.lock().unwrap_or_else(|e| e.into_inner()).tick();
            thread::sleep(Duration::from_millis(200));
        }
        tunnel.lock().unwrap_or_else(|e| e.into_inner()).stop();
        let _ = fs::remove_file(ADDRESS);
        Ok(())
    }
}
