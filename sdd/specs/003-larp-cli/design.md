# Design — 003 Cloud LARP Server CLI Client

## Abordagem

Reaproveitar toda a lógica de rede/configuração do cliente desktop em um binário Rust headless (`clarp`) para servidores Linux, usando o mesmo motor EasyTier 2.x (`easytier-core` + `easytier-cli`) como sidecars. A extração é feita em um **workspace Cargo na raiz** com três membros:

- `crates/clarp-core` — biblioteca compartilhada (`config.rs`, `easytier.rs`) sem dependências de Tauri/WebView.
- `crates/clarp` — binário CLI (`clap`), armazenamento isolado, estado e comandos.
- `src-tauri` — app desktop, agora dependendo de `clarp-core`.

## Componentes

1. **`clarp-core::config`** — `Network`, `Store`, geração de nome/senha/ID (`generate_network`, `new_id`), convite `larp://join/<nome>?s=<senha>` (`build_invite`, `parse_invite`), validações, nós públicos (`effective_public_nodes`) e persistência `0600`.
2. **`clarp-core::easytier`** — geração de TOML (`generate_toml`, `write_config`), resolução de sidecars (`resolve_binary_with_extra`), início direto destacado (`start_core_direct_with`), início do desktop com `pkexec`/UAC (`start_core`), encerramento (`stop_core`), PID (`read_pid`, `pid_is_alive`), logs (`read_log_tail`) e consulta JSON (`fetch_status_with_cli`).
3. **`clarp` CLI** — subcomandos `gen`, `sneak`, `index`, `hop`, `bail`, `drop`, `status`, `--json` global, `--show-secrets`, `--no-tun`, `--wait`.
4. **Armazenamento isolado** (`store.rs`) — `$CLOUD_LARP_CLI_DATA_DIR` > `$XDG_DATA_HOME/cloud-larp-cli` > `~/.local/share/cloud-larp-cli`, contendo:
   - `networks.json` (`Store` reutilizado, `0600`)
   - `state.json` (`{ active_id, started_at, no_tun }`, `0600`)
   - `easytier.pid`, `easytier.log`, `instances/<id>.toml` (`0600`)
5. **Sidecars** — `easytier-core`/`easytier-cli` procurados em `<data_dir>/bin`, `CLOUD_LARP_ET_BIN_DIR`, diretório do executável, `src-tauri/binaries` (dev) e `PATH`.

## Fluxos

### `gen` / `sneak` (apenas salvam)

```text
clarp gen [-n nome]            -> valida nome único -> salva networks.json -> imprime nome/senha/convite
clarp sneak nome -p senha      -> valida campos -> nome único -> salva networks.json
clarp sneak -l larp://join/... -> parse_invite -> valida campos -> nome único -> salva
```

`-p -` e `-l -` leem da stdin (trim). Mesmo nome + mesma senha é idempotente; mesmo nome + senha diferente é erro de uso (exit 2) sem tocar no arquivo.

### `hop` (conexão)

```text
clarp hop <nome> [--no-tun] [--wait 10]
  -> busca rede salva (senão exit 1)
  -> exige geteuid()==0, salvo --no-tun (senão exit 3 com dica de sudo)
  -> resolve easytier-core/easytier-cli
  -> encerra motor anterior (SIGTERM/SIGKILL no grupo/PID) e limpa estado/PID
  -> gera instances/<id>.toml com nós públicos efetivos
  -> spawn direto destacado: setsid(), stdio -> easytier.log, --config-file,
     --rpc-portal 127.0.0.1:15888, --rpc-portal-whitelist 127.0.0.1,::1
  -> grava easytier.pid e state.json (active_id, started_at, no_tun)
  -> polling de easytier-cli -o json node/peer a cada 250 ms até --wait segundos
     - TUN normal: sucesso quando ipv4 virtual não vazio
     - --no-tun: sucesso quando o RPC responde (sem interface não há IP virtual)
     - processo morto: limpa estado/PID e mostra últimas linhas do log
     - timeout: mantém o motor ativo e orienta status/log/bail
```

### `bail` / `drop`

`bail` encerra o PID vivo (SIGTERM, espera 2 s, SIGKILL), remove `easytier.pid` e zera `state.json`; sem conexão, apenas reporta e sai com 0. `drop` usa o mesmo encerramento quando a rede removida é a ativa, remove o TOML e regrava `networks.json`.

### `status` / `index`

`status` combina `state.json`, PID vivo e `easytier-cli -o json node/peer` para classificar `disconnected`, `stopped`, `connecting`, `connected` ou `error`. `index` lista `networks.json` com senha mascarada e coluna `ATIVA` (estado + PID vivo). `--json` emite um objeto/array único em stdout; erros em `--json` vão para stderr como `{"error": ..., "code": ...}`.

## Considerações de segurança e limitações

- **Credenciais**: a senha vai apenas para `networks.json`/TOML (`0600`) e para a saída de `gen` (ou `--show-secrets`/`--json`); não é gravada em log nem aparece nos argumentos do `easytier-core` (que recebe só `--config-file`). `sneak -p -`/`-l -` evita histórico do shell.
- **Privilégio**: no CLI não há `pkexec`/polkit; `hop` exige root/sudo, verificando `geteuid()`. `--no-tun` é explicitamente restrito a testes e fica registrado em `state.json`.
- **Daemon**: o motor roda em nova sessão (`setsid`), com stdin fechado e stdout/stderr no log; sobrevive ao fim do `clarp`. O PID é validado com `kill(pid, 0)` e PIDs obsoletos são limpos.
- **RPC**: restrito a loopback com whitelist `127.0.0.1,::1`, compartilhando a porta 15888 — só pode existir um motor ativo por máquina.
- **Isolamento**: o CLI não lê nem escreve o diretório do app desktop, evitando corrida entre os dois processos.
- **Plataforma**: Linux-only (Ubuntu Server x86_64/arm64); o desktop continua multiplataforma.
- **Licença**: EasyTier é LGPL-3.0 e permanece binário separado; pacotes do CLI incluem `THIRD_PARTY_NOTICES.md` e `licenses/LGPL-3.0.txt`.
- **Limitações conhecidas**: convite não faz URL-encoding (nome não pode conter `?`, aspas ou quebras de linha); não há serviço systemd nativo; o IP virtual só existe com TUN (root), portanto `--no-tun` valida descoberta/peers/RPC, não DHCP/tráfego.
