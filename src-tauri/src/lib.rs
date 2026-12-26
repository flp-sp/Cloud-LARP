mod config;
mod easytier;

use config::{
    build_invite, effective_public_nodes, generate_network, load_store, parse_invite, save_store,
    store_path, validate_network_fields, InviteData, Network, Store,
};
use easytier::{fetch_status, read_log_tail, start_core, stop_core, write_config, PeerInfo};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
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

struct AppState(Arc<Mutex<CoreState>>);

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("Falha ao localizar pasta de dados: {e}"))
}

fn view(state: &CoreState, app_data_dir: &PathBuf) -> AppStateView {
    let (binaries_ready, binary_path) = easytier::binary_status();
    let log_path = app_data_dir.join("easytier.log");
    AppStateView {
        status: state.status.clone(),
        active_network: state.active.clone(),
        virtual_ip: state.virtual_ip.clone(),
        peers: state.peers.clone(),
        logs: read_log_tail(&log_path, 40),
        error: state.error.clone(),
        binaries_ready,
        binary_path,
        public_nodes: effective_public_nodes(app_data_dir, &state.store),
    }
}

fn persist(state: &CoreState) {
    let path = store_path(&state.app_data_dir);
    if let Err(e) = save_store(&path, &state.store) {
        eprintln!("[cloud-larp] falha ao salvar configuração: {e}");
    }
}

fn set_tray_icon(app: &AppHandle, status: &str) {
    let name = match status {
        "connected" => "tray-online.png",
        "connecting" => "tray-connecting.png",
        "error" => "tray-error.png",
        _ => "tray-offline.png",
    };
    if let Ok(dir) = app.path().resource_dir() {
        let icon_path = dir.join("icons").join(name);
        if let Ok(image) = Image::from_path(icon_path) {
            if let Some(tray) = app.tray_by_id("main-tray") {
                let _ = tray.set_icon(Some(image));
            }
        }
    }
    if let Some(tray) = app.tray_by_id("main-tray") {
        let label = match status {
            "connected" => "Cloud LARP · Conectado",
            "connecting" => "Cloud LARP · Conectando...",
            "error" => "Cloud LARP · Erro",
            _ => "Cloud LARP · Desconectado",
        };
        let _ = tray.set_tooltip(Some(label));
    }
}

fn emit_state(app: &AppHandle, state: &CoreState) {
    let snapshot = view(state, &state.app_data_dir);
    let _ = app.emit("larp://state", snapshot);
    set_tray_icon(app, &state.status);
}

fn start_network(app: &AppHandle, guard: &mut CoreState, network: Network) -> Result<(), String> {
    let nodes = effective_public_nodes(&guard.app_data_dir, &guard.store);
    let config_path = write_config(&guard.app_data_dir, &network, &nodes)?;
    let log_path = guard.app_data_dir.join("easytier.log");
    let pid_path = guard.app_data_dir.join("easytier.pid");
    start_core(&config_path, &log_path, &pid_path)?;

    guard.active = Some(network);
    guard.status = "connecting".to_string();
    guard.virtual_ip = None;
    guard.peers.clear();
    guard.error = None;
    guard.started_at = Some(Instant::now());
    guard.store.active_id = guard.active.as_ref().map(|n| n.id.clone());
    persist(guard);
    emit_state(app, guard);
    Ok(())
}

fn stop_network(app: &AppHandle, guard: &mut CoreState) {
    let pid_path = guard.app_data_dir.join("easytier.pid");
    let _ = stop_core(&pid_path);
    guard.status = "disconnected".to_string();
    guard.active = None;
    guard.virtual_ip = None;
    guard.peers.clear();
    guard.error = None;
    guard.started_at = None;
    guard.store.active_id = None;
    persist(guard);
    emit_state(app, guard);
}

fn spawn_poller(app: AppHandle, state: Arc<Mutex<CoreState>>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(2));
        let mut guard = state.lock().unwrap();
        if guard.status == "connecting" || guard.status == "connected" {
            let (node, peers, err) = fetch_status();
            if let Some(node) = node {
                let ip = node.ipv4.split('/').next().unwrap_or(&node.ipv4).to_string();
                if !ip.is_empty() {
                    guard.virtual_ip = Some(ip);
                    guard.status = "connected".to_string();
                    guard.error = None;
                }
            }
            guard.peers = peers;
            if let Some(e) = err {
                let grace = guard
                    .started_at
                    .map(|t| t.elapsed() < Duration::from_secs(6))
                    .unwrap_or(false);
                if !grace && guard.virtual_ip.is_none() {
                    guard.status = "error".to_string();
                    guard.error = Some(e);
                }
            }
            emit_state(&app, &guard);
        }
    });
}

#[tauri::command]
fn get_state(shared: State<'_, AppState>) -> AppStateView {
    let guard = shared.0.lock().unwrap();
    view(&guard, &guard.app_data_dir)
}

#[tauri::command]
fn list_networks(shared: State<'_, AppState>) -> Vec<Network> {
    shared.0.lock().unwrap().store.networks.clone()
}

