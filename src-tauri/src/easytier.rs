use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::config::Network;

pub const RPC_PORT: u16 = 15888;
pub const DEFAULT_SUBNET: &str = "10.126.126.0/24";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PeerInfo {
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub ipv4: String,
    #[serde(default)]
    pub cost: String,
    #[serde(default)]
    pub lat_ms: String,
    #[serde(default)]
    pub loss_rate: String,
    #[serde(default)]
    pub tunnel_proto: String,
    #[serde(default)]
    pub nat_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NodeInfo {
    #[serde(default, alias = "ipv4_addr")]
    pub ipv4: String,
    #[serde(default)]
    pub hostname: String,
}

/// Gera o TOML do EasyTier para uma rede.
pub fn generate_toml(network: &Network, nodes: &[String]) -> String {
    let mut out = String::new();
    out.push_str("instance_name = \"cloud-larp\"\n");
    out.push_str(&format!("dhcp = \"{DEFAULT_SUBNET}\"\n"));
    out.push_str("\n[network_identity]\n");
    out.push_str(&format!("network_name = \"{}\"\n", escape_toml(&network.name)));
    out.push_str(&format!("network_secret = \"{}\"\n", escape_toml(&network.secret)));
    out.push_str("\n[flags]\n");
    out.push_str("enable_encryption = true\n");
    for uri in nodes {
        let uri = uri.trim();
        if !crate::config::is_valid_node_uri(uri) {
            continue;
        }
        out.push_str("\n[[peer]]\n");
        out.push_str(&format!("uri = \"{}\"\n", escape_toml(uri)));
    }
    out
}

fn escape_toml(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Nome do binário sidecar esperado pelo Tauri (`<name>-<target-triple>`).
fn target_triple() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        _ => "unknown",
    }
}

fn sidecar_filename(name: &str) -> String {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    format!("{name}-{}{ext}", target_triple())
}

pub fn resolve_binary(name: &str) -> PathBuf {
    let sidecar = sidecar_filename(name);
    let mut candidates = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(&sidecar));
            candidates.push(dir.join(format!("{name}{}", if cfg!(windows) { ".exe" } else { "" })));
            candidates.push(dir.join("resources").join("easytier").join(if cfg!(windows) {
                format!("{name}.exe")
            } else {
                name.to_string()
            }));
        }
    }
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        candidates.push(Path::new(&manifest).join("binaries").join(&sidecar));
    }
    candidates.push(PathBuf::from(if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }));

    for candidate in candidates {
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(name)
}

pub fn binary_status() -> (bool, String) {
    let core = resolve_binary("easytier-core");
    let cli = resolve_binary("easytier-cli");
    if core.is_file() && cli.is_file() {
        (true, core.display().to_string())
    } else {
        (false, core.display().to_string())
    }
}

fn rpc_args() -> Vec<String> {
    vec![
        "--rpc-portal".to_string(),
        format!("127.0.0.1:{RPC_PORT}"),
        "--rpc-portal-whitelist".to_string(),
        "127.0.0.1,::1".to_string(),
    ]
}

/// Inicia o easytier-core com privilégio quando necessário.
/// No Linux usa `pkexec`, no Windows tenta spawn direto e, se exigir elevação,
/// usa `Start-Process -Verb RunAs`.
pub fn start_core(config_path: &Path, log_path: &Path, pid_path: &Path) -> Result<(), String> {
    let core = resolve_binary("easytier-core");
    if !core.is_file() {
        return Err(format!(
            "Binário easytier-core não encontrado em {}. Execute `pnpm easytier:fetch`.",
            core.display()
        ));
    }

    // Garante que o arquivo de log existe e é gravável
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let log = File::create(log_path).map_err(|e| format!("Não foi possível criar log: {e}"))?;
    let log_err = log
        .try_clone()
        .map_err(|e| format!("Não foi possível abrir log: {e}"))?;

    let mut args = vec!["--config-file".to_string(), config_path.display().to_string()];
    args.extend(rpc_args());

    #[cfg(target_os = "linux")]
    {
        let is_root = unsafe { libc_getuid() == 0 };
        if is_root {
            spawn_direct(&core, &args, log, log_err, pid_path)?;
        } else {
            spawn_pkexec(&core, &args, log_path, pid_path)?;
        }
    }

    #[cfg(windows)]
    {
        // Win32 ERROR_ELEVATION_REQUIRED (740): o core precisa criar o adaptador TUN.
        match spawn_direct(&core, &args, log, log_err, pid_path) {
            Ok(()) => {}
            Err(e) if e.contains("740") || e.contains("eleva") => {
                spawn_elevated_windows(&core, &args, pid_path)?;
            }
            Err(e) => return Err(e),
        }
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        spawn_direct(&core, &args, log, log_err, pid_path)?;
    }

    Ok(())
}

