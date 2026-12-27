use clarp_core::config::{
    self, build_invite, effective_public_nodes, generate_network, load_store, parse_invite,
    save_store, store_path, validate_network_fields, validate_network_name, InviteData, Network,
    Store,
};
use clarp_core::easytier::{
    self, fetch_status, read_log_tail, start_core, stop_core, write_config, PeerInfo,
};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Serialize)]
pub struct AppStateView {
    pub status: String,
    pub active_network: Option<Network>,
    pub virtual_ip: Option<String>,
    pub peers: Vec<PeerInfo>,
    pub logs: Vec<String>,
    pub error: Option<String>,
    pub binaries_ready: bool,
    pub binary_path: String,
    pub public_nodes: Vec<String>,
}

struct CoreState {
    store: Store,
    app_data_dir: PathBuf,
    status: String,
    active: Option<Network>,
    virtual_ip: Option<String>,
    peers: Vec<PeerInfo>,
    error: Option<String>,
    started_at: Option<Instant>,
}

/// `core` protege apenas dados em memória (nunca é mantido durante processos externos).
/// `ops` serializa iniciar/encerrar o motor sem bloquear as consultas da UI.
struct SharedState {
    core: Mutex<CoreState>,
    ops: Mutex<()>,
}

impl SharedState {
    fn new(core: CoreState) -> Arc<Self> {
        Arc::new(Self {
            core: Mutex::new(core),
            ops: Mutex::new(()),
        })
    }

    fn lock(&self) -> MutexGuard<'_, CoreState> {
        self.core.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn op_guard(&self) -> MutexGuard<'_, ()> {
        self.ops.lock().unwrap_or_else(|e| e.into_inner())
    }
}

struct AppState(Arc<SharedState>);

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("Falha ao localizar pasta de dados: {e}"))
}

fn view(state: &CoreState) -> AppStateView {
    let (binaries_ready, binary_path) = easytier::binary_status();
    let log_path = state.app_data_dir.join("easytier.log");
    AppStateView {
        status: state.status.clone(),
        active_network: state.active.clone(),
        virtual_ip: state.virtual_ip.clone(),
        peers: state.peers.clone(),
        logs: read_log_tail(&log_path, 40),
        error: state.error.clone(),
        binaries_ready,
        binary_path,
        public_nodes: effective_public_nodes(&state.app_data_dir, &state.store),
    }
}

fn build_view(shared: &SharedState) -> AppStateView {
    view(&shared.lock())
}

fn persist(state: &CoreState) {
    let path = store_path(&state.app_data_dir);
    if let Err(e) = save_store(&path, &state.store) {
        eprintln!("[cloud-larp] falha ao salvar configuração: {e}");
    }
}

fn tray_image(status: &str) -> Image<'static> {
    let bytes: &[u8] = match status {
        "connected" => include_bytes!("../icons/tray-online.png"),
        "connecting" => include_bytes!("../icons/tray-connecting.png"),
        "error" => include_bytes!("../icons/tray-error.png"),
        _ => include_bytes!("../icons/tray-offline.png"),
    };
    Image::from_bytes(bytes).unwrap_or_else(|_| Image::new(&[], 1, 1))
}

fn set_tray_icon(app: &AppHandle, status: &str) {
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_icon(Some(tray_image(status)));
        let label = match status {
            "connected" => "Cloud LARP · Conectado",
            "connecting" => "Cloud LARP · Conectando...",
            "error" => "Cloud LARP · Erro",
            _ => "Cloud LARP · Desconectado",
        };
        let _ = tray.set_tooltip(Some(label));
    }
}

/// Emite o estado já calculado, sem manter o mutex do core durante IPC/tray.
fn emit_snapshot(app: &AppHandle, snapshot: AppStateView) {
    let status = snapshot.status.clone();
    let _ = app.emit("larp://state", snapshot);
    set_tray_icon(app, &status);
}

fn emit_state(app: &AppHandle, shared: &SharedState) {
    emit_snapshot(app, build_view(shared));
}

fn friendly_error(err: &str, app_data_dir: &Path) -> String {
    let log = read_log_tail(&app_data_dir.join("easytier.log"), 40)
        .join("\n")
        .to_lowercase();
    if [
        "polkit",
        "not authorized",
        "request dismissed",
        "authentication",
        "não autorizado",
    ]
    .iter()
    .any(|needle| log.contains(needle))
    {
        return "Autorização de administrador negada ou cancelada. Confirme o prompt do sistema (pkexec/UAC) para iniciar a rede."
            .to_string();
    }
    if err.contains("Connection refused") || err.contains("os error 111") {
        return format!(
            "O motor EasyTier não iniciou. Se apareceu uma solicitação de administrador, confirme-a. ({err})"
        );
    }
    err.to_string()
}

