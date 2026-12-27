mod error;
mod store;
mod util;

use clap::{Parser, Subcommand};
use clarp_core::config::{
    build_invite, effective_public_nodes, generate_network, new_id, now_secs, parse_invite,
    validate_network_fields, validate_network_name, Network, Store,
};
use clarp_core::easytier::{
    fetch_status_with_cli, pid_is_alive, read_log_tail, read_pid, resolve_binary_with_extra,
    start_core_direct_with, write_config, NodeInfo, PeerInfo,
};
use error::CliError;
use serde_json::{json, Value};
use std::fs;
use std::thread;
use std::time::{Duration, Instant};
use store::{
    chown_to_invoker, ensure_data_dir, instance_path, live_pid, load_cli_store, load_state,
    log_path, pid_path, save_cli_store, save_state, state_path, terminate_pid, CliState, SudoUser,
};
use util::{format_timestamp, is_root, mask_secret, read_value_or_stdin, strip_prefix_len};

#[derive(Parser, Debug)]
#[command(
    name = "clarp",
    version,
    about = "Cloud LARP CLI — cliente headless para servidores Linux",
    long_about = "Gerencia redes privadas Cloud LARP (EasyTier) em servidores Linux sem interface gráfica."
)]
struct Cli {
    /// Saída em JSON (para scripts)
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Gera uma rede nova (nome + senha) e salva localmente
    Gen {
        /// Nome customizado da rede
        #[arg(short = 'n', long = "name", value_name = "NOME")]
        name: Option<String>,
    },
    /// Salva uma rede existente (nome+senha ou link de convite)
    Sneak {
        /// Nome da rede
        #[arg(value_name = "NOME")]
        name: Option<String>,
        /// Senha da rede (use "-" para ler da entrada padrão)
        #[arg(short = 'p', long = "password", value_name = "SENHA")]
        password: Option<String>,
        /// Link de convite larp://join/... (use "-" para ler da entrada padrão)
        #[arg(short = 'l', long = "link", value_name = "LINK")]
        link: Option<String>,
    },
    /// Lista as redes salvas localmente
    Index {
        /// Exibe a senha completa (por padrão fica mascarada)
        #[arg(long)]
        show_secrets: bool,
    },
    /// Conecta o servidor a uma rede salva
    Hop {
        /// Nome da rede salva
        #[arg(value_name = "NOME")]
        name: String,
        /// Apenas para testes: não cria a interface TUN (dispensa root)
        #[arg(long)]
        no_tun: bool,
        /// Segundos de espera pelo IP virtual
        #[arg(long, value_name = "SEGUNDOS", default_value_t = 30)]
        wait: u64,
    },
    /// Desconecta da rede atual
    Bail,
    /// Remove uma rede salva
    Drop {
        /// Nome da rede salva
        #[arg(value_name = "NOME")]
        name: String,
    },
    /// Mostra o estado da conexão, IP virtual e peers
    Status,
}

fn main() {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => std::process::exit(0),
        // clap já usa código 2 para erros de argumentos; aqui seguimos a mesma convenção.
        Err(err) => std::process::exit(err.code),
    }
}

fn run(cli: Cli) -> Result<(), CliError> {
    let json = cli.json;
    let result = match cli.command {
        Commands::Gen { name } => cmd_gen(json, name),
        Commands::Sneak {
            name,
            password,
            link,
        } => cmd_sneak(json, name, password, link),
        Commands::Index { show_secrets } => cmd_index(json, show_secrets),
        Commands::Hop { name, no_tun, wait } => cmd_hop(json, &name, no_tun, wait),
        Commands::Bail => cmd_bail(json),
        Commands::Drop { name } => cmd_drop(json, &name),
        Commands::Status => cmd_status(json),
    };
    match result {
        Ok(()) => Ok(()),
        Err(err) => {
            if json {
                eprintln!("{}", json!({ "error": err.message, "code": err.code }));
            } else {
                eprintln!("erro: {}", err.message);
            }
            Err(err)
        }
    }
}

fn print_json(value: &Value) {
    println!(
        "{}",
        serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string())
    );
}