#[cfg(target_os = "linux")]
unsafe fn libc_getuid() -> u32 {
    unsafe { libc::getuid() }
}

#[cfg(target_os = "linux")]
fn spawn_pkexec(core: &Path, args: &[String], log_path: &Path, pid_path: &Path) -> Result<(), String> {
    // O shell elevado grava o próprio PID (que vira o do easytier-core via exec)
    // para que possamos encerrar o processo depois com pkexec.
    let mut script = format!("echo $$ > '{}'; exec '{}'", pid_path.display(), core.display());
    for arg in args {
        script.push(' ');
        script.push_str(&shell_quote(arg));
    }
    script.push_str(&format!(" >> '{}' 2>&1", log_path.display()));

    let mut env_parts = Vec::new();
    for key in ["DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"] {
        if let Ok(val) = std::env::var(key) {
            env_parts.push(format!("{}={}", key, shell_quote(&val)));
        }
    }
    let err_log = File::create(log_path).map_err(|e| format!("Não foi possível criar log: {e}"))?;
    let mut cmd = Command::new("pkexec");
    cmd.arg("--disable-internal-agent");
    if !env_parts.is_empty() {
        cmd.arg("env").args(env_parts);
    }
    // Não usar .status(): o pkexec permanece vivo enquanto o core estiver rodando.
    cmd.arg("/bin/sh")
        .arg("-c")
        .arg(&script)
        .stdout(Stdio::null())
        .stderr(Stdio::from(err_log))
        .spawn()
        .map_err(|e| format!("Falha ao chamar pkexec: {e}. Instale o policykit-1/pkexec."))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn spawn_direct(
    core: &Path,
    args: &[String],
    log: File,
    log_err: File,
    pid_path: &Path,
) -> Result<(), String> {
    let mut cmd = Command::new(core);
    cmd.args(args)
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Novo grupo de processos para facilitar o encerramento
        cmd.process_group(0);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(DETACHED_PROCESS);
    }

    let child: Child = cmd
        .spawn()
        .map_err(|e| format!("Falha ao iniciar easytier-core: {e}"))?;
    let _ = fs::write(pid_path, child.id().to_string());
    Ok(())
}

#[cfg(windows)]
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(windows)]
fn spawn_elevated_windows(core: &Path, args: &[String], pid_path: &Path) -> Result<(), String> {
    let arg_list = args
        .iter()
        .map(|a| ps_quote(a))
        .collect::<Vec<_>>()
        .join(", ");
    let script = format!(
        "$p = Start-Process -FilePath {} -ArgumentList @({}) -Verb RunAs -WindowStyle Hidden -PassThru; Set-Content -Path {} -Value $p.Id",
        ps_quote(&core.display().to_string()),
        arg_list,
        ps_quote(&pid_path.display().to_string()),
    );
    let status = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .status()
        .map_err(|e| format!("Falha ao solicitar elevação no Windows: {e}"))?;
    if !status.success() {
        return Err("Elevação (UAC) cancelada ou negada.".to_string());
    }
    Ok(())
}

/// Encerra o processo do EasyTier usando o PID salvo.
pub fn stop_core(pid_path: &Path) -> Result<(), String> {
    let Ok(raw) = fs::read_to_string(pid_path) else {
        return Ok(());
    };
    let pid: u32 = raw
        .trim()
        .parse()
        .map_err(|_| "PID inválido salvo pelo motor.".to_string())?;
    let _ = fs::remove_file(pid_path);

    #[cfg(target_os = "linux")]
    {
        // Tenta matar diretamente; se o processo estiver como root, usa pkexec.
        let direct = Command::new("kill")
            .arg(format!("-{pid}"))
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !direct {
            let _ = Command::new("pkexec")
                .arg("--disable-internal-agent")
                .arg("kill")
                .arg(format!("-{pid}"))
                .status();
        }
    }

    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output();
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = Command::new("kill").arg(pid.to_string()).output();
    }
    Ok(())
}

