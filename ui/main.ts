import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import logoUrl from './logo.png';

interface Network {
  id: string;
  name: string;
  secret: string;
  created_at: number;
  auto_connect: boolean;
}

interface PeerInfo {
  hostname: string;
  ipv4: string;
  cost: string;
  lat_ms: string;
  loss_rate: string;
  tunnel_proto: string;
  nat_type: string;
}

interface AppStateView {
  status: 'disconnected' | 'connecting' | 'connected' | 'error';
  active_network: Network | null;
  virtual_ip: string | null;
  peers: PeerInfo[];
  logs: string[];
  error: string | null;
  binaries_ready: boolean;
  binary_path: string;
  public_nodes: string[];
}

interface InviteData {
  name: string;
  secret: string;
}

type Tab = 'join' | 'networks' | 'status';

const CLOUD_ICON = `
<svg viewBox="0 0 48 48" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <path d="M13 31a8 8 0 0 1-.4-16 11 11 0 0 1 21.2-1.3A7.5 7.5 0 0 1 35 31H13Z" fill="#8CC63F"/>
  <rect x="18" y="25" width="12" height="10" rx="2.5" fill="#000"/>
  <path d="M20.5 25v-2.5a3.5 3.5 0 0 1 7 0V25" stroke="#000" stroke-width="2.3" stroke-linecap="round"/>
  <circle cx="24" cy="30" r="1.3" fill="#8CC63F"/>
</svg>`;

const state = {
  view: null as AppStateView | null,
  networks: [] as Network[],
  tab: 'join' as Tab,
  invite: null as Network | null,
  inviteCode: '' as string,
  inviteError: null as string | null,
  lastParsedInvite: '' as string,
  inviteExpanded: false,
  joinName: '' as string,
  joinSecret: '' as string,
  createName: '' as string,
  detailNetworkId: null as string | null,
  menuNetworkId: null as string | null,
  confirmLeave: false,
  confirmRemoveId: null as string | null,
  nodeDraft: '' as string,
  nodeDraftInitialized: false,
  toast: null as { text: string; error: boolean } | null,
};

const app = document.getElementById('app')!;
let lastSnapshot = '';

function esc(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function showToast(text: string, error = false) {
  state.toast = { text, error };
  render();
  window.setTimeout(() => {
    if (state.toast?.text === text) {
      state.toast = null;
      render();
    }
  }, 4200);
}

async function refresh(): Promise<void> {
  try {
    const [view, networks] = await Promise.all([
      invoke<AppStateView>('get_state'),
      invoke<Network[]>('list_networks'),
    ]);
    state.view = view;
    state.networks = networks;
    if (!state.nodeDraftInitialized) {
      state.nodeDraft = view.public_nodes.join('\n');
      state.nodeDraftInitialized = true;
    }
    // Evita re-renderizar (e limpar campos em edição) quando nada mudou.
    const snapshot = JSON.stringify({
      view: { ...view, logs: state.tab === 'status' ? view.logs : [] },
      networks,
      tab: state.tab,
      detail: state.detailNetworkId,
      menu: state.menuNetworkId,
      confirmLeave: state.confirmLeave,
      confirmRemove: state.confirmRemoveId,
      invite: state.invite?.id ?? null,
      inviteError: state.inviteError,
      inviteExpanded: state.inviteExpanded,
      toast: state.toast?.text ?? null,
    });
    if (snapshot !== lastSnapshot) {
      lastSnapshot = snapshot;
      render();
    }
  } catch (e) {
    showToast(`Erro ao consultar estado: ${String(e)}`, true);
  }
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    showToast('Copiado para a área de transferência.');
  } catch {
    const ta = document.createElement('textarea');
    ta.value = text;
    document.body.appendChild(ta);
    ta.select();
    document.execCommand('copy');
    ta.remove();
    showToast('Copiado para a área de transferência.');
  }
}

function statusMeta(status: AppStateView['status']): { label: string; dot: string } {
  switch (status) {
    case 'connected': return { label: 'Conectado', dot: 'connected' };
    case 'connecting': return { label: 'Conectando...', dot: 'connecting' };
    case 'error': return { label: 'Erro na conexão', dot: 'error' };
    default: return { label: 'Desconectado', dot: '' };
  }
}

