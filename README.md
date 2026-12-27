<p align="center">
  <img src="assets/logo.png" alt="Cloud LARP" width="480">
</p>

<h1 align="center">Cloud LARP</h1>

<p align="center">
  Rede privada entre computadores para <strong>jogos LAN, compartilhamento de arquivos e acesso remoto</strong>,
  no estilo Radmin VPN — <strong>sem login, sem cadastro e sem servidor de contas</strong>.
</p>

O cliente gera (ou recebe) apenas um par **nome da rede + senha**. Quem usa o mesmo par entra na mesma rede virtual, recebe um IP automático e passa a ver os outros computadores, com tráfego criptografado de ponta a ponta.

- **Motor**: [EasyTier 2.x](https://github.com/EasyTier/EasyTier) (LGPL-3.0) — já inclui DHCP, criptografia, NAT traversal (STUN/hole punching), relay e broadcast/multicast entre peers (essencial para jogos LAN).
- **Cliente**: Tauri 2 (Rust + TypeScript), janela compacta e ícone na bandeja, paleta verde definida em `assets/branding.md`.
- **Plataformas**: Windows e Linux (x86_64 / arm64).

## Como usar

1. Abra o Cloud LARP e clique em **Criar rede**: o app gera um nome único e uma senha forte e já conecta.
2. Clique em **Copiar convite** (`larp://join/<nome>?s=<senha>`) e envie ao outro computador.
3. No outro computador, cole o convite em **Entrar em uma rede**, clique em **Preencher** e depois em **Salvar e conectar** (ou digite nome e senha manualmente).
4. Na aba **Status**, veja seu IP virtual, os dispositivos conectados, latência e se o link é P2P ou relay.

Jogos e compartilhamento de arquivos funcionam pelo IP virtual (ex.: `\\10.126.126.x\Compartilhamento` no Windows, `smb://10.126.126.x` no Linux). O tráfego de broadcast/multicast é encaminhado pelo EasyTier entre os peers da mesma rede.

> Na primeira conexão, o sistema solicita permissão de administrador (`pkexec` no Linux, UAC no Windows) para criar o adaptador virtual TUN. Isso acontece no processo do motor, não a cada conexão.

## Nós públicos (descoberta e relay)

O EasyTier não tem um servidor central de contas: para duas máquinas atrás de NAT se encontrarem, elas precisam de pelo menos um **nó compartilhado** para fazer matchmaking e, se necessário, relay. O Cloud LARP já vem com três nós públicos da comunidade configurados por padrão e testados:

```
tcp://150.158.142.253:11010
tcp://8.210.149.248:11010
tcp://96.9.229.212:11010
```

Você pode trocar ou adicionar nós na aba **Status** (um URI por linha), ou sobrescrever pela variável de ambiente `CLOUD_LARP_PUBLIC_NODES` / pelo arquivo `public_nodes.txt` na pasta de dados do app (`~/.local/share/cloud-larp` no Linux).

O conteúdo da sua rede é criptografado de ponta a ponta: os nós compartilhados apenas encaminham pacotes e não têm a senha da rede. Ainda assim, eles podem observar metadados (nome da rede, IPs e horários). Se preferir, rode seu próprio nó compartilhado em qualquer VPS com:

```sh
easytier-core          # sem parâmetros; não exige root
```

e adicione `tcp://<ip-da-vps>:11010` nos nós públicos do cliente. Libere a porta `11010` (TCP/UDP) no firewall.

## CLI para servidores Linux (`clarp`)

Além do cliente desktop, o projeto tem um cliente headless (`clarp`) para servidores Linux (testado em Ubuntu Server), sem interface gráfica, usando o mesmo motor EasyTier e o mesmo formato de rede/convite. O CLI usa um diretório de dados isolado do app desktop (`$XDG_DATA_HOME/cloud-larp-cli` ou `~/.local/share/cloud-larp-cli`; pode ser sobrescrito por `CLOUD_LARP_CLI_DATA_DIR`) e não exige login. Quando executado com `sudo`, o CLI usa o diretório do usuário que invocou o `sudo` (não `/root`), mantendo redes e estado compartilhados entre os comandos com e sem privilégio.

```sh
# 1. Gerar uma rede (nome + senha) e salvar localmente (não conecta)
clarp gen
clarp gen -n minha-sala

# 2. Salvar uma rede existente (também não conecta)
clarp sneak minha-sala -p <senha>
clarp sneak -l 'larp://join/minha-sala?s=<senha>'
echo '<senha>' | clarp sneak minha-sala -p -     # lê da entrada padrão

# 3. Listar redes salvas (senha mascarada por padrão)
clarp index
clarp index --show-secrets

# 4. Conectar (exige root/sudo no Ubuntu Server para criar a interface TUN)
sudo clarp hop minha-sala
sudo clarp hop minha-sala --wait 60             # se o TUN/DHCP demorar mais que 30s (padrão)
clarp hop minha-sala --no-tun --wait 10          # apenas testes, sem root/TUN

# 5. Consultar estado, IP virtual e peers
clarp status
clarp status --json

# 6. Desconectar / remover rede salva
clarp bail
clarp drop minha-sala
```

- Todos os comandos aceitam `--json` (saída de dados em stdout; erros em JSON no stderr).
- Códigos de saída: `0` sucesso, `1` erro operacional, `2` uso/validação, `3` privilégio insuficiente.
- `hop` inicia o `easytier-core` como daemon destacado (sobrevive ao fim do comando); o PID fica em `easytier.pid` e o log em `easytier.log` dentro do diretório de dados do CLI.
- Os binários `easytier-core` e `easytier-cli` são procurados no diretório do `clarp`, em `<data_dir>/bin`, em `CLOUD_LARP_ET_BIN_DIR`, nos sidecars de desenvolvimento (`src-tauri/binaries`) e no `PATH`.
- Nós públicos seguem a mesma configuração do desktop: `CLOUD_LARP_PUBLIC_NODES`, arquivo `public_nodes.txt` no diretório de dados do CLI ou a lista padrão.
- O pacote gerado no CI (`clarp-linux-<arch>.tar.gz` e `.deb`) inclui o `clarp` e os dois binários do EasyTier.

## App Android (`src-mobile-tauri`)

Cliente mobile mínimo (Android 8+, spec 004) para **entrar em uma rede existente** por convite `larp://join/...` ou nome + senha, conectar/desconectar e ver o status (IP virtual e peers). Usa Tauri 2 Mobile, `VpnService` sem root e o EasyTier 2.7.2 embutido como biblioteca Rust; a distribuição é por **APK sideload** (GitHub Releases), sem Play Store.

A validação em dispositivo Android real ainda está pendente; para compilar localmente são necessários JDK 17, Android SDK (platform 35+), NDK r27, `protoc` (prost-build) e o alvo Rust `aarch64-linux-android`:

```sh
rustup target add aarch64-linux-android
export ANDROID_HOME=$HOME/Android
export NDK_HOME=$ANDROID_HOME/ndk/27.3.13750724
export PROTOC=/caminho/para/protoc
pnpm install
pnpm tauri:android:init
pnpm tauri:android
```

O APK release fica em `src-mobile-tauri/gen/android/app/build/outputs/apk/release/`. Para assinar com um keystore próprio, defina `ANDROID_KEYSTORE_PATH`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` e `ANDROID_KEY_ALIAS_PASSWORD`; sem essas variáveis o build usa um keystore de debug em `~/.android/cloud-larp-debug.keystore`, suficiente para sideload de teste. No CI, o workflow usa os secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` e `ANDROID_KEY_ALIAS_PASSWORD` quando presentes.

O frontend mobile fica em `ui-mobile/`, o plugin Kotlin de VPN em `mobile/plugins/vpnservice/` (derivado do EasyTier, LGPL-3.0) e o backend Rust/Tauri em `src-mobile-tauri/`.

## Desenvolvimento e build

O repositório é um workspace Cargo (`crates/clarp-core`, `crates/clarp` e `src-tauri`).

```sh
pnpm install
pnpm easytier:fetch        # baixa easytier-core + easytier-cli v2.7.2 com verificação SHA256
pnpm check                 # tsc + cargo check --workspace + testes do CLI/core
cargo test --workspace
cargo run -p clarp -- --help   # equivalente a `pnpm cli -- --help`
cargo build --release -p clarp # gera target/release/clarp (Linux)
pnpm tauri dev             # roda o cliente desktop em modo desenvolvimento
pnpm tauri build           # gera instalador (.deb / .rpm / AppImage no Linux, .msi/.exe no Windows)
```

Para gerar os ícones do app/bandeja e a versão otimizada `ui/logo.png` a partir de `assets/logo.png`: `python3 scripts/generate-icons.py`.

No Linux, para empacotar `.deb`/`.rpm` é necessário ter as bibliotecas de desenvolvimento do WebKit/GTK e do appindicator (`libayatana-appindicator3-dev` ou `libappindicator-gtk3-devel`); o pacote `.deb` declara `pkexec | policykit-1` como dependência.

### Builds automatizados (GitHub Actions)

O workflow [`.github/workflows/build.yml`](.github/workflows/build.yml) gera os instaladores em cada plataforma:

| Plataforma | Arquivos |
| --- | --- |
| Windows x64 | `.msi` (WiX) e `.exe` (NSIS) |
| Windows ARM64 | `.msi` (WiX) |
| Linux x64 | `.deb` e `.rpm` |
| Linux ARM64 | `.deb` e `.rpm` |
| CLI Linux x64/ARM64 | `clarp-linux-<arch>.tar.gz` e `clarp_<versao>_<arch>.deb` |

Ele é disparado manualmente na aba **Actions** (*Run workflow*), em pull requests e ao enviar uma tag `v*` (ex.: `v0.1.0`). Em qualquer execução os instaladores ficam disponíveis como artefatos do workflow; ao enviar uma tag `v*`, também é publicada uma **GitHub Release** com os arquivos e `SHA256SUMS`.

## Estrutura

```text
assets/                  # banner/logo e branding
.github/workflows/       # builds automatizados (desktop Windows/Linux e CLI Linux)
sdd/                     # constituição, steering e specs (001–004)
ui/                      # interface HTML/CSS/TypeScript do desktop
crates/clarp-core/       # lógica compartilhada (config, convites, ciclo de vida EasyTier)
crates/clarp/            # CLI headless `clarp` (Linux)
src-tauri/               # app desktop (Tauri, tray, IPC)
ui-mobile/               # frontend do app Android (spec 004)
src-mobile-tauri/        # app Android (Tauri 2 Mobile + EasyTier embutido)
mobile/plugins/vpnservice/ # plugin Tauri/Kotlin de VpnService (derivado do EasyTier, LGPL-3.0)
scripts/                 # geração de ícones e download dos sidecars EasyTier
licenses/                # texto da LGPL-3.0 do motor
```

## Licenças

O código do Cloud LARP é distribuído junto com o binário separado do EasyTier sob **LGPL-3.0**. Veja `LICENSE`, `THIRD_PARTY_NOTICES.md` e `licenses/LGPL-3.0.txt`.
