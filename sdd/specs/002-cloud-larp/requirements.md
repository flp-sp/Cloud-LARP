# Requisitos — 002 Cloud LARP Client

## Histórias

- **US-01**: Como usuário, quero criar uma rede virtual com um clique, recebendo um nome e uma senha fortes para compartilhar, sem precisar de login ou cadastro.
- **US-02**: Como usuário, quero entrar em uma rede existente informando apenas o nome da rede e a senha, do mesmo modo que o Radmin VPN.
- **US-03**: Como usuário, quero que todos os computadores conectados recebam IPs virtuais automáticos e consigam se ver (ping, jogos LAN por broadcast/multicast, compartilhamento de arquivos e acesso remoto).
- **US-04**: Como usuário, quero conectar um Windows e um Linux na mesma rede sem configurar portas ou trocar chaves manualmente.
- **US-05**: Como usuário, quero ver o estado da conexão (desconectado/conectando/conectado/erro), meu IP virtual e a lista de máquinas conectadas com latência e se o link é P2P ou relay.
- **US-06**: Como usuário, quero salvar minhas redes localmente e reconectar com um clique, inclusive iniciando automaticamente com o sistema.
- **US-07**: Como usuário, quero um cliente visual simples no estilo Cloudflare WARP, em verde, com ícone na bandeja.

## Critérios de aceite

- [ ] Não existe tela de login, cadastro, conta ou servidor de autenticação.
- [ ] "Criar rede" gera nome único + senha forte, salva localmente e inicia a conexão; exibe o par para compartilhar.
- [ ] "Entrar em rede" aceita nome + senha (ou código de convite) e conecta à mesma rede criada em outro computador.
- [ ] Dois clientes (Win↔Win, Linux↔Linux, Win↔Linux) com o mesmo nome+senha obtêm IPs virtuais distintos e conseguem trocar tráfego ICMP/TCP/UDP e broadcast UDP.
- [ ] A descoberta funciona entre máquinas atrás de NAT usando os nós públicos da comunidade EasyTier, com fallback para relay quando P2P não é possível.
- [ ] A aplicação exibe IP virtual, estado e peers com latência/tipo de rota, atualizados automaticamente.
- [ ] Redes salvas persistem entre reinícios; a senha fica em arquivo local com permissão restrita.
- [ ] O cliente funciona no Windows e no Linux sem exigir `sudo`/UAC a cada conexão (privilégio resolvido no serviço do motor).
- [ ] O branding segue `assets/branding.md` (fundo preto, verdes `#0D5C34`, `#1B8E4A`, `#8CC63F`).
