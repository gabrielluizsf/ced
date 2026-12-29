/// <reference path="../ced.d.ts" />
// Extensão Docker do Ced: containers (rodando e parados), imagens, logs. Atualiza sozinha a cada 3 s.

interface Ctr { id: string; name: string; image: string; state: string; status: string; ports: string }
interface Img { id: string; repo: string; tag: string; size: string; created: string }
interface Stat { cpu: string; mem: string }

const D = {
  tab: 'containers' as 'containers' | 'images',
  ok: false, loaded: false, busy: false, turn: 0, error: '', daemon: '', pending: '',
  containers: [] as Ctr[], images: [] as Img[], stats: {} as { [name: string]: Stat },
  logFor: '', logs: '',
};

const t = ced.i18n.t;

function lines(out: string): any[] {
  const v: any[] = [];
  for (const l of out.split('\n')) { if (l.trim() === '') continue; try { v.push(JSON.parse(l)); } catch (_) { /* linha que não é JSON */ } }
  return v;
}

/** Com --link, o Docker lista também os apelidos ("outro/nome"). */
function ownName(names: string): string { return names.split(',').filter(n => n.indexOf('/') < 0)[0] || names; }

/** `nginx` é o mesmo que `nginx:latest`. */
function fullRef(image: string): string { return image.indexOf('@') >= 0 || image.split('/').pop()!.indexOf(':') >= 0 ? image : image + ':latest'; }

