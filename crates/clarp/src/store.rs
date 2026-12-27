use clarp_core::config::{load_store, save_store, store_path, Store};
use clarp_core::easytier::{pid_is_alive, read_pid};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::error::CliError;

pub const DATA_DIR_ENV: &str = "CLOUD_LARP_CLI_DATA_DIR";

/// Identidade do usuário que invocou `sudo`, usada para manter o diretório de
/// dados e os arquivos do motor acessíveis ao usuário normal após o `hop`.
#[derive(Debug, Clone)]
pub struct SudoUser {
    pub home: PathBuf,
    pub uid: u32,
    pub gid: u32,
}

impl SudoUser {
    /// Só retorna `Some` quando o processo roda como root elevado por `sudo`.
    pub fn from_env() -> Option<Self> {
        #[cfg(unix)]
        {
            if unsafe { libc::geteuid() } != 0 {
                return None;
            }
            let user = std::env::var("SUDO_USER")
                .ok()
                .filter(|s| !s.trim().is_empty())?;
            let passwd = lookup_passwd(&user);
            let uid = std::env::var("SUDO_UID")
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .or_else(|| passwd.as_ref().map(|p| p.uid))?;
            let gid = std::env::var("SUDO_GID")
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .or_else(|| passwd.as_ref().map(|p| p.gid))?;
            let home = std::env::var("SUDO_HOME")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .or_else(|| passwd.map(|p| p.home))?;
            Some(Self { home, uid, gid })
        }
        #[cfg(not(unix))]
        {
            None
        }
    }
}

#[cfg(unix)]
struct PasswdInfo {
    uid: u32,
    gid: u32,
    home: PathBuf,
}

#[cfg(unix)]
fn lookup_passwd(user: &str) -> Option<PasswdInfo> {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;

    let c_user = CString::new(user).ok()?;
    let mut pwd = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut result: *mut libc::passwd = std::ptr::null_mut();
    let mut buf = vec![0 as libc::c_char; 16 * 1024];
    let rc = unsafe {
        libc::getpwnam_r(
            c_user.as_ptr(),
            pwd.as_mut_ptr(),
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() {
        return None;
    }
    let pwd = unsafe { pwd.assume_init() };
    let home = PathBuf::from(std::ffi::OsStr::from_bytes(
        unsafe { CStr::from_ptr(pwd.pw_dir) }.to_bytes(),
    ));
    Some(PasswdInfo {
        uid: pwd.pw_uid,
        gid: pwd.pw_gid,
        home,
    })
}

/// Ajusta o dono de um arquivo/diretório criado durante um comando elevado.
#[cfg(unix)]
pub fn chown_to_invoker(path: &Path, sudo: Option<&SudoUser>) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    if let Some(sudo) = sudo {
        if let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) {
            unsafe {
                let _ = libc::chown(c_path.as_ptr(), sudo.uid, sudo.gid);
            }
        }
    }
}

#[cfg(not(unix))]
pub fn chown_to_invoker(_path: &Path, _sudo: Option<&SudoUser>) {}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CliState {
    #[serde(default)]
    pub active_id: Option<String>,
    #[serde(default)]
    pub started_at: Option<u64>,
    #[serde(default)]
    pub no_tun: bool,
}

