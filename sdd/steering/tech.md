# Tecnologia

## Stack

- **Cliente desktop**: Tauri 2 (Rust + WebView), sem login e sem backend de contas
- **Frontend**: TypeScript + Vite (HTML/CSS/JS puro, sem framework pesado), tokens de cor do `assets/branding.md`
- **Motor de rede**: EasyTier 2.x (`easytier-core` + `easytier-cli`, LGPL-3.0), distribuído como binário separado (sidecar)
- **Descoberta/relay**: nós públicos compartilhados da comunidade EasyTier (lista configurável)
- **Persistência**: arquivo local de redes com permissão restrita (`0600` no Linux), sem conta nem sincronização em nuvem

## Padrões

- O `easytier-core` roda como processo privilegiado (`pkexec` no Linux / elevação UAC no Windows); o app Tauri conversa com ele via `easytier-cli -o json` no RPC local (`127.0.0.1:15888`, whitelist `127.0.0.1,::1`), evitando pedir `sudo`/UAC a cada conexão
- Configuração de cada rede gerada em TOML pelo app, nunca editada manualmente pelo usuário
- Nome da rede + senha são a única credencial: "criar rede" gera um par forte e "entrar" usa o mesmo par
- Sem telemetria, sem login, sem coleta de dados pessoais