fn find_network<'a>(store: &'a Store, name: &str) -> Option<&'a Network> {
    let wanted = name.trim();
    store.networks.iter().find(|n| n.name == wanted)
}

fn cmd_gen(json: bool, name: Option<String>) -> Result<(), CliError> {
    let dir = ensure_data_dir()?;
    let mut store = load_cli_store(&dir);

    let mut network = generate_network();
    if let Some(name) = name {
        let cleaned = validate_network_name(&name).map_err(CliError::usage)?;
        if find_network(&store, &cleaned).is_some() {
            return Err(CliError::usage(format!(
                "Já existe uma rede salva com o nome '{cleaned}'. Use `clarp drop {cleaned}` antes de criar outra."
            )));
        }
        network.name = cleaned;
    } else {
        let mut attempts = 0;
        while find_network(&store, &network.name).is_some() && attempts < 10 {
            network = generate_network();
            attempts += 1;
        }
    }

    store.networks.insert(0, network.clone());
    save_cli_store(&dir, &store)?;
    let invite = build_invite(&network);

    if json {
        print_json(&json!({
            "id": network.id,
            "name": network.name,
            "secret": network.secret,
            "invite": invite,
            "created_at": network.created_at,
        }));
    } else {
        println!("Rede criada e salva localmente:");
        println!("  Nome:    {}", network.name);
        println!("  Senha:   {}", network.secret);
        println!("  Convite: {invite}");
        println!();
        println!("Use `clarp hop {}` para conectar.", network.name);
    }
    Ok(())
}

/// Resolve nome/senha a partir de (nome + -p) ou (-l link), lendo "-" da entrada padrão.
fn resolve_sneak_inputs(
    name: Option<String>,
    password: Option<String>,
    link: Option<String>,
) -> Result<Option<(String, String)>, CliError> {
    match (name, password, link) {
        (None, None, Some(link)) => {
            let raw = read_value_or_stdin(&link).map_err(CliError::runtime)?;
            if raw.is_empty() {
                return Err(CliError::usage("Link de convite vazio."));
            }
            let invite = parse_invite(&raw).map_err(CliError::usage)?;
            Ok(Some((invite.name, invite.secret)))
        }
        (Some(name), Some(password), None) => {
            let secret = read_value_or_stdin(&password).map_err(CliError::runtime)?;
            Ok(Some((name, secret)))
        }
        (Some(_), None, None) => Err(CliError::usage(
            "Informe a senha com -p <senha> (ou use -l <link>).",
        )),
        (None, None, None) => Err(CliError::usage(
            "Uso: clarp sneak <nome> -p <senha>  ou  clarp sneak -l <link>",
        )),
        (Some(_), _, Some(_)) | (None, Some(_), _) => Err(CliError::usage(
            "Use apenas `<nome> -p <senha>` OU `-l <link>`.",
        )),
    }
}

fn cmd_sneak(
    json: bool,
    name: Option<String>,
    password: Option<String>,
    link: Option<String>,
) -> Result<(), CliError> {
    let (name, secret) = resolve_sneak_inputs(name, password, link)?
        .ok_or_else(|| CliError::usage("Informe nome e senha ou um link de convite."))?;
    let name = name.trim().to_string();
    let secret = secret.trim().to_string();
    validate_network_fields(&name, &secret).map_err(CliError::usage)?;

    let dir = ensure_data_dir()?;
    let mut store = load_cli_store(&dir);

    if let Some(existing) = find_network(&store, &name).cloned() {
        if existing.secret == secret {
            let invite = build_invite(&existing);
            if json {
                print_json(&json!({
                    "id": existing.id,
                    "name": existing.name,
                    "secret": existing.secret,
                    "invite": invite,
                    "created_at": existing.created_at,
                    "already_saved": true,
                }));
            } else {
                println!("Rede '{}' já estava salva.", existing.name);
                println!("Use `clarp hop {}` para conectar.", existing.name);
            }
            return Ok(());
        }
        return Err(CliError::usage(format!(
            "Já existe uma rede salva com o nome '{name}' e outra senha. Use `clarp drop {name}` antes de salvar novamente."
        )));
    }

    let network = Network {
        id: new_id(),
        name,
        secret,
        created_at: now_secs(),
        auto_connect: false,
    };
    store.networks.insert(0, network.clone());
    save_cli_store(&dir, &store)?;
    let invite = build_invite(&network);

    if json {
        print_json(&json!({
            "id": network.id,
            "name": network.name,
            "secret": network.secret,
            "invite": invite,
            "created_at": network.created_at,
            "already_saved": false,
        }));
    } else {
        println!("Rede salva:");
        println!("  Nome: {}", network.name);
        println!("Use `clarp hop {}` para conectar.", network.name);
    }
    Ok(())
}

