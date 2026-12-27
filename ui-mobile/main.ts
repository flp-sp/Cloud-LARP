import { addPluginListener, invoke, type PluginListener } from '@tauri-apps/api/core';

interface SavedNetwork {
  name: string;
  secret: string;
  invite: string;
}

interface TunConfig {
  instanceIds: string[];
  addresses: string[];
  routes: string[];
  dns: string | null;
  rejected: string[];
}

interface StatusPeer {
  hostname: string;
  ipv4: string;
  cost: string;
  latMs: number | null;
}

interface StatusResponse {
  state: 'disconnected' | 'connecting' | 'connected' | 'error';
  ipv4: string;
  hostname: string;
  peers: StatusPeer[];
  error: string | null;
}

interface InvokeResponse {
  errorMsg?: string;
  granted?: boolean;
}

const APP_ID = 'com.cloudlarp.mobile';

const $ = <T extends HTMLElement>(id: string): T => {
  const el = document.getElementById(id);
  if (!el) throw new Error(`Elemento ausente: ${id}`);
  return el as T;
};

const inviteInput = $<HTMLInputElement>('invite');
const nameInput = $<HTMLInputElement>('name');
const secretInput = $<HTMLInputElement>('secret');
const connectBtn = $<HTMLButtonElement>('connect');
const disconnectBtn = $<HTMLButtonElement>('disconnect');
const fillInviteBtn = $<HTMLButtonElement>('fill-invite');
const messageEl = $<HTMLParagraphElement>('message');
const badgeEl = $<HTMLSpanElement>('status-badge');
const virtualIpEl = $<HTMLSpanElement>('virtual-ip');
const hostnameEl = $<HTMLSpanElement>('hostname');
const peersEl = $<HTMLUListElement>('peers');

let pendingInstanceIds: string[] | null = null;
let pollGeneration = 0;
const listeners: PluginListener[] = [];
let currentState: StatusResponse['state'] = 'disconnected';

function showMessage(text: string, kind: 'error' | 'info' = 'error') {
  messageEl.textContent = text;
  messageEl.className = `message ${kind}`;
  messageEl.hidden = !text;
}

function setBusy(busy: boolean) {
  connectBtn.disabled = busy;
  fillInviteBtn.disabled = busy;
  connectBtn.textContent = busy ? 'Conectando…' : 'Conectar';
}

function renderStatus(status: StatusResponse) {
  currentState = status.state;
  const labels: Record<StatusResponse['state'], string> = {
    disconnected: 'Desconectado',
    connecting: 'Conectando',
    connected: 'Conectado',
    error: 'Erro',
  };
  badgeEl.textContent = labels[status.state] ?? status.state;
  badgeEl.className = `badge ${status.state}`;
  virtualIpEl.textContent = status.ipv4 || '—';
  hostnameEl.textContent = status.ipv4 && status.hostname ? status.hostname : '—';

  peersEl.innerHTML = '';
  if (!status.peers.length) {
    const li = document.createElement('li');
    li.className = 'empty';
    li.textContent = 'Nenhum dispositivo ainda.';
    peersEl.appendChild(li);
  } else {
    for (const peer of status.peers) {
      const li = document.createElement('li');
      const left = document.createElement('div');
      left.className = 'peer-main';
      const name = document.createElement('strong');
      name.textContent = peer.hostname || peer.ipv4 || 'dispositivo';
      const ip = document.createElement('span');
      ip.className = 'peer-ip';
      ip.textContent = peer.ipv4 || '';
      left.append(name, ip);

      const right = document.createElement('div');
      right.className = 'peer-meta';
      const route = document.createElement('span');
      route.className = `route ${peer.cost === 'p2p' ? 'p2p' : 'relay'}`;
      route.textContent = peer.cost || '—';
      right.appendChild(route);
      if (peer.latMs) {
        const lat = document.createElement('span');
        lat.className = 'latency';
        lat.textContent = `${peer.latMs} ms`;
        right.appendChild(lat);
      }
      li.append(left, right);
      peersEl.appendChild(li);
    }
  }

  const connected = status.state === 'connected';
  disconnectBtn.hidden = !connected && status.state !== 'connecting';
  connectBtn.hidden = connected || status.state === 'connecting';
  if (status.state === 'connecting') {
    connectBtn.hidden = false;
    setBusy(true);
  } else if (!connectBtn.hidden) {
    setBusy(false);
  }
  if (status.error) {
    showMessage(status.error, 'error');
  }
}

async function refreshStatus() {
  try {
    const status = await invoke<StatusResponse>('get_status');
    if (currentState === 'disconnected' && pendingInstanceIds && status.state === 'disconnected') {
      return;
    }
    renderStatus(status);
  } catch (error) {
    console.error('status', error);
  }
}

async function prepareVpn() {
  const result = await invoke<InvokeResponse>('plugin:vpnservice|prepare_vpn');
  if (result?.errorMsg) throw new Error(result.errorMsg);
  if (!result?.granted) throw new Error('Permissão de VPN negada.');
}

async function startVpn(config: TunConfig) {
  const request = {
    ipv4Addrs: config.addresses,
    routes: config.routes,
    dns: config.dns ?? undefined,
    mtu: 1300,
    disallowedApplications: [APP_ID],
  };
  let ret = await invoke<InvokeResponse>('plugin:vpnservice|start_vpn', request);
  if (ret?.errorMsg === 'need_prepare') {
    await prepareVpn();
    ret = await invoke<InvokeResponse>('plugin:vpnservice|start_vpn', request);
  }
  if (ret?.errorMsg) throw new Error(ret.errorMsg);
}