#[tauri::command]
fn create_network(app: AppHandle, shared: State<'_, AppState>) -> Network {
    let mut guard = shared.0.lock().unwrap();
    let net = generate_network();
    guard.store.networks.insert(0, net.clone());
    persist(&guard);
    emit_state(&app, &guard);
    net
}

#[tauri::command]
fn join_network(
    app: AppHandle,
    shared: State<'_, AppState>,
    name: String,
    secret: String,
) -> Result<Network, String> {
    validate_network_fields(&name, &secret)?;
    let mut guard = shared.0.lock().unwrap();
    if let Some(existing) = guard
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
    guard.store.networks.insert(0, net.clone());
    persist(&guard);
    emit_state(&app, &guard);
    Ok(net)
}

#[tauri::command]
fn parse_invite_code(code: String) -> Result<InviteData, String> {
    parse_invite(&code)
}

#[tauri::command]
fn get_invite_code(shared: State<'_, AppState>, id: String) -> Result<String, String> {
    let guard = shared.0.lock().unwrap();
    let net = guard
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
    let mut guard = shared.0.lock().unwrap();
    if guard.status != "disconnected" && guard.status != "error" {
        stop_network(&app, &mut guard);
    }
    let net = guard
        .store
        .networks
        .iter()
        .find(|n| n.id == id)
        .cloned()
        .ok_or_else(|| "Rede não encontrada.".to_string())?;
    start_network(&app, &mut guard, net)?;
    Ok(view(&guard, &guard.app_data_dir))
}

#[tauri::command]
fn disconnect(app: AppHandle, shared: State<'_, AppState>) -> AppStateView {
    let mut guard = shared.0.lock().unwrap();
    stop_network(&app, &mut guard);
    view(&guard, &guard.app_data_dir)
}

#[tauri::command]
fn remove_network(app: AppHandle, shared: State<'_, AppState>, id: String) -> Vec<Network> {
    let mut guard = shared.0.lock().unwrap();
    if guard.active.as_ref().map(|n| n.id.as_str()) == Some(id.as_str()) {
        stop_network(&app, &mut guard);
    }
    guard.store.networks.retain(|n| n.id != id);
    let path = guard.app_data_dir.join("instances").join(format!("{id}.toml"));
    let _ = fs::remove_file(path);
    persist(&guard);
    guard.store.networks.clone()
}

#[tauri::command]
fn set_auto_connect(
    app: AppHandle,
    shared: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Vec<Network> {
    let mut guard = shared.0.lock().unwrap();
    for net in &mut guard.store.networks {
        if net.id == id {
            net.auto_connect = enabled;
        }
    }
    persist(&guard);
    emit_state(&app, &guard);
    guard.store.networks.clone()
}

#[tauri::command]
fn get_public_nodes(shared: State<'_, AppState>) -> Vec<String> {
    let guard = shared.0.lock().unwrap();
    effective_public_nodes(&guard.app_data_dir, &guard.store)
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
    let mut guard = shared.0.lock().unwrap();
    guard.store.public_nodes = Some(cleaned.clone());
    persist(&guard);
    emit_state(&app, &guard);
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
    let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let menu = Menu::with_items(app, &[&show, &toggle, &quit]).map_err(|e| e.to_string())?;

    let initial_icon = app
        .path()
        .resource_dir()
        .ok()
        .and_then(|dir| Image::from_path(dir.join("icons/tray-offline.png")).ok())
        .unwrap_or_else(|| {
            Image::from_bytes(include_bytes!("../icons/tray-offline.png"))
                .unwrap_or_else(|_| Image::new(&[], 1, 1))
        });
    TrayIconBuilder::with_id("main-tray")
        .icon(initial_icon)
        .menu(&menu)
        .tooltip("Cloud LARP")
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "toggle" => {
                let state = app.state::<AppState>();
                let mut guard = state.0.lock().unwrap();
                if guard.status == "connected" || guard.status == "connecting" {
                    stop_network(app, &mut guard);
                } else {
                    let choice = guard.active.clone().or_else(|| {
                        guard
                            .store
                            .active_id
                            .as_ref()
                            .and_then(|id| guard.store.networks.iter().find(|n| &n.id == id))
                            .cloned()
                    }).or_else(|| guard.store.networks.first().cloned());
                    if let Some(net) = choice {
                        let _ = start_network(app, &mut guard, net);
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
                .and_then(|id| store.networks.iter().find(|n| &n.id == id && n.auto_connect))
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
            app.manage(AppState(Arc::new(Mutex::new(core))));

            build_tray(app.handle())?;
            show_main_window(app.handle());

            let handle = app.handle().clone();
            let shared = app.state::<AppState>().0.clone();
            if let Some(net) = auto_network {
                let mut guard = shared.lock().unwrap();
                let _ = start_network(&handle, &mut guard, net);
            } else {
                let guard = shared.lock().unwrap();
                emit_state(&handle, &guard);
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