fn cmd_index(json: bool, show_secrets: bool) -> Result<(), CliError> {
    let dir = ensure_data_dir()?;
    let store = load_cli_store(&dir);
    let state = load_state(&dir);
    let active_pid_alive = live_pid(&dir).is_some();

    let is_active = |net: &Network| -> bool {
        active_pid_alive && state.active_id.as_deref() == Some(net.id.as_str())
    };

    if json {
        let items: Vec<Value> = store
            .networks
            .iter()
            .map(|net| {
                let mut obj = json!({
                    "id": net.id,
                    "name": net.name,
                    "created_at": net.created_at,
                    "created_at_utc": format_timestamp(net.created_at),
                    "active": is_active(net),
                });
                if show_secrets {
                    obj["secret"] = json!(net.secret);
                    obj["invite"] = json!(build_invite(net));
                } else {
                    obj["secret_masked"] = json!(mask_secret(&net.secret));
                }
                obj
            })
            .collect();
        print_json(&Value::Array(items));
        return Ok(());
    }

    if store.networks.is_empty() {
        println!("Nenhuma rede salva. Use `clarp gen` ou `clarp sneak` para adicionar.");
        return Ok(());
    }

    let rows: Vec<(String, String, String, String)> = store
        .networks
        .iter()
        .map(|net| {
            let secret = if show_secrets {
                net.secret.clone()
            } else {
                mask_secret(&net.secret)
            };
            let active = if is_active(net) { "sim" } else { "-" };
            (
                net.name.clone(),
                secret,
                format_timestamp(net.created_at),
                active.to_string(),
            )
        })
        .collect();

    let w_name = rows
        .iter()
        .map(|r| r.0.chars().count())
        .max()
        .unwrap_or(0)
        .max(4);
    let w_secret = rows
        .iter()
        .map(|r| r.1.chars().count())
        .max()
        .unwrap_or(0)
        .max(5);
    println!(
        "{:<w_name$}  {:<w_secret$}  {:<23}  {}",
        "NOME", "SENHA", "CRIADA (UTC)", "ATIVA"
    );
    for (name, secret, created, active) in rows {
        println!("{name:<w_name$}  {secret:<w_secret$}  {created:<23}  {active}");
    }
    Ok(())
}