pub fn read_log_tail(log_path: &Path, max_lines: usize) -> Vec<String> {
    fs::read_to_string(log_path)
        .unwrap_or_default()
        .lines()
        .rev()
        .take(max_lines)
        .map(str::to_string)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// Consulta `easytier-cli -o json node` e `peer`.
pub fn fetch_status() -> (Option<NodeInfo>, Vec<PeerInfo>, Option<String>) {
    let cli = resolve_binary("easytier-cli");
    if !cli.is_file() {
        return (None, Vec::new(), Some("easytier-cli não encontrado.".to_string()));
    }

    let mut err = None;
    let node = match run_cli(&cli, "node") {
        Ok(raw) => parse_node(&raw),
        Err(e) => {
            err = Some(e);
            None
        }
    };
    let peers = match run_cli(&cli, "peer") {
        Ok(raw) => parse_peers(&raw),
        Err(e) => {
            if err.is_none() {
                err = Some(e);
            }
            Vec::new()
        }
    };
    (node, peers, err)
}

fn run_cli(cli: &Path, subcommand: &str) -> Result<String, String> {
    let output = Command::new(cli)
        .arg("-o")
        .arg("json")
        .arg("-p")
        .arg(format!("127.0.0.1:{RPC_PORT}"))
        .arg(subcommand)
        .output()
        .map_err(|e| format!("Falha ao executar easytier-cli: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("easytier-cli {subcommand} falhou (código {:?})", output.status.code())
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn parse_node(raw: &str) -> Option<NodeInfo> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    // Com uma única instância, a resposta é o objeto NodeInfo diretamente.
    let obj = if let Some(first) = value.as_array().and_then(|a| a.first()) {
        first
    } else {
        &value
    };
    let ipv4 = obj
        .get("ipv4_addr")
        .or_else(|| obj.get("ipv4"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let hostname = obj
        .get("hostname")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Some(NodeInfo { ipv4, hostname })
}

fn parse_peers(raw: &str) -> Vec<PeerInfo> {
    let value: serde_json::Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let list = value.as_array().cloned().unwrap_or_else(|| vec![value]);
    list.iter()
        .filter_map(|item| {
            let obj = item.get("result").unwrap_or(item).get("value").unwrap_or(item);
            // O EasyTier inclui a própria máquina na lista com cost = "Local".
            if obj.get("cost").and_then(|v| v.as_str()) == Some("Local") {
                return None;
            }
            if obj.get("hostname").is_none() && obj.get("ipv4").is_none() {
                return None;
            }
            let str_field = |k: &str| {
                obj.get(k)
                    .map(|v| match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => String::new(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default()
            };
            Some(PeerInfo {
                hostname: str_field("hostname"),
                ipv4: str_field("ipv4"),
                cost: str_field("cost"),
                lat_ms: str_field("lat_ms"),
                loss_rate: str_field("loss_rate"),
                tunnel_proto: str_field("tunnel_proto"),
                nat_type: str_field("nat_type"),
            })
        })
        .collect()
}

/// Salva o TOML da rede em disco, retornando o caminho.
pub fn write_config(app_data_dir: &Path, network: &Network, nodes: &[String]) -> Result<PathBuf, String> {
    let dir = app_data_dir.join("instances");
    fs::create_dir_all(&dir).map_err(|e| format!("Falha ao criar pasta de instâncias: {e}"))?;
    let path = dir.join(format!("{}.toml", network.id));
    let content = generate_toml(network, nodes);
    let mut file = File::create(&path).map_err(|e| format!("Falha ao criar config: {e}"))?;
    file.write_all(content.as_bytes())
        .map_err(|e| format!("Falha ao escrever config: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::generate_network;

    #[test]
    fn toml_contains_identity_and_peers() {
        let net = generate_network();
        let toml = generate_toml(
            &net,
            &["tcp://node.example.com:11010".to_string(), "#comment".to_string(), "".to_string()],
        );
        assert!(toml.contains(&format!("network_name = \"{}\"", net.name)));
        assert!(toml.contains(&format!("network_secret = \"{}\"", net.secret)));
        assert!(toml.contains("dhcp = \"10.126.126.0/24\""));
        assert!(toml.contains("uri = \"tcp://node.example.com:11010\""));
        assert!(!toml.contains("#comment"));
    }

    #[test]
    fn parses_cli_json() {
        let node = parse_node(r#"{"ipv4_addr":"10.126.126.1/24","hostname":"pc1"}"#).unwrap();
        assert_eq!(node.ipv4, "10.126.126.1/24");
        let peers = parse_peers(
            r#"[{"hostname":"pc2","ipv4":"10.126.126.2","cost":"p2p","lat_ms":"3.20"}]"#,
        );
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].hostname, "pc2");
        assert_eq!(peers[0].lat_ms, "3.20");
    }
}
