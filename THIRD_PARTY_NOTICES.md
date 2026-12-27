# Avisos de terceiros

## EasyTier (LGPL-3.0)

O Cloud LARP distribui os executáveis `easytier-core` e `easytier-cli` da versão **v2.7.2** como programas separados (sidecars), sem link estático com o código do cliente.

- Projeto: <https://github.com/EasyTier/EasyTier>
- Licença: GNU Lesser General Public License, versão 3 (`licenses/LGPL-3.0.txt`)
- Código-fonte da versão distribuída: <https://github.com/EasyTier/EasyTier/releases/tag/v2.7.2>

Em conformidade com a LGPL-3.0, o usuário pode substituir ou obter o código-fonte desses executáveis no endereço acima. O download feito por `scripts/fetch-easytier.mjs` verifica o SHA256 oficial da release.

### App Android (spec 004)

O app Android (`src-mobile-tauri`) embute a crate `easytier` v2.7.2 (LGPL-3.0) e inclui o plugin de VPN (`mobile/plugins/vpnservice`) derivado de `tauri-plugin-vpnservice` do mesmo projeto. O código-fonte correspondente está em <https://github.com/EasyTier/EasyTier/releases/tag/v2.7.2> e no próprio repositório do Cloud LARP; o app pode ser reconstruído a partir desse código substituindo a crate/plugin pelas versões desejadas (build em `sdd/specs/004-mobile-android/design.md`).