/// Diretório de dados isolado do CLI (não compartilhado com o app desktop).
/// Sob `sudo`, resolve para o diretório do usuário invocador, não para `/root`.
pub fn data_dir() -> Result<PathBuf, CliError> {
    resolve_data_dir(
        std::env::var(DATA_DIR_ENV).ok().as_deref(),
        std::env::var("XDG_DATA_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
        SudoUser::from_env().as_ref(),
    )
}

fn resolve_data_dir(
    explicit: Option<&str>,
    xdg: Option<&str>,
    home: Option<&str>,
    sudo: Option<&SudoUser>,
) -> Result<PathBuf, CliError> {
    if let Some(dir) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    if let Some(sudo) = sudo {
        // `sudo -E` pode preservar o XDG_DATA_HOME do usuário; `sudo -i` pode
        // deixar o de root. Só aceitamos o XDG que esteja sob o home do invocador.
        if let Some(xdg) = xdg.map(str::trim).filter(|s| !s.is_empty()) {
            if Path::new(xdg).starts_with(&sudo.home) {
                return Ok(PathBuf::from(xdg).join("cloud-larp-cli"));
            }
        }
        return Ok(sudo.home.join(".local/share/cloud-larp-cli"));
    }
    if let Some(xdg) = xdg.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(PathBuf::from(xdg).join("cloud-larp-cli"));
    }
    if let Some(home) = home.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(PathBuf::from(home).join(".local/share/cloud-larp-cli"));
    }
    Err(CliError::runtime(format!(
        "Não foi possível determinar o diretório de dados. Defina {DATA_DIR_ENV} ou HOME."
    )))
}