/** Pares com IP virtual são computadores da rede; nós públicos de relay não têm IP. */
function onlinePeers(): PeerInfo[] {
  return (state.view?.peers ?? []).filter((p) => Boolean(p.ipv4?.trim()));
}

function relayPeers(): PeerInfo[] {
  return (state.view?.peers ?? []).filter((p) => !p.ipv4?.trim());
}

function isConnected(): boolean {
  return state.view?.status === 'connected';
}

function isThisNetworkConnected(id: string): boolean {
  return isConnected() && state.view?.active_network?.id === id;
}

function computerCount(): number | null {
  if (!isConnected() || !state.view?.virtual_ip) return null;
  return 1 + onlinePeers().length;
}

function bestLatency(): string {
  const values = onlinePeers()
    .map((p) => Number.parseFloat(p.lat_ms))
    .filter((n) => Number.isFinite(n));
  if (!values.length) return '—';
  return `${Math.min(...values).toFixed(1)} ms`;
}

function connectionType(peer: PeerInfo): string {
  return [peer.cost, peer.tunnel_proto].filter(Boolean).join(' · ');
}

function peerRow(peer: PeerInfo): string {
  const tipo = connectionType(peer);
  return `
    <div class="linha u">
      <i></i>
      <div>
        <strong>${esc(peer.hostname || peer.ipv4)}</strong>
        <small>${esc(peer.ipv4)}${tipo ? ` · ${esc(tipo)}` : ''}</small>
      </div>
      ${peer.lat_ms && peer.lat_ms !== '-' ? `<span class="valor-direita">${esc(peer.lat_ms)} ms</span>` : ''}
      <button type="button" class="btn-texto" data-action="copy-ip" data-ip="${esc(peer.ipv4)}">Copiar IP</button>
    </div>`;
}

function localPeerRow(): string {
  const ip = state.view?.virtual_ip ?? '';
  if (!ip) return '';
  return `
    <div class="linha u">
      <i></i>
      <div>
        <strong>Este computador</strong>
        <small>${esc(ip)}</small>
      </div>
      <span class="valor-direita">você</span>
      <button type="button" class="btn-texto" data-action="copy-ip" data-ip="${esc(ip)}">Copiar IP</button>
    </div>`;
}