fn cmd_hop(json: bool, name: &str, no_tun: bool, wait_secs: u64) -> Result<(), CliError> {
    let dir = ensure_data_dir()?;
    let store = load_cli_store(&dir);
    let network = find_network(&store, name).cloned().ok_or_else(|| {
        CliError::runtime(format!(
            "Rede '{}' não encontrada. Use `clarp index` para listar as redes salvas.",
            name.trim()
        ))
    })?;

    if !no_tun && !is_root() {
        return Err(CliError::privilege(format!(
            "O comando `hop` precisa de root para criar a interface TUN. Execute com sudo (ex.: `sudo clarp hop {}`) ou use `--no-tun` apenas para testes.",
            network.name
        )));
    }

    let extra_dirs = vec![dir.join("bin")];
    let core = resolve_binary_with_extra("easytier-core", &extra_dirs);
    let cli_bin = resolve_binary_with_extra("easytier-cli", &extra_dirs);
    if !core.is_file() || !cli_bin.is_file() {
        return Err(CliError::runtime(format!(
            "Binários do EasyTier não encontrados (core: {}; cli: {}). Coloque `easytier-core` e `easytier-cli` em {} ou no PATH, defina CLOUD_LARP_ET_BIN_DIR ou execute `pnpm easytier:fetch` no repositório.",
            core.display(),
            cli_bin.display(),
            dir.join("bin").display()
        )));
    }

    // Encerra um motor anterior, se houver.
    let pid_file = pid_path(&dir);
    if let Some(pid) = live_pid(&dir) {
        terminate_pid(pid)?;
    }
    let _ = fs::remove_file(&pid_file);
    if load_state(&dir).active_id.is_some() {
        save_state(&dir, &CliState::default())?;
    }

    let nodes = effective_public_nodes(&dir, &store);
    let config_path = write_config(&dir, &network, &nodes).map_err(CliError::runtime)?;
    let log = log_path(&dir);
    let mut extra_args = Vec::new();
    if no_tun {
        extra_args.push("--no-tun=true".to_string());
    }
    let pid = start_core_direct_with(&core, &config_path, &log, &pid_file, &extra_args)
        .map_err(CliError::runtime)?;
    save_state(
        &dir,
        &CliState {
            active_id: Some(network.id.clone()),
            started_at: Some(now_secs()),
            no_tun,
        },
    )?;

    // Arquivos criados como root precisam voltar ao dono do usuário invocador para
    // que `status`, `bail`, `drop` e próximos `hop` funcionem sem sudo.
    let sudo = SudoUser::from_env();
    let instances_dir = dir.join("instances");
    let state = state_path(&dir);
    for path in [
        instances_dir.as_path(),
        config_path.as_path(),
        log.as_path(),
        pid_file.as_path(),
        state.as_path(),
    ] {
        chown_to_invoker(path, sudo.as_ref());
    }

    let started = Instant::now();
    let deadline = started + Duration::from_secs(wait_secs);
    let mut last_err: Option<String> = None;
    loop {
        let (node, _peers, err) = fetch_status_with_cli(&cli_bin);
        if let Some(node) = node.as_ref() {
            let ip = strip_prefix_len(&node.ipv4);
            // Em `--no-tun` o EasyTier não cria interface/virtual IP: o RPC responder
            // já indica que o motor subiu.
            let connected = if no_tun { true } else { !ip.is_empty() };
            if connected {
                let virtual_ip = if ip.is_empty() {
                    None
                } else {
                    Some(ip.clone())
                };
                if json {
                    print_json(&json!({
                        "status": "connected",
                        "network": { "id": network.id, "name": network.name },
                        "virtual_ip": virtual_ip,
                        "hostname": node.hostname,
                        "pid": pid,
                        "no_tun": no_tun,
                    }));
                } else {
                    println!("Conectado à rede {}", network.name);
                    if no_tun {
                        println!("  Modo --no-tun: sem interface TUN/IP virtual (apenas testes)");
                    } else {
                        println!("  IP virtual: {ip}");
                    }
                    if !node.hostname.is_empty() {
                        println!("  Hostname:   {}", node.hostname);
                    }
                }
                return Ok(());
            }
        }
        if let Some(e) = err {
            last_err = Some(e);
        }
        if !pid_is_alive(pid) && started.elapsed() >= Duration::from_millis(300) {
            let _ = fs::remove_file(&pid_file);
            save_state(&dir, &CliState::default())?;
            let tail = read_log_tail(&log, 20).join("\n");
            let reason = last_err.unwrap_or_else(|| "PID não está mais ativo".to_string());
            return Err(CliError::runtime(format!(
                "O motor EasyTier encerrou antes de conectar ({reason}). Últimas linhas de {}:\n{tail}",
                log.display()
            )));
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(250));
    }

    Err(CliError::runtime(format!(
        "Tempo limite ({}s) aguardando o IP virtual da rede '{}'. O motor continua em execução (PID {}) — verifique `clarp status` e o log em {}; se o TUN/DHCP demorar mais, tente `clarp hop {} --wait 60`; use `clarp bail` para encerrar.",
        wait_secs,
        network.name,
        pid,
        log.display(),
        network.name
    )))
}

