# Tecnologia

## Stack

- **Cliente desktop**: Tauri 2 (Rust + WebView), sem login e sem backend de contas
- **Frontend**: TypeScript + Vite (HTML/CSS/JS puro, sem framework pesado), tokens de cor do `assets/branding.md`
- **CLI headless**: `clarp` (Rust + clap, Linux/Ubuntu Server), compartilhando a lógica de rede com o desktop via a biblioteca `clarp-core` em um workspace Cargo na raiz
- **Motor de rede**: EasyTier 2.x (`easytier-core` + `easytier-cli`, LGPL-3.0), distribuído como binário separado (sidecar)
- **Descoberta/relay**: nós públicos compartilhados da comunidade EasyTier (lista configurável)
- **App mobile (spec 004)**: Tauri 2 Mobile (Android 8+, minSdk 26), UI web TS/HTML reaproveitada, `VpnService` em Kotlin (`mobile/plugins/vpnservice`) com EasyTier embutido como biblioteca Rust (`src-mobile-tauri`, via `attach_mobile_tun_fd`), sem root e sem sidecars; APK sideload via GitHub Releases
- **Persistência**: arquivo local de redes com permissão restrita (`0600` no Linux), sem conta nem sincronização em nuvem; o CLI usa diretório isolado (`$XDG_DATA_HOME/cloud-larp-cli` ou `~/.local/share/cloud-larp-cli`)

## Padrões

- O `easytier-core` roda como processo privilegiado (`pkexec` no Linux / elevação UAC no Windows no desktop; `sudo`/root no CLI Linux); o app Tauri conversa com ele via `easytier-cli -o json` no RPC local (`127.0.0.1:15888`, whitelist `127.0.0.1,::1`), evitando pedir `sudo`/UAC a cada conexão
- No CLI, o `easytier-core` é iniciado como processo destacado (nova sessão via `setsid`) e o comando `clarp` termina em seguida; o PID é salvo em `easytier.pid`
- Configuração de cada rede gerada em TOML pelo app/CLI, nunca editada manualmente pelo usuário
- Nome da rede + senha são a única credencial: "criar rede" gera um par forte e "entrar" usa o mesmo par
- Sem telemetria, sem login, sem coleta de dados pessoais
- Workspace Cargo na raiz: `crates/clarp-core` (biblioteca compartilhada), `crates/clarp` (binário CLI) e `src-tauri` (app desktop)
