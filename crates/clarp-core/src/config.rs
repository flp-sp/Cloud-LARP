use rand::distr::Alphanumeric;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Network {
    pub id: String,
    pub name: String,
    pub secret: String,
    pub created_at: u64,
    #[serde(default)]
    pub auto_connect: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Store {
    #[serde(default)]
    pub networks: Vec<Network>,
    #[serde(default)]
    pub active_id: Option<String>,
    #[serde(default)]
    pub public_nodes: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InviteData {
    pub name: String,
    pub secret: String,
}

fn random_string(len: usize) -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

pub fn generate_network() -> Network {
    let id = new_id();
    let name = format!("larp-{}", random_string(6).to_lowercase());
    let secret = random_string(28);
    Network {
        id,
        name,
        secret,
        created_at: now_secs(),
        auto_connect: false,
    }
}

/// Gera um identificador aleatório único no formato semelhante a UUID v4.
pub fn new_id() -> String {
    uuid_v4_like()
}

fn uuid_v4_like() -> String {
    format!(
        "{}-{}-{}-{}-{}",
        &random_string(8).to_lowercase(),
        &random_string(4).to_lowercase(),
        &random_string(4).to_lowercase(),
        &random_string(4).to_lowercase(),
        &random_string(12).to_lowercase()
    )
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn build_invite(network: &Network) -> String {
    // Formato curto e copiável: larp://name/<nome>/<senha>
    format!("larp://join/{}?s={}", network.name, network.secret)
}

pub fn parse_invite(input: &str) -> Result<InviteData, String> {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix("larp://join/") {
        let (name, secret) = rest
            .split_once("?s=")
            .ok_or_else(|| "Convite inválido: falta a senha.".to_string())?;
        let name = name.trim();
        let secret = secret.trim();
        if name.is_empty() || secret.is_empty() {
            return Err("Convite inválido: nome ou senha vazios.".to_string());
        }
        return Ok(InviteData {
            name: name.to_string(),
            secret: secret.to_string(),
        });
    }

    // Aceita também "nome:senha" ou duas linhas (nome na primeira, senha na segunda)
    let (name, secret) = if let Some((a, b)) = trimmed.split_once(':') {
        (a.trim(), b.trim())
    } else {
        let mut lines = trimmed.lines().map(str::trim).filter(|l| !l.is_empty());
        match (lines.next(), lines.next()) {
            (Some(a), Some(b)) => (a, b),
            _ => {
                return Err(
                    "Use um código larp://... ou informe nome e senha separados por ':'"
                        .to_string(),
                )
            }
        }
    };

    if name.is_empty() || secret.is_empty() {
        return Err("Nome da rede e senha são obrigatórios.".to_string());
    }
    Ok(InviteData {
        name: name.to_string(),
        secret: secret.to_string(),
    })
}

/// Valida e normaliza um nome de rede informado pelo usuário.
pub fn validate_network_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Informe o nome da rede.".to_string());
    }
    if name.len() > 64 {
        return Err("Nome da rede muito longo (máximo de 64 caracteres).".to_string());
    }
    // Aspas e quebras de linha quebram o TOML; '?' quebra o formato do convite larp://join/...?s=...
    if name.contains(['\n', '\r', '"', '?']) {
        return Err("O nome da rede não pode conter quebras de linha, aspas ou '?'.".to_string());
    }
    Ok(name.to_string())
}

pub fn validate_network_fields(name: &str, secret: &str) -> Result<(), String> {
    validate_network_name(name)?;
    if secret.trim().is_empty() {
        return Err("Informe a senha da rede.".to_string());
    }
    if secret.len() > 128 {
        return Err("Senha muito longa.".to_string());
    }
    if secret.contains(['\n', '\r', '"']) {
        return Err("A senha não pode conter quebras de linha ou aspas.".to_string());
    }
    Ok(())
}

/// Lista padrão de nós públicos da comunidade EasyTier.
/// Pode ser sobrescrita pelo arquivo `public_nodes.txt` no diretório de dados
/// do app ou pela variável de ambiente CLOUD_LARP_PUBLIC_NODES (um URI por linha).
/// Também aceita discovery URLs (https://..., txt://..., srv://...).
pub fn default_public_nodes() -> Vec<String> {
    [
        "tcp://150.158.142.253:11010",
        "tcp://8.210.149.248:11010",
        "tcp://96.9.229.212:11010",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

pub fn load_store(path: &Path) -> Store {
    match fs::read_to_string(path) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
        Err(_) => Store::default(),
    }
}

pub fn save_store(path: &Path, store: &Store) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar pasta de dados: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(store).map_err(|e| format!("Falha ao serializar: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Falha ao salvar configuração: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("Falha ao finalizar configuração: {e}"))?;
    restrict_permissions(path);
    Ok(())
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

pub fn effective_public_nodes(app_data_dir: &Path, store: &Store) -> Vec<String> {
    if let Ok(env_nodes) = std::env::var("CLOUD_LARP_PUBLIC_NODES") {
        let nodes = split_nodes(&env_nodes);
        if !nodes.is_empty() {
            return nodes;
        }
    }
    let file = app_data_dir.join("public_nodes.txt");
    if let Ok(content) = fs::read_to_string(&file) {
        let nodes = split_nodes(&content);
        if !nodes.is_empty() {
            return nodes;
        }
    }
    store
        .public_nodes
        .clone()
        .unwrap_or_else(default_public_nodes)
}

fn split_nodes(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|line| is_valid_node_uri(line))
        .map(str::to_string)
        .collect()
}

pub fn is_valid_node_uri(uri: &str) -> bool {
    [
        "tcp://", "udp://", "quic://", "ws://", "wss://", "http://", "https://", "txt://", "srv://",
    ]
    .iter()
    .any(|scheme| uri.starts_with(scheme))
}

pub fn store_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("networks.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_unique_networks() {
        let a = generate_network();
        let b = generate_network();
        assert_ne!(a.name, b.name);
        assert_ne!(a.secret, b.secret);
        assert_eq!(a.secret.len(), 28);
    }

    #[test]
    fn roundtrip_invite() {
        let net = generate_network();
        let code = build_invite(&net);
        let parsed = parse_invite(&code).unwrap();
        assert_eq!(parsed.name, net.name);
        assert_eq!(parsed.secret, net.secret);
    }

    #[test]
    fn parses_name_colon_secret() {
        let parsed = parse_invite("minha-reda:senha123").unwrap();
        assert_eq!(parsed.name, "minha-reda");
        assert_eq!(parsed.secret, "senha123");
    }

    #[test]
    fn validates_custom_network_name() {
        assert_eq!(
            validate_network_name("  Sala do Sabado  ").unwrap(),
            "Sala do Sabado"
        );
        assert!(validate_network_name("   ").is_err());
        assert!(validate_network_name("a".repeat(65).as_str()).is_err());
        assert!(validate_network_name("rede?com?s=1").is_err());
        assert!(validate_network_name("rede\"com\"aspas").is_err());
        assert!(validate_network_name("com\nquebra").is_err());
    }
}
