# Requisitos — 003 Cloud LARP Server CLI Client

## Histórias

- **US-01**: Como usuário quero criar uma rede com `clarp gen`, com a flag opcional `-n` para nome customizado, salvando a rede localmente e exibindo nome, senha e convite.
- **US-02**: Como usuário quero salvar uma rede existente com `clarp sneak <nome> -p <senha>` ou `clarp sneak -l <link de conexão>`.
- **US-03**: Como usuário quero listar as redes que salvei com `clarp index`.
- **US-04**: Como usuário quero conectar a uma rede que salvei com `clarp hop <nome>`.
- **US-05**: Como usuário quero desconectar da rede que estou conectado com `clarp bail`.
- **US-06**: Como usuário quero apagar uma rede que adicionei com `clarp drop <nome>`.
- **US-07**: Como usuário quero consultar o estado atual da conexão, meu IP virtual e os peers com `clarp status`.
- **US-08**: Como usuário/script quero saída legível para humanos e `--json` em todos os comandos, além de poder passar senha/link pela entrada padrão (`-`) sem deixá-los no histórico do shell.

## Decisões de escopo

- CLI **Linux-only** (testado em Ubuntu Server, x86_64 e arm64), conforme exceção registrada na constituição.
- `gen` e `sneak` **apenas salvam** a rede localmente; a conexão é sempre explícita via `hop`.
- O CLI usa diretório de dados **próprio e isolado** do app desktop: `$CLOUD_LARP_CLI_DATA_DIR`, senão `$XDG_DATA_HOME/cloud-larp-cli`, senão `~/.local/share/cloud-larp-cli`. Sob `sudo`, usa o home do usuário invocador (`SUDO_HOME`/`SUDO_USER`) em vez de `/root`, e devolve ao invocador a propriedade dos arquivos criados com privilégio.
- **Nome da rede é chave única** no armazenamento do CLI; `hop`/`drop` identificam a rede pelo nome.
- No Ubuntu Server o `hop` exige **root/sudo** para criar a interface TUN; não usa `pkexec`/polkit. `--no-tun` dispensa root e destina-se apenas a testes.
- Códigos de saída: `0` sucesso, `1` erro operacional, `2` uso/validação, `3` privilégio insuficiente.

## Critérios de aceite

- [x] `clarp` é um binário Rust separado que reutiliza `config.rs` e `easytier.rs` via biblioteca compartilhada `clarp-core`, sem dependência de WebView/GTK; `cargo test -p clarp-core -p clarp` passa.
- [x] Não existe login, cadastro, conta, servidor de autenticação nem telemetria.
- [x] `clarp gen [-n <nome>]` gera nome forte (`larp-…`) + senha de 28 caracteres, valida nome customizado, salva em `networks.json` (`0600`) e imprime nome, senha e convite `larp://join/<nome>?s=<senha>`; não inicia o motor.
- [x] Nome de rede duplicado é rejeitado: `gen` com nome já salvo falha (exit 2); `sneak` com mesmo nome e mesma senha é idempotente, e com senha diferente falha (exit 2) sem alterar o armazenamento.
- [x] `clarp sneak <nome> -p <senha>` e `clarp sneak -l <link>` validam os campos (reaproveitando `parse_invite`/`validate_network_fields`); `-p -` e `-l -` leem da entrada padrão; não iniciam o motor.
- [x] `clarp index` lista as redes salvas com senha mascarada (`********`) por padrão, data `CRIADA (UTC)` e indicador `ATIVA`; `--show-secrets` revela senha e convite; `--json` retorna apenas campos seguros sem `--show-secrets`.
- [x] `clarp hop <nome>` encerra o motor anterior, gera `instances/<id>.toml` (`0600`), inicia `easytier-core` como daemon destacado (nova sessão, stdio no log), grava PID/estado e aguarda o RPC/IP virtual; o motor continua rodando após o processo `clarp` terminar.
- [x] `hop` sem root e sem `--no-tun` falha com código `3` e orienta usar `sudo`; `--no-tun` executa sem root e é reportado explicitamente como modo de teste.
- [x] RPC do motor restrito a `127.0.0.1:15888` com whitelist `127.0.0.1,::1`.
- [x] `clarp status` mostra estado (desconectado/motor parado/conectando/conectada/erro), IP virtual, hostname, peers com latência/custo/protocolo e caminho do log; `--json` inclui os mesmos dados.
- [x] `clarp bail` encerra o processo (SIGTERM, depois SIGKILL se necessário), limpa `state.json`/PID e é idempotente (sem conexão → exit 0).
- [x] `clarp drop <nome>` desconecta se a rede estiver ativa, remove a entrada, o TOML da instância e persiste o armazenamento; rede inexistente → exit 1.
- [x] `state.json`, `networks.json` e TOMLs de instância têm permissão `0600` no Linux; segredos não são escritos em logs nem passados como argumento ao `easytier-core`.
- [x] Nós públicos seguem a lógica compartilhada: `CLOUD_LARP_PUBLIC_NODES` > `<data_dir>/public_nodes.txt` > store > padrão da comunidade.
- [x] `gen`/`sneak`/`index`/`hop`/`bail`/`drop`/`status` suportam `--json`; erros em `--json` saem em JSON no stderr respeitando os códigos de saída.
- [x] Validação local: `clarp hop <rede> --no-tun` sobe o motor usando os sidecars EasyTier 2.7.2, conecta aos três nós públicos, `status` lista peers `p2p` e `bail` encerra o processo.
- [ ] Validação em Ubuntu Server com dois nós reais: teste elevado (root, TUN) com ping/ICMP e broadcast UDP entre máquinas diferentes, mais `--no-tun` com dois nós confirmando DHCP/rotas. *(Somente nó único `--no-tun` validado neste ambiente; falta máquina/root para o teste completo.)*