async function handleVpnStart(payload: { fd?: number }) {
  if (!pendingInstanceIds || typeof payload?.fd !== 'number') return;
  const ids = pendingInstanceIds;
  try {
    const config = await invoke<TunConfig>('set_tun_fd', { fd: payload.fd, instanceIds: ids });
    if (config.rejected?.length) {
      showMessage(config.rejected.join('\n'), 'error');
    }
    pendingInstanceIds = null;
    showMessage('');
    await refreshStatus();
  } catch (error) {
    pendingInstanceIds = null;
    showMessage(`Falha ao anexar a VPN: ${String(error)}`);
    await invoke('disconnect').catch(() => undefined);
  }
}

async function handleVpnStop() {
  if (currentState === 'connected' || currentState === 'connecting') {
    await invoke('set_tun_fd', { fd: 0, instanceIds: null }).catch(() => undefined);
    await refreshStatus();
  }
}

async function registerListeners() {
  try {
    listeners.push(
      await addPluginListener('vpnservice', 'vpn_service_start', (payload) => {
        void handleVpnStart(payload as { fd?: number });
      }),
    );
    listeners.push(
      await addPluginListener('vpnservice', 'vpn_service_stop', () => {
        void handleVpnStop();
      }),
    );
    listeners.push(
      await addPluginListener('vpnservice', 'vpn_service_error', (payload) => {
        const data = payload as { error?: string };
        showMessage(data?.error || 'Falha ao iniciar a VPN.');
        pendingInstanceIds = null;
        void invoke('disconnect').catch(() => undefined);
      }),
    );
  } catch (error) {
    console.error('listeners', error);
  }
}

function sleep(ms: number) {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

async function connect() {
  if (currentState === 'connecting') return;
  const name = nameInput.value.trim();
  const secret = secretInput.value.trim();
  if (!name || !secret) {
    showMessage('Informe o nome da rede e a senha.');
    return;
  }
  showMessage('');
  setBusy(true);
  badgeEl.textContent = 'Conectando';
  badgeEl.className = 'badge connecting';
  connectBtn.hidden = false;
  disconnectBtn.hidden = true;
  const generation = ++pollGeneration;

  try {
    const instanceId = await invoke<string>('connect', { name, secret });
    if (generation !== pollGeneration) return;
    pendingInstanceIds = [instanceId];

    let tunConfig: TunConfig | null = null;
    for (let attempt = 0; attempt < 60; attempt++) {
      if (generation !== pollGeneration) return;
      try {
        const config = await invoke<TunConfig>('get_mobile_tun_config', {
          instanceIds: [instanceId],
        });
        if (config.addresses.length > 0 && config.routes.length > 0) {
          tunConfig = config;
          break;
        }
      } catch {
        // Instância ainda subindo ou aguardando DHCP.
      }
      await sleep(1000);
    }
    if (!tunConfig) {
      throw new Error('Tempo esgotado aguardando o IP virtual da rede.');
    }
    if (generation !== pollGeneration) return;

    await startVpn(tunConfig);
    showMessage('Aguardando confirmação da VPN…', 'info');
    // O evento vpn_service_start entrega o fd e conclui o attach.
    for (let attempt = 0; attempt < 10; attempt++) {
      if (generation !== pollGeneration) return;
      if (!pendingInstanceIds) return;
      await sleep(500);
    }
    if (pendingInstanceIds) {
      throw new Error('A VPN não confirmou a criação da interface.');
    }
  } catch (error) {
    pendingInstanceIds = null;
    if (generation === pollGeneration) {
      setBusy(false);
      showMessage(String(error instanceof Error ? error.message : error));
      badgeEl.textContent = 'Erro';
      badgeEl.className = 'badge error';
      connectBtn.hidden = false;
      disconnectBtn.hidden = true;
      await invoke('disconnect').catch(() => undefined);
    }
  }
}

async function disconnect() {
  pollGeneration++;
  pendingInstanceIds = null;
  showMessage('');
  try {
    await invoke('disconnect');
  } catch (error) {
    console.error('disconnect', error);
  }
  await refreshStatus();
  await refreshStatus();
}

function fillFromInvite() {
  const value = inviteInput.value.trim();
  if (!value) {
    showMessage('Cole um convite larp://join/… primeiro.');
    return;
  }
  invoke<{ name: string; secret: string }>('parse_invite_command', { input: value })
    .then((data) => {
      nameInput.value = data.name;
      secretInput.value = data.secret;
      showMessage('');
    })
    .catch((error) => showMessage(String(error)));
}

async function init() {
  fillInviteBtn.addEventListener('click', fillFromInvite);
  connectBtn.addEventListener('click', () => void connect());
  disconnectBtn.addEventListener('click', () => void disconnect());

  try {
    const saved = await invoke<SavedNetwork | null>('get_saved_network');
    if (saved) {
      nameInput.value = saved.name;
      secretInput.value = saved.secret;
    }
  } catch (error) {
    console.error('saved', error);
  }
  await registerListeners();
  await refreshStatus();
  window.setInterval(() => {
    if (document.visibilityState === 'visible') void refreshStatus();
  }, 1500);
}

void init();

export { listeners };
