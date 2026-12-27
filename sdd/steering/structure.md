# Estrutura

```text
larp/
├── Cargo.toml                  # workspace Cargo (clarp-core, clarp, src-tauri)
├── assets/                     # Banner e branding (Cloud LARP, paleta verde)
├── licenses/                   # Texto da LGPL-3.0 do motor EasyTier
├── README.md                   # Uso, build, nós públicos, licenças e CLI
├── sdd/
│   ├── constitution.md
│   ├── steering/               # product.md, tech.md, structure.md
│   └── specs/                  # uma pasta por feature (requirements, design, tasks)
├── ui/                         # Frontend do cliente desktop (HTML/CSS/TypeScript + Vite)
├── ui-mobile/                  # Frontend do app Android (spec 004, Tauri 2 Mobile)
├── src-mobile-tauri/           # App Android (Rust/Tauri): EasyTier embutido, comandos, manifesto e config
├── mobile/plugins/vpnservice/  # Plugin Tauri + Kotlin VpnService/notificação (derivado do EasyTier, LGPL-3.0)
├── crates/
│   ├── clarp-core/src/
│   │   ├── lib.rs              # expõe config e easytier
│   │   ├── config.rs           # modelos de rede, convite e armazenamento local
│   │   └── easytier.rs         # geração de TOML, ciclo de vida e consulta de status
│   └── clarp/src/
│       ├── main.rs             # subcomandos gen/sneak/index/hop/bail/drop/status
│       ├── store.rs            # diretório isolado, state.json e encerramento de PID
│       ├── util.rs             # máscara de senha, timestamps e entrada padrão
│       └── error.rs            # códigos de saída padronizados
├── src-tauri/                  # Backend Rust/Tauri
│   ├── src/
│   │   ├── main.rs             # entrypoint Tauri
│   │   └── lib.rs              # builder, commands, tray (usa clarp-core)
│   ├── capabilities/           # permissões Tauri 2
│   ├── icons/                  # ícones do app
│   ├── tauri.conf.json
│   └── Cargo.toml
├── .github/workflows/          # builds desktop + CLI Linux
└── scripts/                    # download dos sidecars EasyTier e geração de ícones
```
