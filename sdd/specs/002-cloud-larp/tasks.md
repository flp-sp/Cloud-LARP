# Tarefas — 002 Cloud LARP Client

- [x] T1. Estruturar SDD (steering + spec 002) e inicializar repositório git local
- [x] T2. Criar scaffold Tauri 2 + Vite/TypeScript e configurar build do sidecar EasyTier
- [x] T3. Implementar backend de configuração (modelo de rede, convite, armazenamento local restrito)
- [x] T4. Implementar backend de motor (geração TOML, spawn/serviço do core, status via cli JSON)
- [x] T5. Implementar UI estilo Cloud LARP (bandeja, criar/entrar, status, peers, redes salvas, logs)
- [x] T6. Scripts de empacotamento Windows/Linux + avisos LGPL + regras de firewall (documentadas no README)
- [ ] T7. Validar conexão real entre duas máquinas (incluindo Win↔Linux e broadcast de jogos) — validação parcial: dois nós Linux com `--no-tun` trocaram DHCP/peers/rotas P2P e relay via nós públicos; falta executar com privilégio (TUN + ping + broadcast UDP) e testar Windows.