pub fn ensure_data_dir() -> Result<PathBuf, CliError> {
    let dir = data_dir()?;
    fs::create_dir_all(&dir)
        .map_err(|e| CliError::runtime(format!("Falha ao criar {}: {e}", dir.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    chown_to_invoker(&dir, SudoUser::from_env().as_ref());
    Ok(dir)
}

pub fn load_cli_store(dir: &Path) -> Store {
    load_store(&store_path(dir))
}

pub fn save_cli_store(dir: &Path, store: &Store) -> Result<(), CliError> {
    let path = store_path(dir);
    save_store(&path, store)
        .map_err(|e| CliError::runtime(format!("Falha ao salvar redes: {e}")))?;
    chown_to_invoker(&path, SudoUser::from_env().as_ref());
    Ok(())
}

pub fn state_path(dir: &Path) -> PathBuf {
    dir.join("state.json")
}

pub fn pid_path(dir: &Path) -> PathBuf {
    dir.join("easytier.pid")
}

pub fn log_path(dir: &Path) -> PathBuf {
    dir.join("easytier.log")
}

pub fn instance_path(dir: &Path, id: &str) -> PathBuf {
    dir.join("instances").join(format!("{id}.toml"))
}

pub fn load_state(dir: &Path) -> CliState {
    fs::read_to_string(state_path(dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_state(dir: &Path, state: &CliState) -> Result<(), CliError> {
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| CliError::runtime(format!("Falha ao serializar estado: {e}")))?;
    let path = state_path(dir);
    write_private(&path, &json)
        .map_err(|e| CliError::runtime(format!("Falha ao salvar estado: {e}")))?;
    chown_to_invoker(&path, SudoUser::from_env().as_ref());
    Ok(())
}

/// Escreve um arquivo com permissão `0600` de forma atômica (tmp + rename).
fn write_private(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("falha ao criar pasta: {e}"))?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut file =
            fs::File::create(&tmp).map_err(|e| format!("falha ao criar arquivo: {e}"))?;
        file.write_all(content.as_bytes())
            .map_err(|e| format!("falha ao escrever arquivo: {e}"))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| format!("falha ao finalizar arquivo: {e}"))
}

/// Encerra um processo do motor (primeiro o grupo, depois o PID).
/// Mensagem clara se faltar permissão (root) para encerrar um processo de outro usuário.
#[cfg(unix)]
pub fn terminate_pid(pid: u32) -> Result<(), CliError> {
    if !pid_is_alive(pid) {
        return Ok(());
    }
    send_signal(pid, libc::SIGTERM)?;
    if wait_pid_gone(pid, Duration::from_millis(2_000)) {
        return Ok(());
    }
    send_signal(pid, libc::SIGKILL)?;
    if wait_pid_gone(pid, Duration::from_millis(1_000)) {
        return Ok(());
    }
    Err(CliError::runtime(format!(
        "O motor EasyTier (PID {pid}) não encerrou após SIGKILL."
    )))
}

#[cfg(unix)]
fn send_signal(pid: u32, signal: i32) -> Result<(), CliError> {
    let mut saw_eperm = false;
    for target in [-(pid as i32), pid as i32] {
        let rc = unsafe { libc::kill(target, signal) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            match err.raw_os_error() {
                Some(libc::ESRCH) => {}
                Some(libc::EPERM) => saw_eperm = true,
                _ => {}
            }
        }
    }
    if saw_eperm && pid_is_alive(pid) {
        return Err(CliError::privilege(format!(
            "Sem permissão para encerrar o motor EasyTier (PID {pid}). Execute com sudo."
        )));
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn terminate_pid(_pid: u32) -> Result<(), CliError> {
    Err(CliError::runtime(
        "Operação suportada apenas em Linux/Unix.",
    ))
}

fn wait_pid_gone(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !pid_is_alive(pid) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// PID salvo em `pid_path` se o processo ainda estiver vivo.
pub fn live_pid(dir: &Path) -> Option<u32> {
    read_pid(&pid_path(dir)).filter(|pid| pid_is_alive(*pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("clarp-test-{tag}-{nanos}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn state_roundtrip_with_restricted_permissions() {
        let dir = temp_dir("state");
        let state = CliState {
            active_id: Some("net-1".into()),
            started_at: Some(42),
            no_tun: true,
        };
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir);
        assert_eq!(loaded.active_id.as_deref(), Some("net-1"));
        assert_eq!(loaded.started_at, Some(42));
        assert!(loaded.no_tun);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(state_path(&dir)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_state_defaults_to_disconnected() {
        let dir = temp_dir("nostate");
        assert!(load_state(&dir).active_id.is_none());
        let _ = fs::remove_dir_all(dir);
    }

    fn fake_sudo(home: &str) -> SudoUser {
        SudoUser {
            home: PathBuf::from(home),
            uid: 1000,
            gid: 1000,
        }
    }

    #[test]
    fn data_dir_resolves_invoker_home_under_sudo() {
        let sudo = fake_sudo("/home/flp-srv");
        // HOME do root e XDG_DATA_HOME de root não devem interferir.
        let dir = resolve_data_dir(
            None,
            Some("/root/.local/share"),
            Some("/root"),
            Some(&sudo),
        )
        .unwrap();
        assert_eq!(dir, PathBuf::from("/home/flp-srv/.local/share/cloud-larp-cli"));
    }

    #[test]
    fn data_dir_under_sudo_honors_invoker_xdg() {
        let sudo = fake_sudo("/home/flp-srv");
        let dir = resolve_data_dir(
            None,
            Some("/home/flp-srv/.local/share"),
            Some("/root"),
            Some(&sudo),
        )
        .unwrap();
        assert_eq!(dir, PathBuf::from("/home/flp-srv/.local/share/cloud-larp-cli"));
    }

    #[test]
    fn data_dir_explicit_env_wins_over_sudo() {
        let sudo = fake_sudo("/home/flp-srv");
        let dir = resolve_data_dir(
            Some("/srv/clarp-data"),
            Some("/root/.local/share"),
            Some("/root"),
            Some(&sudo),
        )
        .unwrap();
        assert_eq!(dir, PathBuf::from("/srv/clarp-data"));
    }

    #[test]
    fn data_dir_without_sudo_uses_xdg_then_home() {
        assert_eq!(
            resolve_data_dir(None, Some("/tmp/xdg"), Some("/home/user"), None).unwrap(),
            PathBuf::from("/tmp/xdg/cloud-larp-cli")
        );
        assert_eq!(
            resolve_data_dir(None, None, Some("/home/user"), None).unwrap(),
            PathBuf::from("/home/user/.local/share/cloud-larp-cli")
        );
        assert!(resolve_data_dir(None, None, None, None).is_err());
    }
}
