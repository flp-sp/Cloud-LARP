# Estrutura

```text
larp/
├── assets/                     # Banner e branding (Cloud LARP, paleta verde)
├── licenses/                   # Texto da LGPL-3.0 do motor EasyTier
├── README.md                   # Uso, build, nós públicos e licenças
├── sdd/
│   ├── constitution.md
│   ├── steering/               # product.md, tech.md, structure.md
│   └── specs/                  # uma pasta por feature (requirements, design, tasks)
├── ui/                         # Frontend do cliente (HTML/CSS/TypeScript + Vite)
├── src-tauri/                  # Backend Rust/Tauri
│   ├── src/
│   │   ├── main.rs             # entrypoint Tauri
│   │   ├── lib.rs              # builder, commands, tray
│   │   ├── config.rs           # modelos de rede e armazenamento local
│   │   └── easytier.rs         # geração de TOML, ciclo de vida e consulta de status
│   ├── capabilities/           # permissões Tauri 2
│   ├── icons/                  # ícones do app
│   ├── tauri.conf.json
│   └── Cargo.toml
└── scripts/                    # build/bundle do easytier-core por plataforma
```