function diagnosticText(): string {
  const view = state.view;
  const lines = [
    'Cloud LARP — diagnóstico',
    `Conexão: ${statusMeta(view?.status ?? 'disconnected').label}`,
    `Rede ativa: ${view?.active_network?.name ?? '—'}`,
    `IP virtual: ${view?.virtual_ip ?? '—'}`,
    `Computadores online: ${computerCount() ?? '—'}`,
    `Menor latência: ${bestLatency()}`,
    `Redes salvas: ${state.networks.length}`,
    `Nós públicos: ${view?.public_nodes?.join(', ') || '—'}`,
    `Binário do motor: ${view?.binary_path ?? '—'}`,
  ];
  if (view?.error) lines.push(`Erro: ${view.error}`);
  if (view?.logs?.length) {
    lines.push('', 'Registros (easytier.log):', ...view.logs);
  }
  let text = lines.join('\n');
  const secrets = [
    ...state.networks.map((n) => n.secret),
    ...(view?.active_network ? [view.active_network.secret] : []),
  ].filter((s) => s.length >= 4);
  for (const secret of secrets) {
    text = text.replaceAll(secret, '[REDACTADO]');
  }
  text = text
    .replace(/larp:\/\/join\/[^\s]+/g, '[CONVITE REDACTADO]')
    .replace(/(\?s=)[^\s]+/g, '$1[REDACTADO]')
    .replace(/(network_secret\s*=\s*")[^"]*(")/g, '$1[REDACTADO]$2');
  return text;
}

function renderInviteBlock(net: Network): string {
  return `
    <div class="convite-gerado">
      <div class="convite-titulo">Convite para compartilhar</div>
      <div class="linha-kv"><span>Nome da rede</span><code>${esc(net.name)}</code></div>
      <div class="linha-kv"><span>Senha</span><code>${esc(net.secret)}</code></div>
      <div class="convite-acao">
        <button type="button" class="contorno" data-action="copy-invite" data-id="${esc(net.id)}">Copiar convite</button>
      </div>
    </div>`;
}

function renderJoinPanel(): string {
  const busy = state.view?.status === 'connecting';
  return `
    <section class="panel ${state.tab === 'join' ? 'active' : ''}" data-panel="join">
      <div class="corpo">
        <label class="campo-label" for="invite-code">Código de convite</label>
        <div class="campo">
          <input id="invite-code" type="text" placeholder="larp://join/…" autocomplete="off"
            spellcheck="false" aria-describedby="${state.inviteError ? 'invite-error' : 'invite-hint'}"
            value="${esc(state.inviteCode)}" />
          <button type="button" class="cheio" data-action="enter-invite">Entrar</button>
        </div>
        ${state.inviteError
          ? `<div class="erro-campo" id="invite-error" role="alert">${esc(state.inviteError)}</div>`
          : '<div id="invite-hint" hidden></div>'}
        ${busy ? '<div class="erro-campo" style="color:var(--subtle)">Se aparecer uma solicitação de administrador (pkexec/UAC), confirme-a para iniciar a rede.</div>' : ''}
        <details class="disclosure" ${state.inviteExpanded ? 'open' : ''}>
          <summary>Entrar com nome e senha</summary>
          <input id="join-name" type="text" aria-label="Nome da rede" placeholder="Nome da rede"
            autocomplete="off" value="${esc(state.joinName)}" />
          <input id="join-secret" type="password" aria-label="Senha da rede" placeholder="Senha"
            autocomplete="off" value="${esc(state.joinSecret)}" />
          <button type="button" class="cheio bloco" data-action="join-network">Entrar na rede</button>
        </details>
        ${state.invite ? renderInviteBlock(state.invite) : ''}
      </div>
      <div class="fim fim-criar">
        <label class="campo-label" for="create-name">Não tem convite? Crie uma rede (nome opcional)</label>
        <div class="campo">
          <input id="create-name" type="text" aria-label="Nome da rede (opcional)"
            placeholder="Ex.: sala-do-sabado (ou deixe vazio)" autocomplete="off" maxlength="64"
            value="${esc(state.createName)}" />
          <button type="button" class="cheio" data-action="create-network">Criar rede</button>
        </div>
      </div>
    </section>`;
}

function menuForNetwork(net: Network, active: boolean): string {
  return `
    <div class="menu-opcoes" role="menu" aria-label="Ações de ${esc(net.name)}">
      <button type="button" role="menuitem" data-action="${active ? 'disconnect' : 'connect'}" data-id="${esc(net.id)}">
        ${active ? 'Desconectar' : 'Conectar'}
      </button>
      <button type="button" role="menuitem" data-action="show-invite" data-id="${esc(net.id)}">Ver convite</button>
      <button type="button" role="menuitem" data-action="auto-connect" data-id="${esc(net.id)}">
        ${net.auto_connect ? 'Desativar auto-conectar ★' : 'Auto-conectar ☆'}
      </button>
      <button type="button" role="menuitem" class="danger" data-action="ask-remove" data-id="${esc(net.id)}">Apagar rede</button>
    </div>`;
}

function renderRemoveConfirm(net: Network): string {
  return `
    <div class="confirmar-saida" role="alertdialog" aria-label="Confirmar remoção da rede">
      <span>Apagar <strong>${esc(net.name)}</strong>? A rede será removida deste computador e você será desconectado.</span>
      <div class="confirmar-acoes">
        <button type="button" data-action="cancel-remove">Cancelar</button>
        <button type="button" class="contorno perigo" data-action="confirm-remove" data-id="${esc(net.id)}">Apagar</button>
      </div>
    </div>`;
}

function pendingRemoveNetwork(): Network | undefined {
  return state.confirmRemoveId
    ? state.networks.find((n) => n.id === state.confirmRemoveId)
    : undefined;
}

function renderNetworksPanel(): string {
  if (!state.view) {
    return `
      <section class="panel ${state.tab === 'networks' ? 'active' : ''}" data-panel="networks">
        <div class="corpo"><div class="empty">Carregando redes...</div></div>
      </section>`;
  }

  if (state.detailNetworkId) {
    return renderNetworkDetailPanel();
  }

  const pendingRemove = pendingRemoveNetwork();
  const items = state.networks.length
    ? state.networks.map((net) => {
        const active = state.view?.active_network?.id === net.id;
        const menuOpen = state.menuNetworkId === net.id;
        return `
          <div class="linha">
            <i class="${active ? '' : 'off'}"></i>
            <div>
              <button type="button" class="nome-rede" data-action="open-detail" data-id="${esc(net.id)}">${esc(net.name)} ›</button>
              ${active ? '<small>Rede atual</small>' : ''}
            </div>
            <button type="button" class="btn-texto" data-action="copy-invite" data-id="${esc(net.id)}">Copiar convite</button>
            <button type="button" aria-label="Mais opções" aria-haspopup="menu" aria-expanded="${menuOpen}"
              data-action="toggle-menu" data-id="${esc(net.id)}">⋯</button>
          </div>
          ${menuOpen ? menuForNetwork(net, active) : ''}`;
      }).join('')
    : '<div class="empty">Nenhuma rede salva ainda.<br>Crie uma rede ou entre com um convite.</div>';

  return `
    <section class="panel ${state.tab === 'networks' ? 'active' : ''}" data-panel="networks">
      <div class="corpo">${items}</div>
      <div class="fim">
        <span>${state.networks.length} ${state.networks.length === 1 ? 'rede salva' : 'redes salvas'}</span>
        <button type="button" class="contorno" data-action="add-network">Adicionar rede</button>
      </div>
      ${pendingRemove ? renderRemoveConfirm(pendingRemove) : ''}
    </section>`;
}

function renderNetworkDetailPanel(): string {
  const net = state.networks.find((n) => n.id === state.detailNetworkId);
  if (!net) {
    return `
      <section class="panel active" data-panel="networks">
        <div class="corpo">
          <div class="cab"><a href="#" class="link" data-action="back-networks">‹ Redes</a></div>
          <div class="empty">Rede não encontrada.</div>
        </div>
      </section>`;
  }

  const active = isThisNetworkConnected(net.id);
  const count = active ? computerCount() : null;
  const peers = active ? onlinePeers() : [];
  const body = active
    ? `
      <div class="resumo-linhas">${count === 1 ? '1 computador online' : `${count} computadores online`}</div>
      ${localPeerRow()}
      ${peers.length ? peers.map(peerRow).join('') : '<div class="empty">Nenhum outro computador conectado nesta rede ainda.</div>'}`
    : `<div class="empty">Conecte-se a esta rede para ver quem está online.<br>Não há dados de conexão ativos no momento.</div>`;

  const pendingRemove = pendingRemoveNetwork();
  const footer = active
    ? `
      <div class="fim">
        <span>Conectado a esta rede</span>
        <div class="fim-actions">
          <button type="button" class="contorno perigo" data-action="ask-leave">Sair da rede</button>
          <button type="button" class="contorno perigo" data-action="ask-remove" data-id="${esc(net.id)}">Apagar rede</button>
        </div>
      </div>
      ${state.confirmLeave ? `
        <div class="confirmar-saida" role="alertdialog" aria-label="Confirmar saída da rede">
          <span>Sair desta rede?</span>
          <div class="confirmar-acoes">
            <button type="button" data-action="cancel-leave">Cancelar</button>
            <button type="button" class="contorno perigo" data-action="confirm-leave">Confirmar</button>
          </div>
        </div>` : ''}`
    : `
      <div class="fim">
        <span>${state.view?.status === 'connecting' && state.view.active_network?.id === net.id ? 'Conectando...' : 'Desconectada'}</span>
        <div class="fim-actions">
          <button type="button" class="contorno" data-action="connect" data-id="${esc(net.id)}">Conectar</button>
          <button type="button" class="contorno perigo" data-action="ask-remove" data-id="${esc(net.id)}">Apagar rede</button>
        </div>
      </div>`;

  return `
    <section class="panel active" data-panel="networks">
      <div class="corpo">
        <div class="cab">
          <a href="#" class="link" data-action="back-networks">‹ Redes</a>
          <strong title="${esc(net.name)}">${esc(net.name)}</strong>
          <button type="button" data-action="copy-invite" data-id="${esc(net.id)}">Copiar convite</button>
        </div>
        ${body}
      </div>
      ${footer}
      ${pendingRemove ? renderRemoveConfirm(pendingRemove) : ''}
    </section>`;
}

function renderStatusPanel(): string {
  const view = state.view;
  if (!view) {
    return `
      <section class="panel ${state.tab === 'status' ? 'active' : ''}" data-panel="status">
        <div class="corpo"><div class="empty">Carregando status...</div></div>
      </section>`;
  }

  const online = onlinePeers();
  const relays = relayPeers();
  const count = computerCount();
  const devices = isConnected()
    ? `
      ${localPeerRow()}
      ${online.length ? online.map(peerRow).join('') : '<div class="empty">Nenhum outro computador conectado nesta rede ainda.</div>'}`
    : '<div class="empty">Conecte-se a uma rede para ver quem está online.</div>';

  const relaySection = relays.length
    ? `
      <div class="secao">
        <div class="secao-titulo">Nós públicos / relay</div>
        ${relays.map((p) => `
          <div class="linha u">
            <i class="off"></i>
            <div>
              <strong>${esc(p.hostname || 'Nó público')}</strong>
              <small>${esc(connectionType(p))}</small>
            </div>
            ${p.lat_ms && p.lat_ms !== '-' ? `<span class="valor-direita">${esc(p.lat_ms)} ms</span>` : ''}
          </div>`).join('')}
      </div>`
    : '';

  const logs = view.logs.slice(-14).join('\n') || 'Sem registros ainda.';

  return `
    <section class="panel ${state.tab === 'status' ? 'active' : ''}" data-panel="status">
      <div class="corpo">
        ${view.error ? `<div class="banner" role="alert">${esc(view.error)}</div>` : ''}
        <dl class="info" style="${view.error ? 'margin-top:12px' : ''}">
          <div><dt>Conexão</dt><dd>${statusMeta(view.status).label}</dd></div>
          <div><dt>Rede</dt><dd>${esc(view.active_network?.name ?? '—')}</dd></div>
          <div><dt>IP virtual</dt><dd>${view.virtual_ip ? `<code>${esc(view.virtual_ip)}</code>` : '—'}</dd></div>
          <div><dt>Computadores online</dt><dd>${count ?? '—'}</dd></div>
          <div><dt>Latência</dt><dd>${bestLatency()}</dd></div>
        </dl>

        <div class="secao">
          <div class="secao-titulo">Computadores na rede</div>
          ${devices}
        </div>
        ${relaySection}

        <div class="secao">
          <div class="secao-titulo">Nós públicos (descoberta / relay)</div>
          <p class="hint">Um URI por linha: <code>tcp://host:11010</code>, <code>udp://...</code> ou discovery URL <code>https://...</code>. Necessário quando os dois PCs estão atrás de NAT; também aceita um nó seu.</p>
          <textarea id="nodes-input" spellcheck="false" placeholder="tcp://servidor-comunitario:11010">${esc(state.nodeDraft)}</textarea>
          <div class="acoes">
            <button type="button" class="contorno" data-action="save-nodes">Salvar nós</button>
          </div>
        </div>

        <div class="secao">
          <div class="secao-titulo">Diagnóstico</div>
          <p class="hint">${esc(view.binary_path)}</p>
          <textarea readonly id="logs-output" aria-label="Registros do motor">${esc(logs)}</textarea>
        </div>
      </div>
      <div class="fim">
        <span>Algo errado?</span>
        <button type="button" class="contorno" data-action="copy-diagnostic">Copiar diagnóstico</button>
      </div>
    </section>`;
}

function render(): void {
  // O refresh periódico reconstrói a UI; preserva foco e cursor de campos em edição.
  const focused = document.activeElement;
  const focusId =
    focused instanceof HTMLInputElement || focused instanceof HTMLTextAreaElement
      ? focused.id || null
      : null;
  const selection = focusId
    ? { start: (focused as HTMLInputElement | HTMLTextAreaElement).selectionStart, end: (focused as HTMLInputElement | HTMLTextAreaElement).selectionEnd }
    : null;

  const view = state.view;
  const meta = statusMeta(view?.status ?? 'disconnected');
  const connected = view?.status === 'connected';
  const busy = view?.status === 'connecting';
  const activeOrLast = view?.active_network ?? state.networks[0] ?? null;

  app.innerHTML = `
    <div class="titlebar">
      <div class="brand-mini">${CLOUD_ICON}<span>Cloud LARP</span></div>
      <div class="window-actions">
        <button type="button" data-action="minimize" title="Minimizar">—</button>
        <button type="button" class="close" data-action="close" title="Fechar">✕</button>
      </div>
    </div>
    <div class="shell">
      <div class="top-fixed">
        <div class="header">
          <img class="brand-logo ${connected ? 'connected' : ''}" src="${logoUrl}" alt="Cloud LARP" />
          <p>Rede privada entre computadores · sem login</p>
        </div>

        <div class="status-card">
          <div class="status-row">
            <div class="status-label">
              <div class="status-pill"><span class="dot ${meta.dot}"></span>${meta.label}</div>
              <div class="network-title">${esc(view?.active_network?.name ?? activeOrLast?.name ?? 'Nenhuma rede ativa')}</div>
              <div class="network-meta">
                ${view?.virtual_ip ? `IP virtual: <code>${esc(view.virtual_ip)}</code>` : 'IP virtual: —'}
                ${view?.peers?.length ? ` · ${view.peers.length} dispositivo(s)` : ''}
              </div>
            </div>
            <button type="button" class="toggle ${connected ? 'on' : ''}" data-action="toggle-connection"
              ${!activeOrLast || busy ? 'disabled' : ''} title="Conectar / Desconectar"></button>
          </div>
          ${busy ? '<p class="hint" style="margin-top:10px">Se aparecer uma solicitação de administrador do sistema (pkexec/UAC), confirme-a para iniciar a rede.</p>' : ''}
          ${view?.error ? `<div class="banner" style="margin-top:12px;text-align:left">${esc(view.error)}</div>` : ''}
          ${view && view.public_nodes.length === 0 ? `
            <div class="banner" style="margin-top:12px;text-align:left">
              <strong>Nós públicos não configurados.</strong> Para conectar máquinas atrás de NAT, adicione pelo menos um nó público da comunidade EasyTier na aba <b>Status</b>.
            </div>` : ''}
          ${view && !view.binaries_ready ? `
            <div class="banner" style="margin-top:12px;text-align:left">
              <strong>Motor EasyTier ausente.</strong> Execute <code>pnpm easytier:fetch</code> ou instale os binários junto com o app.
            </div>` : ''}
        </div>

        <div class="tabs">
          <button type="button" class="${state.tab === 'join' ? 'active' : ''}" data-tab="join">Criar / Entrar</button>
          <button type="button" class="${state.tab === 'networks' ? 'active' : ''}" data-tab="networks">Redes (${state.networks.length})</button>
          <button type="button" class="${state.tab === 'status' ? 'active' : ''}" data-tab="status">Status</button>
        </div>
      </div>

      <div class="panel-viewport">
        ${renderJoinPanel()}
        ${renderNetworksPanel()}
        ${renderStatusPanel()}
      </div>
    </div>
    <div class="toast ${state.toast ? 'show' : ''} ${state.toast?.error ? 'error' : ''}">
      ${esc(state.toast?.text ?? '')}
    </div>`;

  bindEvents();

  if (focusId) {
    const el = document.getElementById(focusId) as HTMLInputElement | HTMLTextAreaElement | null;
    if (el) {
      el.focus();
      if (selection?.start !== null && selection?.start !== undefined && selection?.end !== null && selection?.end !== undefined) {
        el.setSelectionRange(selection.start, selection.end);
      }
    }
  }
}

async function parseInvite(value: string): Promise<InviteData | null> {
  const trimmed = value.trim();
  if (!trimmed) {
    state.inviteError = null;
    return null;
  }
  try {
    const data = await invoke<InviteData>('parse_invite_code', { code: trimmed });
    state.inviteError = null;
    state.lastParsedInvite = trimmed;
    return data;
  } catch (e) {
    state.inviteError = String(e);
    render();
    return null;
  }
}

function bindEvents(): void {
  app.querySelectorAll<HTMLButtonElement>('[data-tab]').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.tab = btn.dataset.tab as Tab;
      state.menuNetworkId = null;
      state.confirmLeave = false;
      state.confirmRemoveId = null;
      lastSnapshot = '';
      render();
    });
  });

  app.querySelectorAll<HTMLButtonElement>('[data-action]').forEach((btn) => {
    btn.addEventListener('click', () => void handleAction(btn.dataset.action!, btn.dataset.id, btn.dataset.ip));
  });

  const bindInput = (
    id: string,
    key: 'inviteCode' | 'joinName' | 'joinSecret' | 'createName' | 'nodeDraft',
  ) => {
    const el = document.getElementById(id) as HTMLInputElement | HTMLTextAreaElement | null;
    el?.addEventListener('input', () => {
      state[key] = el.value;
      if (key === 'inviteCode') {
        const trimmed = el.value.trim();
        if (trimmed && trimmed !== state.lastParsedInvite && (trimmed.startsWith('larp://') || trimmed.includes('?s='))) {
          void parseInvite(trimmed).then((data) => {
            if (data) {
              state.joinName = data.name;
              state.joinSecret = data.secret;
              showToast('Convite preenchido. Clique em Entrar para conectar.');
            }
          });
        } else if (!trimmed) {
          state.inviteError = null;
        }
      }
    });
  };
  bindInput('invite-code', 'inviteCode');
  bindInput('join-name', 'joinName');
  bindInput('join-secret', 'joinSecret');
  bindInput('create-name', 'createName');
  bindInput('nodes-input', 'nodeDraft');

  const inviteInput = document.getElementById('invite-code') as HTMLInputElement | null;
  inviteInput?.addEventListener('paste', () => {
    // O valor colado só entra no input após o evento paste.
    window.setTimeout(() => void parseInvite(inviteInput.value).then((data) => {
      if (data) {
        state.joinName = data.name;
        state.joinSecret = data.secret;
        showToast('Convite preenchido. Clique em Entrar para conectar.');
      }
    }), 0);
  });

  const disclosure = app.querySelector<HTMLDetailsElement>('details.disclosure');
  disclosure?.addEventListener('toggle', () => {
    state.inviteExpanded = disclosure.open;
  });
}

