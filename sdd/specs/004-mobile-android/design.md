# Design — 004 Mobile Android APP

## Abordagem

App Android mínimo em **Tauri 2 Mobile** reutilizando o máximo possível do projeto:

- **UI web** (`HTML/CSS/TS` + Vite, sem framework) adaptada de `ui/`, com layout de tela única para celular (Entrar / Status) e tokens de `assets/branding.md`.
- **Lógica compartilhada** via `crates/clarp-core`: validação de nome/senha, convite `larp://join/...`, geração de TOML do EasyTier e nós públicos efetivos.
- **VPN sem root** com `VpnService` (Kotlin) + **EasyTier embutido** na mesma VM do app, acionado por um crate Rust `cdylib` exposto via **JNI**.
- **Sem sidecars executáveis e sem `pkexec`/root**: o `VpnService` cria a TUN e entrega o `fd` ao motor; o motor usa o RPC local do EasyTier (loopback) apenas para consultar o status.
- **Spike T2 concluído (v2.7.2 upstream)**: o EasyTier 2.7.2 já expõe suporte mobile oficial (`easytier::instance::factory::{attach_mobile_tun_fd, get_mobile_tun_config}`), criando o dispositivo a partir de um `raw_fd` entregue pelo `VpnService`, e o repositório upstream traz o plugin Tauri `tauri-plugin-vpnservice` como referência. A integração usa a crate `easytier` como biblioteca no próprio app Tauri (dispensando crate JNI separada) e um plugin de VPN vendorizado/adaptado em `mobile/plugins/vpnservice` (LGPL-3.0, com atribuição).

```text
┌──────────────────────── App Android (Tauri 2 Mobile) ────────────────────────┐
│ WebView: UI TS/HTML (Entrar, Status)                                          │
│      │ Tauri commands + eventos do plugin vpnservice                          │
│ Backend Rust do app (src-mobile-tauri): clarp-core + crate easytier           │
│      │ JNI (Tauri plugin Android)                                             │
│ Plugin Kotlin (mobile/plugins/vpnservice): VpnService + notificação           │
│      │ fd da TUN (vpn_service_start) → attach_mobile_tun_fd                   │
│ EasyTier embutido (mesma VM) + status via network_info                        │
└───────────────────────────────────────────────────────────────────────────────┘
```

## Componentes

1. **App Tauri mobile** (`src-mobile-tauri/`):
   - Frontend em `ui-mobile/` (HTML/CSS/TS + Vite) com layout de celular (Entrar / Status).
   - Comandos Tauri: `parse_invite`, `get_saved_network`, `connect(name, secret)`, `disconnect`, `get_status`, `get_mobile_tun_config(instanceIds)`, `set_tun_fd(fd, instanceIds)`.
   - Backend Rust usa `easytier` (git tag `v2.7.2`) com `NativeInstanceManager`, `TomlConfigLoader`, `ConfigFileControl`, `network_info`/`collect_network_infos`; o motor é embutido no cdylib do app.
2. **`clarp-core` (reuso)**:
   - `config`: `parse_invite`, `validate_network_fields`, `build_invite`, `effective_public_nodes`, modelo `Network`/`Store` e leitura/gravação em arquivo (`networks.json` no diretório privado do app).
   - `easytier`: `generate_toml` com os nós públicos padrão; no mobile o TOML não referencia sidecars nem RPC externo.