fn start_network(app: &AppHandle, shared: &SharedState, network: Network) -> Result<(), String> {
    let (app_data_dir, nodes) = {
        let core = shared.lock();
        (
            core.app_data_dir.clone(),
            effective_public_nodes(&core.app_data_dir, &core.store),
        )
    };
    let config_path = write_config(&app_data_dir, &network, &nodes)?;
    let log_path = app_data_dir.join("easytier.log");
    let pid_path = app_data_dir.join("easytier.pid");
    // Elevação (pkexec/UAC) ocorre sem segurar o mutex de estado.
    start_core(&config_path, &log_path, &pid_path)?;

    {
        let mut core = shared.lock();
        core.active = Some(network);
        core.status = "connecting".to_string();
        core.virtual_ip = None;
        core.peers.clear();
        core.error = None;
        core.started_at = Some(Instant::now());
        core.store.active_id = core.active.as_ref().map(|n| n.id.clone());
        persist(&core);
    }
    emit_state(app, shared);
    Ok(())
}

fn stop_network(app: &AppHandle, shared: &SharedState) {
    let pid_path = {
        let mut core = shared.lock();
        core.status = "disconnected".to_string();
        core.active = None;
        core.virtual_ip = None;
        core.peers.clear();
        core.error = None;
        core.started_at = None;
        core.store.active_id = None;
        persist(&core);
        core.app_data_dir.join("easytier.pid")
    };
    emit_state(app, shared);
    // Encerrar o processo pode exigir pkexec; nunca bloquear a UI por isso.
    let _ = stop_core(&pid_path);
}

fn spawn_poller(app: AppHandle, shared: Arc<SharedState>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(2));
        // Se outra operação estiver usando o estado, pula este ciclo.
        let status = match shared.core.try_lock() {
            Ok(core) => core.status.clone(),
            Err(_) => continue,
        };
        if status != "connecting" && status != "connected" {
            continue;
        }
        // Consulta ao easytier-cli FORA de qualquer mutex: um RPC lento não trava a UI.
        let (node, peers, err) = fetch_status();
        let mut core = shared.lock();
        if core.status != "connecting" && core.status != "connected" {
            continue;
        }
        if let Some(node) = node {
            let ip = node
                .ipv4
                .split('/')
                .next()
                .unwrap_or(&node.ipv4)
                .to_string();
            if !ip.is_empty() {
                core.virtual_ip = Some(ip);
                core.status = "connected".to_string();
                core.error = None;
            }
        }
        core.peers = peers;
        if let Some(e) = err {
            let grace = core
                .started_at
                .map(|t| t.elapsed() < std::time::Duration::from_secs(6))
                .unwrap_or(false);
            if !grace && core.virtual_ip.is_none() {
                core.status = "error".to_string();
                core.error = Some(friendly_error(&e, &core.app_data_dir));
            }
        }
        let snapshot = view(&core);
        drop(core);
        emit_snapshot(&app, snapshot);
    });
}

#[tauri::command]
fn get_state(shared: State<'_, AppState>) -> AppStateView {
    build_view(&shared.0)
}

#[tauri::command]
fn list_networks(shared: State<'_, AppState>) -> Vec<Network> {
    shared.0.lock().store.networks.clone()
}

#[tauri::command]
fn create_network(
    app: AppHandle,
    shared: State<'_, AppState>,
    name: Option<String>,
) -> Result<Network, String> {
    let mut net = generate_network();
    if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
        net.name = validate_network_name(&name)?;
    }
    {
        let mut core = shared.0.lock();
        core.store.networks.insert(0, net.clone());
        persist(&core);
    }
    emit_state(&app, &shared.0);
    Ok(net)
}

#[tauri::command]
fn join_network(
    app: AppHandle,
    shared: State<'_, AppState>,
    name: String,
    secret: String,
) -> Result<Network, String> {
    validate_network_fields(&name, &secret)?;
    let net = {
        let mut core = shared.0.lock();
        if let Some(existing) = core
            .store
            .networks
            .iter()
            .find(|n| n.name == name.trim() && n.secret == secret.trim())
        {
            return Ok(existing.clone());
        }
        let net = Network {
            id: generate_network().id,
            name: name.trim().to_string(),
            secret: secret.trim().to_string(),
            created_at: config::now_secs(),
            auto_connect: false,
        };
        core.store.networks.insert(0, net.clone());
        persist(&core);
        net
    };
    emit_state(&app, &shared.0);
    Ok(net)
}

#[tauri::command]
fn parse_invite_code(code: String) -> Result<InviteData, String> {
    parse_invite(&code)
}

#[tauri::command]
fn get_invite_code(shared: State<'_, AppState>, id: String) -> Result<String, String> {
    let core = shared.0.lock();
    let net = core
        .store
        .networks
        .iter()
        .find(|n| n.id == id)
        .ok_or_else(|| "Rede não encontrada.".to_string())?;
    Ok(build_invite(net))
}

#[tauri::command]
fn connect_network(
    app: AppHandle,
    shared: State<'_, AppState>,
    id: String,
) -> Result<AppStateView, String> {
    let _op = shared.0.op_guard();
    {
        let core = shared.0.lock();
        if core.status != "disconnected" && core.status != "error" {
            drop(core);
            stop_network(&app, &shared.0);
        }
    }
    let net = shared
        .0
        .lock()
        .store
        .networks
        .iter()
        .find(|n| n.id == id)
        .cloned()
        .ok_or_else(|| "Rede não encontrada.".to_string())?;
    start_network(&app, &shared.0, net)?;
    Ok(build_view(&shared.0))
}