fn cmd_bail(json: bool) -> Result<(), CliError> {
    let dir = ensure_data_dir()?;
    let state = load_state(&dir);
    let pid_file = pid_path(&dir);
    let pid = live_pid(&dir);
    let active_name = state
        .active_id
        .as_deref()
        .and_then(|id| {
            load_cli_store(&dir)
                .networks
                .into_iter()
                .find(|n| n.id == id)
        })
        .map(|n| n.name);

    let was_connected = pid.is_some();
    if let Some(pid) = pid {
        terminate_pid(pid)?;
    }
    let _ = fs::remove_file(&pid_file);
    if state.active_id.is_some() || state.started_at.is_some() {
        save_state(&dir, &CliState::default())?;
    }

    if json {
        print_json(&json!({
            "status": "disconnected",
            "was_connected": was_connected,
            "active_network": active_name,
        }));
    } else if was_connected {
        match &active_name {
            Some(name) => println!("Desconectado da rede '{name}'."),
            None => println!("Desconectado."),
        }
    } else if active_name.is_some() {
        println!("Nenhuma conexão ativa (estado antigo limpo).");
    } else {
        println!("Nenhuma conexão ativa.");
    }
    Ok(())
}

fn cmd_drop(json: bool, name: &str) -> Result<(), CliError> {
    let dir = ensure_data_dir()?;
    let mut store = load_cli_store(&dir);
    let index = {
        let wanted = name.trim();
        store
            .networks
            .iter()
            .position(|n| n.name == wanted)
            .ok_or_else(|| {
                CliError::runtime(format!(
                    "Rede '{}' não encontrada. Use `clarp index` para listar as redes salvas.",
                    wanted
                ))
            })?
    };
    let network = store.networks[index].clone();
    let state = load_state(&dir);
    let is_active = state.active_id.as_deref() == Some(network.id.as_str());
    let was_active = is_active && live_pid(&dir).is_some();

    if is_active {
        if let Some(pid) = live_pid(&dir) {
            terminate_pid(pid)?;
        }
        let _ = fs::remove_file(pid_path(&dir));
        save_state(&dir, &CliState::default())?;
    }

    store.networks.remove(index);
    save_cli_store(&dir, &store)?;
    let _ = fs::remove_file(instance_path(&dir, &network.id));

    if json {
        print_json(&json!({
            "removed": network.name,
            "was_active": was_active,
        }));
    } else {
        println!("Rede removida: {}", network.name);
    }
    Ok(())
}

