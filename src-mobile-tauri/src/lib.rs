use std::path::PathBuf;
use std::sync::Arc;

use clarp_core::config::{
    effective_public_nodes, load_store, new_id, now_secs, parse_invite, save_store,
    validate_network_fields, InviteData, Network,
};
use clarp_core::easytier::generate_toml;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tokio::sync::Mutex;

#[cfg(target_os = "android")]
use easytier::common::config::{ConfigLoader as _, TomlConfigLoader};
#[cfg(target_os = "android")]
use easytier::instance::factory::{
    attach_mobile_tun_fd, get_mobile_tun_config as native_mobile_tun_config,
    native_instance_manager, MobileTunConfig, NativeInstanceManager,
};
#[cfg(target_os = "android")]
use easytier::utils::string::cost_to_str;
#[cfg(target_os = "android")]
use easytier_core::instance::manager::ConfigFileControl;
#[cfg(target_os = "android")]
use tauri_plugin_vpnservice::VpnserviceExt;

const ANDROID_IDENTIFIER: &str = "com.cloudlarp.mobile";

struct Active {
    instance_id: uuid::Uuid,
}

struct AppState {
    data_dir: PathBuf,
    active: Mutex<Option<Active>>,
    #[cfg(target_os = "android")]
    manager: Arc<NativeInstanceManager>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SavedNetwork {
    name: String,
    secret: String,
    invite: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusPeer {
    hostname: String,
    ipv4: String,
    cost: String,
    lat_ms: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusResponse {
    state: String,
    ipv4: String,
    hostname: String,
    peers: Vec<StatusPeer>,
    error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct TunConfigDto {
    instance_ids: Vec<String>,
    addresses: Vec<String>,
    routes: Vec<String>,
    dns: Option<String>,
    rejected: Vec<String>,
}

#[cfg(target_os = "android")]
fn to_dto(config: MobileTunConfig) -> TunConfigDto {
    TunConfigDto {
        instance_ids: config.instance_ids.iter().map(|id| id.to_string()).collect(),
        addresses: config.addresses,
        routes: config.routes,
        dns: config.dns,
        rejected: config
            .rejected
            .into_iter()
            .map(|item| format!("{}: {}", item.instance_id, item.error))
            .collect(),
    }
}

fn store_path(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("networks.json")
}

fn read_saved(data_dir: &std::path::Path) -> Option<SavedNetwork> {
    let store = load_store(&store_path(data_dir));
    let network = store
        .active_id
        .as_ref()
        .and_then(|id| store.networks.iter().find(|n| &n.id == id))
        .or_else(|| store.networks.first())?;
    Some(SavedNetwork {
        name: network.name.clone(),
        secret: network.secret.clone(),
        invite: clarp_core::config::build_invite(network),
    })
}

#[tauri::command]
fn parse_invite_command(input: String) -> Result<InviteData, String> {
    parse_invite(&input)
}

#[tauri::command]
fn get_saved_network(state: State<'_, AppState>) -> Option<SavedNetwork> {
    read_saved(&state.data_dir)
}

#[cfg(target_os = "android")]
async fn stop_active(state: &AppState, app: Option<&AppHandle>) {
    let active = state.active.lock().await.take();
    if let Some(active) = active {
        let _ = attach_mobile_tun_fd(&state.manager, 0, Some(&[active.instance_id])).await;
        let _ = state
            .manager
            .delete_network_instances(vec![active.instance_id])
            .await;
    }
    if let Some(app) = app {
        let _ = app.vpnservice().stop_vpn(tauri_plugin_vpnservice::VoidRequest {});
    }
}

#[cfg(target_os = "android")]
#[tauri::command]
async fn connect(
    state: State<'_, AppState>,
    name: String,
    secret: String,
) -> Result<String, String> {
    validate_network_fields(&name, &secret)?;
    let name = name.trim().to_string();
    let secret = secret.trim().to_string();

    stop_active(&state, None).await;

    let path = store_path(&state.data_dir);
    let mut store = load_store(&path);
    let network = match store
        .networks
        .iter()
        .find(|n| n.name == name && n.secret == secret)
    {
        Some(existing) => existing.clone(),
        None => Network {
            id: new_id(),
            name: name.clone(),
            secret: secret.clone(),
            created_at: now_secs(),
            auto_connect: false,
        },
    };
    store.networks = vec![network.clone()];
    store.active_id = Some(network.id.clone());
    let nodes = effective_public_nodes(&state.data_dir, &store);
    save_store(&path, &store)?;

    let toml = generate_toml(&network, &nodes);
    let config = TomlConfigLoader::new_from_str(&toml).map_err(|e| e.to_string())?;
    let instance_id = state
        .manager
        .run_network_instance(config, ConfigFileControl::STATIC_CONFIG)
        .map_err(|e| e.to_string())?;
    *state.active.lock().await = Some(Active { instance_id });
    Ok(instance_id.to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
async fn connect(_state: State<'_, AppState>, _name: String, _secret: String) -> Result<String, String> {
    Err("O app mobile só funciona no Android.".to_string())
}

#[cfg(target_os = "android")]
#[tauri::command]
async fn disconnect(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    stop_active(&state, Some(&app)).await;
    Ok(())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
async fn disconnect(_app: AppHandle, _state: State<'_, AppState>) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "android")]
#[tauri::command]
async fn get_mobile_tun_config(
    state: State<'_, AppState>,
    instance_ids: Vec<String>,
) -> Result<TunConfigDto, String> {
    let ids = instance_ids
        .iter()
        .map(|id| id.parse::<uuid::Uuid>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("ID de instância inválido: {e}"))?;
    let config = native_mobile_tun_config(state.manager.as_ref(), &ids).await;
    Ok(to_dto(config))
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
async fn get_mobile_tun_config(
    _state: State<'_, AppState>,
    _instance_ids: Vec<String>,
) -> Result<TunConfigDto, String> {
    Err("O app mobile só funciona no Android.".to_string())
}

#[cfg(target_os = "android")]
#[tauri::command]
async fn set_tun_fd(
    state: State<'_, AppState>,
    fd: i32,
    instance_ids: Option<Vec<String>>,
) -> Result<TunConfigDto, String> {
    let ids = instance_ids
        .map(|list| {
            list.iter()
                .map(|id| id.parse::<uuid::Uuid>())
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()
        .map_err(|e| format!("ID de instância inválido: {e}"))?;
    let config = attach_mobile_tun_fd(state.manager.as_ref(), fd, ids.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    Ok(to_dto(config))
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
async fn set_tun_fd(
    _state: State<'_, AppState>,
    _fd: i32,
    _instance_ids: Option<Vec<String>>,
) -> Result<TunConfigDto, String> {
    Err("O app mobile só funciona no Android.".to_string())
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> Result<StatusResponse, String> {
    #[cfg(target_os = "android")]
    {
        let active_id = state.active.lock().await.as_ref().map(|a| a.instance_id);
        let Some(instance_id) = active_id else {
            return Ok(StatusResponse {
                state: "disconnected".to_string(),
                ..Default::default()
            });
        };
        let Some(instance) = state.manager.instance(instance_id) else {
            return Ok(StatusResponse {
                state: "disconnected".to_string(),
                ..Default::default()
            });
        };
        let Some(info) = state.manager.network_info(instance_id).await else {
            return Ok(StatusResponse {
                state: "connecting".to_string(),
                ..Default::default()
            });
        };
        let mut status = StatusResponse {
            state: "connecting".to_string(),
            error: info.error_msg.clone().filter(|e| !e.trim().is_empty()),
            ..Default::default()
        };
        if let Some(node) = info.my_node_info.as_ref() {
            status.hostname = node.hostname.clone();
            if let Some(ip) = node.virtual_ipv4.as_ref() {
                status.ipv4 = ip.to_string();
            }
        }
        for pair in info.peer_route_pairs.iter() {
            let Some(route) = pair.route.as_ref() else {
                continue;
            };
            if route.cost == 0 && route.hostname.is_empty() && route.ipv4_addr.is_none() {
                continue;
            }
            if let (Some(local), Some(node)) =
                (info.my_node_info.as_ref(), pair.peer.as_ref())
            {
                if route.peer_id == node.peer_id && route.peer_id == local.peer_id {
                    continue;
                }
            }
            let cost = cost_to_str(route.cost);
            if cost == "p2p" && route.hostname.is_empty() && route.ipv4_addr.is_none() {
                continue;
            }
            status.peers.push(StatusPeer {
                hostname: route.hostname.clone(),
                ipv4: route
                    .ipv4_addr
                    .as_ref()
                    .map(|addr| addr.to_string())
                    .unwrap_or_default(),
                cost,
                lat_ms: (route.path_latency > 0).then_some(route.path_latency),
            });
        }
        if status.error.is_some() {
            status.state = "error".to_string();
        } else if !status.ipv4.is_empty() {
            status.state = "connected".to_string();
        }
        let _ = instance;
        Ok(status)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = state;
        Ok(StatusResponse {
            state: "disconnected".to_string(),
            ..Default::default()
        })
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_vpnservice::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            std::fs::create_dir_all(&data_dir).ok();
            app.manage(AppState {
                data_dir,
                active: Mutex::new(None),
                #[cfg(target_os = "android")]
                manager: Arc::new(native_instance_manager()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            parse_invite_command,
            get_saved_network,
            connect,
            disconnect,
            get_status,
            get_mobile_tun_config,
            set_tun_fd,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Cloud LARP mobile");
}

#[allow(dead_code)]
fn _assert_android_identifier() -> &'static str {
    ANDROID_IDENTIFIER
}