async function handleAction(action: string, id?: string, ip?: string): Promise<void> {
  const win = getCurrentWindow();
  switch (action) {
    case 'minimize':
      await win.minimize();
      return;
    case 'close':
      await win.close();
      return;
    case 'toggle-connection': {
      const view = state.view;
      if (view?.status === 'connected' || view?.status === 'connecting') {
        await invoke('disconnect');
      } else if (view?.active_network) {
        await invoke('connect_network', { id: view.active_network.id });
      } else if (state.networks[0]) {
        await invoke('connect_network', { id: state.networks[0].id });
      }
      await refresh();
      return;
    }
    case 'enter-invite': {
      const data = await parseInvite(state.inviteCode);
      if (!data) {
        if (!state.inviteError) {
          state.inviteError = 'Informe um código de convite válido.';
          render();
        }
        return;
      }
      state.joinName = data.name;
      state.joinSecret = data.secret;
      try {
        const net = await invoke<Network>('join_network', { name: data.name, secret: data.secret });
        state.invite = net;
        state.inviteCode = '';
        state.inviteError = null;
        state.joinSecret = '';
        await invoke('connect_network', { id: net.id });
        await refresh();
        showToast('Conectando à rede...');
      } catch (e) {
        showToast(String(e), true);
      }
      return;
    }
    case 'create-network': {
      try {
        const net = await invoke<Network>('create_network', { name: state.createName.trim() });
        state.createName = '';
        state.invite = net;
        state.inviteCode = '';
        state.inviteError = null;
        lastSnapshot = '';
        await refresh();
        showToast('Rede criada! Compartilhe o convite com o outro computador.');
      } catch (e) {
        showToast(String(e), true);
      }
      return;
    }
    case 'join-network': {
      try {
        const net = await invoke<Network>('join_network', {
          name: state.joinName,
          secret: state.joinSecret,
        });
        state.invite = net;
        state.inviteCode = '';
        state.joinName = '';
        state.joinSecret = '';
        lastSnapshot = '';
        await invoke('connect_network', { id: net.id });
        await refresh();
        showToast('Conectando à rede...');
      } catch (e) {
        showToast(String(e), true);
      }
      return;
    }
    case 'add-network': {
      state.tab = 'join';
      state.inviteExpanded = false;
      lastSnapshot = '';
      render();
      document.getElementById('invite-code')?.focus();
      return;
    }
    case 'open-detail': {
      state.detailNetworkId = id ?? null;
      state.menuNetworkId = null;
      state.confirmLeave = false;
      state.confirmRemoveId = null;
      lastSnapshot = '';
      render();
      return;
    }
    case 'back-networks': {
      state.detailNetworkId = null;
      state.confirmLeave = false;
      state.confirmRemoveId = null;
      lastSnapshot = '';
      render();
      return;
    }
    case 'toggle-menu':
      state.menuNetworkId = state.menuNetworkId === id ? null : (id ?? null);
      state.confirmLeave = false;
      state.confirmRemoveId = null;
      lastSnapshot = '';
      render();
      return;
    case 'ask-leave':
      state.confirmLeave = true;
      state.confirmRemoveId = null;
      lastSnapshot = '';
      render();
      return;
    case 'cancel-leave':
      state.confirmLeave = false;
      lastSnapshot = '';
      render();
      return;
    case 'confirm-leave': {
      state.confirmLeave = false;
      try {
        await invoke('disconnect');
        await refresh();
        showToast('Você saiu da rede.');
      } catch (e) {
        showToast(String(e), true);
      }
      return;
    }
    case 'connect':
      if (id) {
        try {
          await invoke('connect_network', { id });
          await refresh();
        } catch (e) {
          showToast(String(e), true);
        }
      }
      return;
    case 'disconnect':
      state.menuNetworkId = null;
      try {
        await invoke('disconnect');
        await refresh();
      } catch (e) {
        showToast(String(e), true);
      }
      return;
    case 'show-invite': {
      state.menuNetworkId = null;
      const net = state.networks.find((n) => n.id === id);
      if (net) {
        state.invite = net;
        state.tab = 'join';
        render();
      }
      return;
    }
    case 'copy-invite': {
      state.menuNetworkId = null;
      const target = id ?? state.invite?.id;
      if (target) {
        await copyText(await invoke<string>('get_invite_code', { id: target }));
      }
      return;
    }
    case 'copy-ip':
      if (ip) await copyText(ip);
      return;
    case 'copy-diagnostic':
      await copyText(diagnosticText());
      showToast('Diagnóstico copiado (sem senha nem convite).');
      return;
    case 'auto-connect': {
      const net = state.networks.find((n) => n.id === id);
      if (net) {
        await invoke('set_auto_connect', { id, enabled: !net.auto_connect });
        state.menuNetworkId = null;
        await refresh();
      }
      return;
    }
    case 'ask-remove':
      state.menuNetworkId = null;
      state.confirmLeave = false;
      state.confirmRemoveId = id ?? null;
      lastSnapshot = '';
      render();
      return;
    case 'cancel-remove':
      state.confirmRemoveId = null;
      lastSnapshot = '';
      render();
      return;
    case 'confirm-remove': {
      const target = id ?? state.confirmRemoveId;
      state.confirmRemoveId = null;
      if (target) {
        try {
          const remaining = await invoke<Network[]>('remove_network', { id: target });
          state.networks = remaining;
          if (state.invite?.id === target) state.invite = null;
          if (state.detailNetworkId === target) state.detailNetworkId = null;
          await refresh();
          showToast('Rede apagada.');
        } catch (e) {
          showToast(String(e), true);
        }
      }
      return;
    }
    case 'save-nodes': {
      const nodes = state.nodeDraft.split('\n').map((s) => s.trim()).filter(Boolean);
      try {
        await invoke('set_public_nodes', { nodes });
        showToast('Nós públicos salvos.');
        await refresh();
      } catch (e) {
        showToast(String(e), true);
      }
      return;
    }
  }
}

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && (state.menuNetworkId || state.confirmLeave || state.confirmRemoveId)) {
    state.menuNetworkId = null;
    state.confirmLeave = false;
    state.confirmRemoveId = null;
    lastSnapshot = '';
    render();
  }
});

document.addEventListener('click', (e) => {
  if (!state.menuNetworkId) return;
  const target = e.target as Element | null;
  if (!target?.closest('[data-action="toggle-menu"], .menu-opcoes')) {
    state.menuNetworkId = null;
    lastSnapshot = '';
    render();
  }
});

void refresh();
window.setInterval(() => void refresh(), 3000);