fn cmd_status(json: bool) -> Result<(), CliError> {
    let dir = ensure_data_dir()?;
    let store = load_cli_store(&dir);
    let state = load_state(&dir);
    let log = log_path(&dir);

    let active = state
        .active_id
        .as_deref()
        .and_then(|id| store.networks.iter().find(|n| n.id == id))
        .cloned();

    let Some(network) = active else {
        if json {
            print_json(&json!({
                "status": "disconnected",
                "active_network": null,
                "virtual_ip": null,
                "hostname": null,
                "peers": [],
                "pid": null,
                "log_path": log,
            }));
        } else {
            println!("Desconectado.");
        }
        return Ok(());
    };

    let pid = read_pid(&pid_path(&dir)).filter(|p| pid_is_alive(*p));

    if pid.is_none() {
        if json {
            print_json(&json!({
                "status": "stopped",
                "active_network": { "id": network.id, "name": network.name },
                "virtual_ip": null,
                "hostname": null,
                "peers": [],
                "pid": null,
                "log_path": log,
            }));
        } else {
            println!("Rede: {}", network.name);
            println!("Estado: motor parado");
            println!("O processo do motor não está em execução; use `clarp bail` para limpar o estado ou `clarp hop {}` para reconectar.", network.name);
            println!("Log: {}", log.display());
        }
        return Ok(());
    }
    let pid = pid.unwrap();

    let extra_dirs = vec![dir.join("bin")];
    let cli_bin = resolve_binary_with_extra("easytier-cli", &extra_dirs);
    if !cli_bin.is_file() {
        return Err(CliError::runtime(format!(
            "Binário easytier-cli não encontrado em {}. Coloque os binários do EasyTier em {} ou no PATH.",
            cli_bin.display(),
            dir.join("bin").display()
        )));
    }

    let (node, peers, err) = fetch_status_with_cli(&cli_bin);
    let ip_opt = node
        .as_ref()
        .map(|n| strip_prefix_len(&n.ipv4))
        .filter(|ip| !ip.is_empty());
    let (status, ip, hostname): (&str, Option<String>, Option<String>) = match &node {
        Some(NodeInfo { hostname, .. }) if state.no_tun => {
            ("connected", None, Some(hostname.clone()))
        }
        Some(NodeInfo { ipv4, hostname }) if !strip_prefix_len(ipv4).is_empty() => (
            "connected",
            Some(strip_prefix_len(ipv4)),
            Some(hostname.clone()),
        ),
        Some(_) if err.is_none() => (
            "connecting",
            ip_opt,
            node.as_ref().map(|n| n.hostname.clone()),
        ),
        _ if err.is_some() => ("error", None, None),
        _ => (
            "connecting",
            None,
            node.as_ref().map(|n| n.hostname.clone()),
        ),
    };

    if json {
        let mut obj = json!({
            "status": status,
            "active_network": { "id": network.id, "name": network.name },
            "virtual_ip": ip,
            "hostname": hostname,
            "peers": peers,
            "pid": pid,
            "no_tun": state.no_tun,
            "log_path": log,
        });
        if let Some(e) = &err {
            obj["error"] = json!(e);
        }
        print_json(&obj);
        return Ok(());
    }

    let label = match status {
        "connected" => "conectada",
        "connecting" => "conectando",
        "error" => "erro",
        other => other,
    };
    println!("Rede: {}", network.name);
    println!("Estado: {label}");
    println!("IP virtual: {}", ip.as_deref().unwrap_or("-"));
    if let Some(host) = hostname.as_deref().filter(|h| !h.is_empty()) {
        println!("Hostname: {host}");
    }
    if let Some(e) = &err {
        println!("Erro: {e}");
    }
    print_peers(&peers);
    println!("Log: {}", log.display());
    Ok(())
}

fn print_peers(peers: &[PeerInfo]) {
    if peers.is_empty() {
        println!("Peers: nenhum");
        return;
    }
    println!("Peers ({}):", peers.len());
    let rows: Vec<[String; 5]> = peers
        .iter()
        .map(|p| {
            [
                p.hostname.clone(),
                p.ipv4.clone(),
                p.lat_ms.clone(),
                p.cost.clone(),
                p.tunnel_proto.clone(),
            ]
        })
        .collect();
    let widths = [
        rows.iter()
            .map(|r| r[0].chars().count())
            .max()
            .unwrap_or(0)
            .max(4),
        rows.iter()
            .map(|r| r[1].chars().count())
            .max()
            .unwrap_or(0)
            .max(15),
        rows.iter()
            .map(|r| r[2].chars().count())
            .max()
            .unwrap_or(0)
            .max(7),
        rows.iter()
            .map(|r| r[3].chars().count())
            .max()
            .unwrap_or(0)
            .max(4),
    ];
    println!(
        "  {:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {}",
        "HOST",
        "IP",
        "LAT(ms)",
        "COST",
        "PROTO",
        w0 = widths[0],
        w1 = widths[1],
        w2 = widths[2],
        w3 = widths[3]
    );
    for r in rows {
        println!(
            "  {:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {}",
            r[0],
            r[1],
            r[2],
            r[3],
            r[4],
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2],
            w3 = widths[3]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hop_default_wait_covers_slow_tun_and_dhcp() {
        let cli = Cli::try_parse_from(["clarp", "hop", "minha-rede"]).unwrap();
        match cli.command {
            Commands::Hop {
                name,
                no_tun,
                wait,
            } => {
                assert_eq!(name, "minha-rede");
                assert!(!no_tun);
                assert_eq!(wait, 30);
            }
            _ => panic!("esperado subcomando hop"),
        }
    }
}