#[tauri::command]
fn disconnect(app: AppHandle, shared: State<'_, AppState>) -> AppStateView {
    let _op = shared.0.op_guard();
    stop_network(&app, &shared.0);
    build_view(&shared.0)
}

#[tauri::command]
fn remove_network(app: AppHandle, shared: State<'_, AppState>, id: String) -> Vec<Network> {
    let _op = shared.0.op_guard();
    let is_active = shared.0.lock().active.as_ref().map(|n| n.id.as_str()) == Some(id.as_str());
    if is_active {
        stop_network(&app, &shared.0);
    }
    let networks = {
        let mut core = shared.0.lock();
        core.store.networks.retain(|n| n.id != id);
        let path = core
            .app_data_dir
            .join("instances")
            .join(format!("{id}.toml"));
        let _ = fs::remove_file(path);
        persist(&core);
        core.store.networks.clone()
    };
    emit_state(&app, &shared.0);
    networks
}

#[tauri::command]
fn set_auto_connect(
    app: AppHandle,
    shared: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Vec<Network> {
    let networks = {
        let mut core = shared.0.lock();
        for net in &mut core.store.networks {
            if net.id == id {
                net.auto_connect = enabled;
            }
        }
        persist(&core);
        core.store.networks.clone()
    };
    emit_state(&app, &shared.0);
    networks
}

#[tauri::command]
fn get_public_nodes(shared: State<'_, AppState>) -> Vec<String> {
    let core = shared.0.lock();
    effective_public_nodes(&core.app_data_dir, &core.store)
}

#[tauri::command]
fn set_public_nodes(
    app: AppHandle,
    shared: State<'_, AppState>,
    nodes: Vec<String>,
) -> Result<Vec<String>, String> {
    let cleaned: Vec<String> = nodes
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    for uri in &cleaned {
        if !config::is_valid_node_uri(uri) {
            return Err(format!("URI de nó inválida: {uri}"));
        }
    }
    {
        let mut core = shared.0.lock();
        core.store.public_nodes = Some(cleaned.clone());
        persist(&core);
    }
    emit_state(&app, &shared.0);
    Ok(cleaned)
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> Result<(), String> {
    let show = MenuItem::with_id(app, "show", "Abrir Cloud LARP", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let toggle = MenuItem::with_id(app, "toggle", "Conectar / Desconectar", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quit =
        MenuItem::with_id(app, "quit", "Sair", true, None::<&str>).map_err(|e| e.to_string())?;
    let menu = Menu::with_items(app, &[&show, &toggle, &quit]).map_err(|e| e.to_string())?;

    TrayIconBuilder::with_id("main-tray")
        .icon(tray_image("disconnected"))
        .menu(&menu)
        .tooltip("Cloud LARP")
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "toggle" => {
                let shared = app.state::<AppState>().0.clone();
                let _op = shared.op_guard();
                let status = shared.lock().status.clone();
                if status == "connected" || status == "connecting" {
                    stop_network(app, &shared);
                } else {
                    let choice = {
                        let core = shared.lock();
                        core.active
                            .clone()
                            .or_else(|| {
                                core.store
                                    .active_id
                                    .as_ref()
                                    .and_then(|id| core.store.networks.iter().find(|n| &n.id == id))
                                    .cloned()
                            })
                            .or_else(|| core.store.networks.first().cloned())
                    };
                    if let Some(net) = choice {
                        let _ = start_network(app, &shared, net);
                    } else {
                        show_main_window(app);
                    }
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = data_dir(app.handle())?;
            fs::create_dir_all(&dir).map_err(|e| format!("Falha ao criar pasta de dados: {e}"))?;
            let path = store_path(&dir);
            let store = load_store(&path);

            let auto_network = store
                .active_id
                .as_ref()
                .and_then(|id| {
                    store
                        .networks
                        .iter()
                        .find(|n| &n.id == id && n.auto_connect)
                })
                .cloned();

            let core = CoreState {
                store,
                app_data_dir: dir,
                status: "disconnected".to_string(),
                active: None,
                virtual_ip: None,
                peers: Vec::new(),
                error: None,
                started_at: None,
            };
            let shared = SharedState::new(core);
            app.manage(AppState(shared.clone()));

            build_tray(app.handle())?;
            show_main_window(app.handle());

            let handle = app.handle().clone();
            if let Some(net) = auto_network {
                let _op = shared.op_guard();
                let _ = start_network(&handle, &shared, net);
            } else {
                emit_state(&handle, &shared);
            }

            spawn_poller(handle, shared);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            list_networks,
            create_network,
            join_network,
            parse_invite_code,
            get_invite_code,
            connect_network,
            disconnect,
            remove_network,
            set_auto_connect,
            get_public_nodes,
            set_public_nodes
        ])
        .run(tauri::generate_context!())
        .expect("erro ao executar Cloud LARP");
}
