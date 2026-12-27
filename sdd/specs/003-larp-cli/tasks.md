# Tarefas — 003 Cloud LARP Server CLI Client

- [x] T1. Emendar `sdd/constitution.md` (exceção Linux-only justificada) e atualizar `sdd/steering/tech.md` e `structure.md` com o workspace, o CLI e o modelo de privilégio/dados.
- [x] T2. Criar workspace Cargo na raiz e extrair `crates/clarp-core` (`config.rs`, `easytier.rs`) com resolução de sidecars estendida (`resolve_binary_with_extra`), início direto destacado (`start_core_direct_with`), `setsid`, PID helpers e `fetch_status_with_cli`; adaptar `src-tauri` para consumir `clarp-core`.
- [x] T3. Implementar armazenamento isolado do CLI (`crates/clarp/src/store.rs`): diretório via env/XDG/HOME, `networks.json`, `state.json` (`active_id`, `started_at`, `no_tun`), `0600`, e encerramento seguro de PID com distinção de `EPERM`.
- [x] T4. Implementar CLI `clap`: `gen`, `sneak`, `index` (`--show-secrets`), `hop` (`--no-tun`, `--wait`), `bail`, `drop`, `status`, `--json` global, entrada via stdin `-` e códigos de saída 0/1/2/3.
- [x] T5. Implementar fluxo daemon do `hop`: validação de root, resolução de binários, TOML via `write_config`, spawn destacado, PID/estado, polling de status com tratamento de morte precoce e timeout.
- [x] T6. Testes: unitários em `clarp-core` (existentes) e `clarp` (timestamp, máscara, estado `0600`) + integração (`crates/clarp/tests/cli.rs`) cobrindo `gen`, `sneak` (senha/link/stdin/duplicidade), `index`, `drop`, `bail`, `status`, erros de `hop` e permissão.
- [x] T7. Validação funcional local com sidecars EasyTier 2.7.2: `gen` → `hop --no-tun` → `status --json` (peers `p2p` via nós públicos) → `bail`; `cargo check -p cloud-larp` do desktop com `clarp-core`.
- [x] T8. Atualizar `package.json` (`check` do workspace), README (uso/instalação do CLI) e `.github/workflows/build.yml` (targets do workspace, job `cli-linux` gerando tarball + `.deb` com sidecars e avisos LGPL, publicação na release).
- [ ] T9. Validação final em Ubuntu Server com duas máquinas e root: `sudo clarp hop` com TUN, ping/ICMP e broadcast UDP entre peers; `--no-tun` em dois nós para DHCP/rotas. *(Pendente de ambiente com root/máquinas; validação local limitada a um nó `--no-tun`.)*
