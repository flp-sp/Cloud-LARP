use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_clarp")
}

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("clarp-it-{tag}-{}-{nanos}-{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_with_stdin(dir: &PathBuf, args: &[&str], stdin: Option<&str>) -> Output {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .env("CLOUD_LARP_CLI_DATA_DIR", dir)
        .env_remove("XDG_DATA_HOME")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd.spawn().unwrap();
    if let Some(input) = stdin {
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn run(dir: &PathBuf, args: &[&str]) -> Output {
    run_with_stdin(dir, args, None)
}

fn stdout_json(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("JSON inválido: {e}\nstdout={text}"))
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "comando falhou (código {:?})\nstdout={}\nstderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn gen_saves_network_and_json_exposes_invite() {
    let dir = temp_dir("gen");
    let out = run(&dir, &["--json", "gen", "-n", "Sala de Teste"]);
    assert_success(&out);
    let v = stdout_json(&out);
    assert_eq!(v["name"], "Sala de Teste");
    let secret = v["secret"].as_str().unwrap();
    assert_eq!(secret.len(), 28);
    assert_eq!(
        v["invite"].as_str().unwrap(),
        format!("larp://join/Sala%20de%20Teste?s={secret}").replace("%20", " ")
    );
    assert!(v["id"].is_string());

    let store_path = dir.join("networks.json");
    assert!(store_path.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&store_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "networks.json deve ter permissão 0600");
    }

    // index mascara a senha por padrão
    let out = run(&dir, &["--json", "index"]);
    assert_success(&out);
    let list = stdout_json(&out);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["name"], "Sala de Teste");
    assert_eq!(list[0]["secret_masked"], "********");
    assert!(list[0].get("secret").is_none());
    assert_eq!(list[0]["active"], false);

    // --show-secrets revela
    let out = run(&dir, &["--json", "index", "--show-secrets"]);
    assert_success(&out);
    let list = stdout_json(&out);
    assert_eq!(list[0]["secret"], secret);
    assert_eq!(list[0]["invite"], v["invite"]);

    // index em texto não mostra a senha
    let out = run(&dir, &["index"]);
    assert_success(&out);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Sala de Teste"));
    assert!(!text.contains(secret));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn gen_rejects_duplicate_custom_name_and_invalid_name() {
    let dir = temp_dir("gen-dup");
    assert_success(&run(&dir, &["gen", "-n", "minha-rede"]));

    let out = run(&dir, &["--json", "gen", "-n", "minha-rede"]);
    assert_eq!(out.status.code(), Some(2));
    let err: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stderr)).unwrap();
    assert!(err["error"].as_str().unwrap().contains("drop"));

    let out = run(&dir, &["gen", "-n", "nome?invalido"]);
    assert_eq!(out.status.code(), Some(2));

    let out = run(&dir, &["--json", "index"]);
    assert_eq!(stdout_json(&out).as_array().unwrap().len(), 1);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn sneak_with_password_and_link_is_idempotent_and_guards_name_conflict() {
    let dir = temp_dir("sneak");
    let out = run(
        &dir,
        &[
            "--json",
            "sneak",
            "-l",
            "larp://join/rede-existente?s=senha123",
        ],
    );
    assert_success(&out);
    let v = stdout_json(&out);
    assert_eq!(v["name"], "rede-existente");
    assert_eq!(v["secret"], "senha123");
    assert_eq!(v["already_saved"], false);

    // mesma dupla nome+senha -> idempotente
    let out = run(
        &dir,
        &["--json", "sneak", "rede-existente", "-p", "senha123"],
    );
    assert_success(&out);
    assert_eq!(stdout_json(&out)["already_saved"], true);

    // mesmo nome com outra senha -> erro e store intacto
    let out = run(
        &dir,
        &["--json", "sneak", "rede-existente", "-p", "outra-senha"],
    );
    assert_eq!(out.status.code(), Some(2));
    let out = run(&dir, &["--json", "index", "--show-secrets"]);
    let list = stdout_json(&out);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["secret"], "senha123");

    // link inválido
    let out = run(&dir, &["sneak", "-l", "larp://join/sem-senha"]);
    assert_eq!(out.status.code(), Some(2));

    // uso inválido
    let out = run(&dir, &["sneak", "nome-sem-senha"]);
    assert_eq!(out.status.code(), Some(2));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn sneak_reads_password_and_link_from_stdin() {
    let dir = temp_dir("stdin");
    let out = run_with_stdin(
        &dir,
        &["--json", "sneak", "rede-stdin", "-p", "-"],
        Some("senha-via-stdin\n"),
    );
    assert_success(&out);
    assert_eq!(stdout_json(&out)["secret"], "senha-via-stdin");

    let out = run_with_stdin(
        &dir,
        &["--json", "sneak", "-l", "-"],
        Some("larp://join/rede-link?s=outra-senha\n"),
    );
    assert_success(&out);
    let v = stdout_json(&out);
    assert_eq!(v["name"], "rede-link");
    assert_eq!(v["secret"], "outra-senha");

    let out = run(&dir, &["--json", "index"]);
    assert_eq!(stdout_json(&out).as_array().unwrap().len(), 2);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn drop_removes_network_and_cleans_config() {
    let dir = temp_dir("drop");
    let out = run(&dir, &["--json", "gen", "-n", "para-remover"]);
    assert_success(&out);
    let id = stdout_json(&out)["id"].as_str().unwrap().to_string();

    // Simula um TOML de instância gerado em conexões anteriores
    let instances = dir.join("instances");
    fs::create_dir_all(&instances).unwrap();
    let config = instances.join(format!("{id}.toml"));
    fs::write(&config, "instance_name = \"cloud-larp\"\n").unwrap();

    let out = run(&dir, &["--json", "drop", "para-remover"]);
    assert_success(&out);
    let v = stdout_json(&out);
    assert_eq!(v["removed"], "para-remover");
    assert_eq!(v["was_active"], false);
    assert!(!config.exists());

    let out = run(&dir, &["index"]);
    assert_success(&out);
    assert!(String::from_utf8_lossy(&out.stdout).contains("Nenhuma rede salva"));

    // remover novamente -> erro operacional (1)
    let out = run(&dir, &["--json", "drop", "para-remover"]);
    assert_eq!(out.status.code(), Some(1));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn bail_and_status_are_ok_when_disconnected() {
    let dir = temp_dir("idle");

    let out = run(&dir, &["--json", "status"]);
    assert_success(&out);
    let v = stdout_json(&out);
    assert_eq!(v["status"], "disconnected");
    assert_eq!(v["active_network"], Value::Null);
    assert_eq!(v["peers"].as_array().unwrap().len(), 0);

    let out = run(&dir, &["--json", "bail"]);
    assert_success(&out);
    let v = stdout_json(&out);
    assert_eq!(v["status"], "disconnected");
    assert_eq!(v["was_connected"], false);

    // idempotente também em texto
    let out = run(&dir, &["bail"]);
    assert_success(&out);
    assert!(String::from_utf8_lossy(&out.stdout).contains("Nenhuma conexão ativa"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn hop_unknown_network_is_operational_error() {
    let dir = temp_dir("hop-missing");
    let out = run(&dir, &["--json", "hop", "nao-existe"]);
    assert_eq!(out.status.code(), Some(1));
    let err: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stderr)).unwrap();
    assert!(err["error"].as_str().unwrap().contains("não encontrada"));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn hop_without_root_requires_privilege() {
    let is_root = Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false);
    if is_root {
        return;
    }
    let dir = temp_dir("hop-priv");
    assert_success(&run(&dir, &["gen", "-n", "rede-root"]));
    let out = run(&dir, &["--json", "hop", "rede-root"]);
    assert_eq!(out.status.code(), Some(3));
    let err: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stderr)).unwrap();
    assert!(err["error"].as_str().unwrap().contains("sudo"));

    let _ = fs::remove_dir_all(dir);
}
