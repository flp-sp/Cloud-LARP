# tauri-plugin-vpnservice (Cloud LARP)

Plugin Tauri de VPN para Android usado pelo app mobile do Cloud LARP.

Derivado e adaptado de `tauri-plugin-vpnservice` do projeto [EasyTier](https://github.com/EasyTier/EasyTier) v2.7.2 (LGPL-3.0), com atribuição e sob a mesma licença (`licenses/LGPL-3.0.txt`).

Diferenças em relação ao upstream:

- mantém apenas os comandos necessários ao MVP: `prepare_vpn`, `start_vpn`, `stop_vpn`, `get_vpn_status`;
- remove tile de configurações rápidas e armazenamento de gerenciamento;
- notificação em português ("Cloud LARP" / "VPN ativa") com ação **Desconectar**;
- serviço `TauriVpnService` declarado no manifesto do plugin com `foregroundServiceType="specialUse"` e `BIND_VPN_SERVICE`;
- exclui automaticamente o próprio pacote do app das rotas da VPN.

O plugin é incluído no app via dependência de caminho em `src-mobile-tauri/Cargo.toml`.
