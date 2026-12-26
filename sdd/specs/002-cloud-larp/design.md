# Design — 002 Cloud LARP Client

## Abordagem

Usar **EasyTier** como motor de rede em vez de implementar WireGuard do zero. O EasyTier já implementa identidade de rede por `network_name` + `network_secret`, DHCP de IP virtual, criptografia AES-GCM/WireGuard, NAT traversal (STUN + hole punching UDP/TCP), relay por nós públicos, forward de broadcast/multicast entre peers (necessário para jogos LAN) e suporte a Windows e Linux.

Não há servidor central de contas nem diretório de redes: "criar uma rede" significa gerar um par nome+senha e iniciar o primeiro nó; "entrar" significa iniciar um nó com o mesmo par. Os nós públicos da comunidade apenas fazem matchmaking/relay e não descriptografam o tráfego da rede.

## Componentes

1. **UI (Tauri WebView + TypeScript)** — telas de Conexão, Criar rede, Entrar em rede, redes salvas, detalhes de peers e diagnóstico; bandeja do sistema; estilo Cloud LARP.
2. **Backend Tauri (Rust)** — comandos IPC, geração de TOML,gestão do processo/serviço `easytier-core`, consulta de status via `easytier-cli -o json`, persistência local de redes e gerenciamento de privilégios.
3. **Motor (sidecar `easytier-core` + `easytier-cli`)** — responsável pelo túnel cripto, TUN virtual, DHCP, P2P/relay e broadcast.
4. **Configuração de nós públicos** — três endpoints compartilhados da comunidade, validados por teste de conexão entre dois nós, editáveis na UI ou por `public_nodes.txt` / `CLOUD_LARP_PUBLIC_NODES` (aceita URIs `tcp/udp/quic/ws/wss` e discovery URLs `http/https/txt/srv`).

## Fluxo de conexão

```text
Usuário (criar ou entrar)
  -> nome + senha da rede
  -> backend gera TOML (network_identity, dhcp, peers públicos, rpc_portal)
  -> inicia easytier-core (privilegiado) com --config-file
  -> easytier-cli -o json -p 127.0.0.1:15888 node / peer (poll a cada 3s)
  -> UI mostra IP virtual, peers, latência e status P2P/relay
```

## Considerações de segurança e limitações

- Senha fraca ou nome de rede comum permite colisão em nós públicos; por isso o app gera nome com sufixo aleatório e senha forte por padrão.
- Privilégio para criar o TUN é obtido por `pkexec` no Linux e por `Start-Process -Verb RunAs` (fallback do erro Win32 740) no Windows; o RPC local é limitado a `127.0.0.1,::1` via `--rpc-portal-whitelist`.
- O EasyTier é LGPL-3.0: distribuído como executável separado com aviso de licença e acesso ao código-fonte.
- O tráfego de descoberta passa por nós de terceiros; o conteúdo da rede é criptografado de ponta a ponta entre os nós.
