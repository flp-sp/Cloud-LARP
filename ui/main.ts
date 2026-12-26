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
  joinName: '' as string,
  joinSecret: '' as string,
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
      invite: state.invite?.id ?? null,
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
    showToast('Convite copiado! Envie ao outro computador.');
  } catch {
    const ta = document.createElement('textarea');
    ta.value = text;
    document.body.appendChild(ta);
    ta.select();
    document.execCommand('copy');
    ta.remove();
    showToast('Convite copiado!');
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

function renderInvite(net: Network): string {
  return `
    <div class="invite-box">
      <div class="invite-title">Convite para compartilhar</div>
      <div class="kv"><span>Nome da rede</span><code>${esc(net.name)}</code></div>
      <div class="kv"><span>Senha</span><code>${esc(net.secret)}</code></div>
      <div class="invite-actions">
        <button class="btn btn-secondary" data-action="copy-invite">Copiar convite</button>
      </div>
    </div>`;
}

function renderJoinPanel(): string {
  const invite = state.invite;
  return `
    <section class="panel ${state.tab === 'join' ? 'active' : ''}" data-panel="join">
      <div class="card">
        <h2>Criar uma nova rede</h2>
        <p class="hint">Gera um nome e uma senha fortes automaticamente. Depois é só enviar o convite para o outro computador entrar.</p>
        <button class="btn btn-primary" data-action="create-network">Criar rede</button>
        ${invite ? renderInvite(invite) : ''}
      </div>
      <div class="card">
        <h2>Entrar em uma rede</h2>
        <p class="hint">Informe o nome e a senha usados por quem criou a rede, ou cole um código de convite <code>larp://...</code>.</p>
        <label class="field"><span>Código de convite (opcional)</span>
          <input id="invite-code" type="text" placeholder="larp://join/..." autocomplete="off" value="${esc(state.inviteCode)}" />
        </label>
        <div class="btn-row" style="margin-bottom:10px">
          <button class="btn btn-secondary" data-action="parse-invite">Preencher</button>
        </div>
        <label class="field"><span>Nome da rede</span>
          <input id="join-name" type="text" placeholder="ex.: larp-a1b2c3" autocomplete="off" value="${esc(state.joinName)}" />
        </label>
        <label class="field"><span>Senha da rede</span>
          <input id="join-secret" type="text" placeholder="Senha compartilhada" autocomplete="off" value="${esc(state.joinSecret)}" />
        </label>
        <button class="btn btn-primary" data-action="join-network">Salvar e conectar</button>
      </div>
    </section>`;
}

function renderNetworksPanel(): string {
  const items = state.networks.length
    ? state.networks.map((net) => {
        const active = state.view?.active_network?.id === net.id;
        return `
          <div class="item">
            <div class="item-main">
              <strong>${esc(net.name)}${active ? ' · ativa' : ''}</strong>
              <small>${net.auto_connect ? 'Auto-conectar ligado' : 'Conexão manual'}</small>
            </div>
            <div class="item-actions">
              <button class="icon-btn" data-action="connect" data-id="${esc(net.id)}">${active ? 'Ativa' : 'Conectar'}</button>
              <button class="icon-btn" data-action="show-invite" data-id="${esc(net.id)}" title="Ver convite">Convite</button>
              <button class="icon-btn" data-action="auto-connect" data-id="${esc(net.id)}" title="Alternar auto-conectar">${net.auto_connect ? '★' : '☆'}</button>
              <button class="icon-btn danger" data-action="remove" data-id="${esc(net.id)}" title="Remover">✕</button>
            </div>
          </div>`;
      }).join('')
    : '<div class="empty">Nenhuma rede salva ainda.<br>Crie uma rede ou entre com um convite.</div>';

  return `
    <section class="panel ${state.tab === 'networks' ? 'active' : ''}" data-panel="networks">
      <div class="card">
        <h2>Minhas redes</h2>
        <p class="hint">Suas redes ficam salvas apenas neste computador. Sem conta, sem login.</p>
        <div class="list">${items}</div>
      </div>
    </section>`;
}

function renderStatusPanel(): string {
  const view = state.view;
  const peers = view?.peers ?? [];
  const peerItems = peers.length
    ? peers.map((p) => `
        <div class="item">
          <div class="item-main">
            <strong>${esc(p.hostname || p.ipv4 || 'Dispositivo')}</strong>
            <small>${esc(p.ipv4)} · ${esc(p.cost)} ${p.tunnel_proto ? `· ${esc(p.tunnel_proto)}` : ''}</small>
          </div>
          <small style="color:var(--lime)">${esc(p.lat_ms)} ms</small>
        </div>`).join('')
    : '<div class="empty">Nenhum outro dispositivo conectado<br>nesta rede ainda.</div>';

  const logs = (view?.logs ?? []).slice(-14).join('\n') || 'Sem registros ainda.';

  return `
    <section class="panel ${state.tab === 'status' ? 'active' : ''}" data-panel="status">
      <div class="card">
        <h2>Dispositivos na rede</h2>
        <div class="list">${peerItems}</div>
      </div>
      <div class="card">
        <h2>Nós públicos (descoberta / relay)</h2>
        <p class="hint">Um URI por linha: <code>tcp://host:11010</code>, <code>udp://...</code> ou discovery URL <code>https://...</code>. Necessário quando os dois PCs estão atrás de NAT; também aceita um nó seu.</p>
        <textarea id="nodes-input" spellcheck="false" placeholder="tcp://servidor-comunitario:11010">${esc(state.nodeDraft)}</textarea>
        <div class="btn-row" style="margin-top:8px">
          <button class="btn btn-secondary" data-action="save-nodes">Salvar nós</button>
        </div>
      </div>
      <div class="card">
        <h2>Diagnóstico</h2>
        <p class="hint">${esc(view?.binary_path ?? '')}</p>
        <textarea readonly id="logs-output" style="min-height:100px">${esc(logs)}</textarea>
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
        <button data-action="minimize" title="Minimizar">—</button>
        <button class="close" data-action="close" title="Fechar">✕</button>
      </div>
    </div>
    <div class="shell">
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
          <button class="toggle ${connected ? 'on' : ''}" data-action="toggle-connection"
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
        <button class="${state.tab === 'join' ? 'active' : ''}" data-tab="join">Criar / Entrar</button>
        <button class="${state.tab === 'networks' ? 'active' : ''}" data-tab="networks">Redes (${state.networks.length})</button>
        <button class="${state.tab === 'status' ? 'active' : ''}" data-tab="status">Status</button>
      </div>

      ${renderJoinPanel()}
      ${renderNetworksPanel()}
      ${renderStatusPanel()}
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

function bindEvents(): void {
  app.querySelectorAll<HTMLButtonElement>('[data-tab]').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.tab = btn.dataset.tab as Tab;
      lastSnapshot = '';
      render();
    });
  });

  app.querySelectorAll<HTMLButtonElement>('[data-action]').forEach((btn) => {
    btn.addEventListener('click', () => void handleAction(btn.dataset.action!, btn.dataset.id));
  });

  const bindInput = (id: string, key: 'inviteCode' | 'joinName' | 'joinSecret' | 'nodeDraft') => {
    const el = document.getElementById(id) as HTMLInputElement | HTMLTextAreaElement | null;
    el?.addEventListener('input', () => {
      state[key] = el.value;
    });
  };
  bindInput('invite-code', 'inviteCode');
  bindInput('join-name', 'joinName');
  bindInput('join-secret', 'joinSecret');
  bindInput('nodes-input', 'nodeDraft');
}

async function handleAction(action: string, id?: string): Promise<void> {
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
    case 'create-network': {
      const net = await invoke<Network>('create_network');
      state.invite = net;
      await refresh();
      showToast('Rede criada! Compartilhe o convite com o outro computador.');
      return;
    }
    case 'parse-invite': {
      try {
        const data = await invoke<InviteData>('parse_invite_code', { code: state.inviteCode });
        state.joinName = data.name;
        state.joinSecret = data.secret;
        showToast('Convite preenchido.');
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
    case 'show-invite': {
      const net = state.networks.find((n) => n.id === id);
      if (net) {
        state.invite = net;
        state.tab = 'join';
        render();
      }
      return;
    }
    case 'copy-invite':
      if (state.invite) {
        await copyText(await invoke<string>('get_invite_code', { id: state.invite.id }));
      }
      return;
    case 'auto-connect': {
      const net = state.networks.find((n) => n.id === id);
      if (net) {
        await invoke('set_auto_connect', { id, enabled: !net.auto_connect });
        await refresh();
      }
      return;
    }
    case 'remove':
      if (id) {
        state.networks = await invoke<Network[]>('remove_network', { id });
        if (state.invite?.id === id) state.invite = null;
        await refresh();
        showToast('Rede removida.');
      }
      return;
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

void refresh();
window.setInterval(() => void refresh(), 3000);