3. **Plugin Kotlin de VPN** (`mobile/plugins/vpnservice`, derivado do `tauri-plugin-vpnservice` do EasyTier 2.7.2, LGPL-3.0):
   - `VpnService` com `Builder`: `addAddress`/rota da sub-rede virtual, MTU (1300), `establish()` retornando `ParcelFileDescriptor`.
   - **Foreground service** com notificação persistente (ação "Desconectar"), `foregroundServiceType="specialUse"` e `POST_NOTIFICATIONS` (Android 13+).
   - Permissões: `INTERNET`, `ACCESS_NETWORK_STATE`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_SPECIAL_USE`, `POST_NOTIFICATIONS`.
   - Comandos: `prepare_vpn`, `start_vpn`, `stop_vpn`, `get_vpn_status`; emite `vpn_service_start` (com `fd`) e `vpn_service_stop`; trata `onRevoke`.
4. **Persistência local**:
   - Um arquivo JSON no diretório privado do app (`networks.json` no formato `Store` do `clarp-core`) com a rede preenchida/salva; diretório sandbox do Android já restringe acesso.
   - Sem sincronização, sem backup em nuvem; segredo nunca vai para log nem para texto da notificação.
6. **Build e distribuição**:
   - Android SDK/NDK (r26+), Rust targets Android e JDK 17 no ambiente local e no CI; `pnpm tauri android build --apk` a partir de `src-mobile-tauri/tauri.conf.json`, `minSdk 26`, `targetSdk` atual, arquitetura `arm64-v8a` (avaliar `armeabi-v7a` depois).
   - Assinatura via keystore nos GitHub Secrets; APK publicado em GitHub Releases e como artefato do workflow. README com instruções de sideload.

## Fluxos

### Entrar e conectar

```text
UI Entrar
  -> cola convite larp://join/<nome>?s=<senha> (ou digita nome+senha)
  -> parse_invite + validação (clarp-core) -> preenche campos
  -> toque em "Conectar" -> invoke connect(name, secret)
  -> salva rede localmente; TOML via clarp-core (nós públicos padrão)
  -> backend inicia instância no NativeInstanceManager e aguarda IP virtual (network_info)
  -> get_mobile_tun_config -> addresses/routes
  -> se necessário: prepare_vpn (diálogo de consentimento Android)
  -> start_vpn (Kotlin: startForegroundService + VpnService.Builder.establish() -> fd)
  -> plugin emite vpn_service_start com fd
  -> UI chama set_tun_fd(fd) -> attach_mobile_tun_fd no motor
  -> UI faz polling de get_status() a cada ~1–2 s
```

### Status

```text
get_status()
  -> estado interno + network_info(instance_id) do EasyTier
  -> enum: disconnected | connecting | connected | error
  -> IP virtual (my_node_info.virtual_ipv4), peers (routes/peer_route_pairs)
     [{ hostname, ip, latência, rota p2p|relay }]
```

### Desconectar

```text
UI "Desconectar" (ou ação na notificação / onRevoke)
  -> set_tun_fd(0) (desanexa fd) + stop_vpn (remove notificação/foreground) + para instância
  -> estado = disconnected; idempotente
```

## Considerações de segurança e limitações

- **Sem root**: `VpnService` é a única forma de criar TUN no Android; o app não pede root nem usa `pkexec`. O usuário precisa aceitar o diálogo de VPN do sistema.
- **Credenciais**: nome+senha ficam apenas no diretório privado do app; não aparecem em logs, notificações ou argumentos de processo. O tráfego continua criptografado ponta a ponta pelo EasyTier (nós públicos só veem metadados).
- **Rota mínima**: a VPN adiciona rota apenas para a sub-rede virtual do EasyTier, reduzindo impacto no tráfego normal do aparelho; DNS do sistema não é alterado.
- **Risco técnico principal (spike T2)**: **validado** no código-fonte do EasyTier 2.7.2 — `attach_mobile_tun_fd`/`get_mobile_tun_config` sob `cfg(mobile)` e plugin `tauri-plugin-vpnservice` upstream. A validação em dispositivo físico (compilação cruzada + execução) permanece nas tarefas T8/T10.
- **Android moderno**: Android 14+ exige tipo de foreground service; Android 13+ exige permissão de notificação para exibir a notificação persistente; `onRevoke` e mudanças de rede (Wi‑Fi ↔ 4G) precisam ser tratados.
- **Limitações do MVP**: uma rede por vez, sem criar rede, sem editar nós públicos, sem deep link/QR Code, sem always-on VPN, sem iOS, sem Play Store.
- **Licença**: EasyTier é LGPL-3.0; o app inclui `THIRD_PARTY_NOTICES.md` e `licenses/LGPL-3.0.txt` (e cumpre obrigações de redistribuição ao embutir o código).