const MAX_LOG = 100000;
/** Sem os códigos de cor do terminal, e só o fim quando é enorme. */
function cleanLog(text: string): string {
  const v = text.replace(/\x1b\[[0-9;?]*[ -\/]*[@-~]/g, '').replace(/\r/g, '').trim();
  return v.length > MAX_LOG ? '…' + v.slice(-MAX_LOG) : v;
}

function whyNot(stderr: string): string {
  if (/permission denied/i.test(stderr)) return t('Your user has no permission to use Docker (on Linux, add it to the docker group and log in again).');
  if (/cannot connect|failed to connect|daemon/i.test(stderr)) return t('The Docker service is not running.');
  return stderr.trim() || t('Docker unavailable.');
}

async function loadLogs(): Promise<void> {
  const name = D.logFor;
  if (!name) return;
  const lg = await ced.exec('docker', ['logs', '--tail', '200', name]);
  // o usuário pode ter aberto outro enquanto isso
  if (D.logFor === name) { D.logs = cleanLog(lg.stdout + lg.stderr); ced.ui.refresh(); }
}

/** `now`: o usuário acabou de mudar algo; a leitura em andamento, já velha, é abandonada. */
async function load(now?: boolean): Promise<void> {
  if (D.busy && now !== true) return;
  const turn = ++D.turn;
  const old = () => turn !== D.turn;
  D.busy = true;
  try {
    if (!ced.workspace.root) { D.ok = false; D.daemon = t('Open a folder to use Docker.'); return; }
    const ps = await ced.exec('docker', ['ps', '-a', '--format', '{{json .}}']);
    if (old()) return;
    D.ok = ps.ok;
    if (!ps.ok) { D.daemon = whyNot(ps.stderr); return; }
    D.containers = lines(ps.stdout).map(o => ({ id: o.ID, name: ownName(o.Names), image: o.Image, state: o.State, status: o.Status, ports: o.Ports || '' }));
    // a lista já aparece: o consumo demora uns 2 s para ser medido
    if (D.loaded) ced.ui.refresh();
    const jobs: Promise<void>[] = [loadLogs()];
    if (now === true || !D.loaded || D.tab === 'images' || turn % 10 === 0) jobs.push(ced.exec('docker', ['images', '--format', '{{json .}}']).then(im => {
      if (!old() && im.ok) D.images = lines(im.stdout).map(o => ({ id: o.ID, repo: o.Repository, tag: o.Tag, size: o.Size, created: o.CreatedSince }));
    }));
    if (D.containers.some(c => c.state === 'running')) jobs.push(ced.exec('docker', ['stats', '--no-stream', '--format', '{{json .}}']).then(st => {
      if (old()) return;
      D.stats = {};
      for (const o of lines(st.stdout)) D.stats[o.Name] = { cpu: o.CPUPerc, mem: String(o.MemUsage).split(' / ')[0] };
    }));
    await Promise.all(jobs);
  } catch (e) {
    if (!old()) { D.ok = false; D.daemon = String((e as Error).message || e); }
  } finally {
    if (!old()) { D.busy = false; D.loaded = true; ced.ui.refresh(); }
  }
}

async function run(label: string, ...args: string[]): Promise<void> {
  D.pending = label; D.error = ''; ced.ui.refresh();
  try {
    const r = await ced.exec('docker', args);
    if (!r.ok) { D.error = (r.stderr || r.stdout).trim() || t('{label} failed', { label }); ced.status('Docker: ' + t('{label} failed', { label })); }
    else {
      ced.status('Docker: ' + label);
      if (args[0] === 'rm' && D.logFor === args[1]) { D.logFor = ''; D.logs = ''; }
    }
  } finally { D.pending = ''; }
  await load(true);
}

function ctrItem(c: Ctr): Node {
  const up = c.state === 'running';
  const st = D.stats[c.name];
  const badges: Node[] = [];
  if (up && st) { badges.push(ced.chip('CPU ' + st.cpu, { color: 'accent' })); badges.push(ced.chip(st.mem, { color: 'purple' })); }
  const acts: Action[] = c.state === 'paused'
    ? [{ icon: 'play', action: 'unpause', payload: c.name, tip: t('Resume') }, { icon: 'stop', action: 'stop', payload: c.name, tip: t('Stop') }]
    : up || c.state === 'restarting'
    ? [{ icon: 'stop', action: 'stop', payload: c.name, tip: t('Stop') }, { icon: 'rotate-cw', action: 'restart', payload: c.name, tip: t('Restart') }]
    : [{ icon: 'play', action: 'start', payload: c.name, tip: t('Start') }, { icon: 'trash', action: 'rm', payload: c.name, tip: t('Remove'), kind: 'danger', confirm: t('Remove the container «{name}»?', { name: c.name }) }];
  acts.unshift({ icon: 'file-text', action: 'logs', payload: c.name, tip: t('View logs') });
  return ced.item({
    title: c.name, detail: c.image, subtitle: c.status + (c.ports ? ' · ' + c.ports : ''), badges, actions: acts,
    lead: { kind: 'dot', color: up ? 'ok' : (c.state === 'exited' ? 'dim' : 'warn'), line: 'none' },
    selected: D.logFor === c.name, action: 'logs', payload: c.name,
  });
}

function containersView(): Node[] {
  const up = D.containers.filter(c => c.state === 'running');
  const down = D.containers.filter(c => c.state !== 'running');
  const v: Node[] = [];
  v.push(ced.section('running', t('Running'), up.map(ctrItem), { count: up.length }));
  v.push(ced.section('stopped', t('Stopped'), down.map(ctrItem), { count: down.length, open: up.length === 0 || down.length < 6 }));
  if (D.logFor) {
    v.push(ced.section('logs', 'Logs · ' + D.logFor, [ced.code(D.logs || t('(no output)'), 220)], { actions: [{ icon: 'x', action: 'closeLogs', tip: t('Close logs') }] }));
  }
  return v;
}

function imagesView(): Node[] {
  const used: { [k: string]: boolean } = {};
  for (const c of D.containers) used[fullRef(c.image)] = true;
  // um container criado pelo identificador da imagem mostra só ele
  const inUse = (i: Img, ref: string) => used[ref] || used[fullRef(i.id)];
  return [ced.section('images', t('Images'), D.images.map(i => {
    const ref = i.tag && i.tag !== '<none>' ? i.repo + ':' + i.tag : i.id;
    return ced.item({
      title: i.repo === '<none>' ? i.id : i.repo, detail: i.tag === '<none>' ? '' : i.tag, subtitle: i.size + ' · ' + i.created,
      lead: { kind: 'icon', icon: 'layers', color: inUse(i, ref) ? 'ok' : 'dim' },
      badges: inUse(i, ref) ? [ced.chip(t('in use'), { color: 'ok' })] : [],
      actions: [{ icon: 'trash', action: 'rmi', payload: ref, tip: t('Remove image'), kind: 'danger', confirm: t('Remove the image «{name}»?', { name: ref }) }],
    });
  }), { count: D.images.length })];
}

function render(): Node {
  if (!D.loaded) return ced.col([ced.spacer(30), ced.spinner(t('Querying Docker…'))]);
  if (!D.ok) return ced.col([ced.spacer(24), ced.text(D.daemon || t('Docker unavailable.'), 'err'), ced.text(ced.workspace.root ? t('Install/open Docker and this panel updates by itself.') : '', 'dim')]);
  const running = D.containers.filter(c => c.state === 'running').length;
  const head: Node[] = [ced.chip(t('{n} running', { n: running }), { icon: 'box', color: running ? 'ok' : 'dim' }), ced.chip(t('{n} containers', { n: D.containers.length }), { color: 'dim' }), ced.chip(t('{n} images', { n: D.images.length }), { color: 'dim' })];
  head.push(ced.right([D.pending ? ced.spinner(D.pending) : ced.text('', 'dim')]));
  const tabs = ced.tabs([
    { id: 'containers', icon: 'box', tip: t('Containers'), badge: running ? String(running) : undefined },
    { id: 'images', icon: 'layers', tip: t('Images') },
  ], D.tab, 'tab');
  const body: Node[] = [];
  if (D.error) body.push(ced.row([ced.text(D.error, 'err'), ced.right([ced.ibtn('x', 'dismiss', { tip: t('Close') })])]));
  body.push(...(D.tab === 'containers' ? containersView() : imagesView()));
  return ced.col([ced.row(head), tabs, ced.scroll(body, 'fill')], { gap: 6 });
}

ced.ui.registerPanel({
  id: 'main', title: 'Docker', get tooltip() { return t('Docker — containers and images'); }, icon: 'icon.svg', refreshMs: 3000,
  render, onOpen: () => load(), onTick: () => load(), onFsChange: () => { /* arquivos do projeto não mudam o Docker */ },
  actions: {
    tab: (p: { tab: string }) => { D.tab = p.tab as typeof D.tab; ced.ui.refresh(); if (D.tab === 'images') return load(true); },
    dismiss: () => { D.error = ''; ced.ui.refresh(); },
    start: (n: string) => run(t('{name} started', { name: n }), 'start', n),
    unpause: (n: string) => run(t('{name} resumed', { name: n }), 'unpause', n),
    stop: (n: string) => run(t('{name} stopped', { name: n }), 'stop', n),
    restart: (n: string) => run(t('{name} restarted', { name: n }), 'restart', n),
    rm: (n: string) => run(t('{name} removed', { name: n }), 'rm', n),
    rmi: (r: string) => run(t('image removed'), 'rmi', r),
    logs: async (n: string) => { D.logFor = n; D.logs = t('loading…'); ced.ui.refresh(); await loadLogs(); },
    closeLogs: () => { D.logFor = ''; D.logs = ''; ced.ui.refresh(); },
  },
});
