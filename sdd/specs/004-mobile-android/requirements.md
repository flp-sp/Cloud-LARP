# Requisitos — 004 Mobile Android APP

## Histórias

- **US-01**: Como usuário Android, quero entrar em uma rede existente colando um convite `larp://join/<nome>?s=<senha>` (com botão de preencher) ou digitando nome e senha, sem login nem cadastro, no mesmo formato do cliente desktop.
- **US-02**: Como usuário Android, quero conectar e desconectar da rede com um toque, mantendo a VPN ativa em segundo plano com notificação persistente, sem precisar de root.
- **US-03**: Como usuário Android, quero ver o estado da conexão (desconectado/conectando/conectado/erro), meu IP virtual e os peers da rede com latência e tipo de link (P2P ou relay), atualizados automaticamente.

## Decisões de escopo

- **Android-only** (minSdk 26 / Android 8.0+), conforme exceção registrada na constituição; iOS fica fora do escopo desta spec.
- **Distribuição por APK sideload** (GitHub Releases), sem Play Store; por isso não há requisitos de política de VPN do Google Play nesta versão.
- **Escopo mínimo do MVP**: apenas **entrar** em rede existente, conectar/desconectar e ver status. Ficam fora do MVP: criar rede, múltiplas redes salvas, apagar/editar redes, editar nós públicos, deep link do sistema, QR Code, widget, always-on VPN e modo túnel total.
- **Sem root**: a VPN é implementada com `VpnService` + EasyTier embutido no processo do app (via JNI), usando o `fd` da TUN criado pelo `VpnService`.
- **Rota da VPN**: apenas a sub-rede virtual do EasyTier (ex.: `10.126.0.0/16`), sem capturar todo o tráfego do aparelho.
- **Nós públicos**: mesma lista padrão da comunidade usada pelo desktop/CLI, via `clarp-core`, sem edição na UI.
- **Stack**: Tauri 2 Mobile (Rust + WebView Android), reaproveitando a UI web sem framework e a biblioteca `clarp-core`.

## Critérios de aceite

- [ ] Não existe login, cadastro, conta, servidor de autenticação nem telemetria; a senha da rede (nome + senha) é a única credencial e fica apenas no armazenamento privado do app.
- [ ] O app instala e abre em Android 8+ (APK `arm64-v8a` assinado, publicado como artefato/release), com a identidade visual do Cloud LARP (`assets/branding.md`: fundo preto, verdes `#0D5C34`, `#1B8E4A`, `#8CC63F`).
- [ ] "Entrar em rede" aceita convite `larp://join/<nome>?s=<senha>` (validação e parsing via `clarp-core::parse_invite`, com botão "Preencher") ou nome + senha manual, rejeitando entradas inválidas com mensagem clara sem travar o app.
- [ ] Ao conectar pela primeira vez, o sistema pede consentimento de VPN (`VpnService.prepare`); ao negar, o app permanece desconectado e informa o usuário.
- [ ] Ao conectar, a VPN sobe sem root, cria a interface TUN virtual via `VpnService`, conecta usando os nós públicos padrão e mantém um serviço em primeiro plano com notificação persistente (com ação de desconectar).
- [ ] A interface virtual recebe IP virtual atribuído pelo EasyTier e só roteia a sub-rede virtual; o restante do tráfego do aparelho não é capturado.
- [ ] Desconectar encerra o motor, remove a notificação, fecha o `fd` da TUN e libera a VPN; o fluxo é idempotente e o app pode reconectar em seguida.
- [ ] A tela de status mostra estado (desconectado/conectando/conectado/erro), IP virtual e lista de peers com latência e tipo de rota (P2P/relay), atualizada periodicamente enquanto conectado.
- [ ] A rede conectada (nome + senha) é persistida localmente entre reinícios do app; ao reabrir, o usuário vê a última rede preenchida e pode reconectar com um toque (sem conectar automaticamente).
- [ ] O app não grava a senha em logs/notificações; ao ir para segundo plano com a VPN ativa, a conexão continua funcionando.
- [ ] Build reproduzível no CI (GitHub Actions) gera o APK assinado (segredos de assinatura via secrets) e o publica como artefato/release; README documenta instalação sideload.
