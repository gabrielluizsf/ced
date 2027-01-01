/// <reference path="../ced.d.ts" />
// Extensão Agents do Ced: grafo ao vivo dos agentes do Claude Code, do Codex e do OpenCode. Lê os registros; só age quando o usuário clica em Continue.

type Tab = 'activity' | 'messages' | 'commands';
type Shelf = 'open' | 'done' | 'rejected';
type Provider = Agent['provider'];

const A = {
  provider: '' as Provider | '',
  /** Projeto escolhido em cada provedor. */
  project: {} as { [provider: string]: string },
  tab: 'activity' as Tab,
  selected: '',
  link: null as { from: string; to: string } | null,
  /** Alguém trabalhando na tela: os tempos precisam andar. */
  busy: false,
  /** Tarefas abertas ou fechadas pelo usuário. */
  shelf: 'open' as Shelf,
  tasks: {} as { [id: string]: boolean },
  /** Conversas que o usuário mandou continuar e quando: demora um pouco até aparecerem abertas. */
  resumed: {} as { [id: string]: number },
  /** Início da última tarefa já mostrada: uma nova leva ao projeto dela. */
  begun: 0,
  /** Agente que está ganhando nome e os nomes dados agora há pouco, até a próxima leitura trazê-los. */
  naming: '',
  names: {} as { [id: string]: string },
  /** Nome automático de cada agente já visto: não muda enquanto o Ced estiver aberto. */
  given: {} as { [id: string]: string },
  /** Acontecimento aberto: "dono:seq". */
  open: '',
};

const t = ced.i18n.t;
const PROVIDERS: { id: Provider; name: string }[] = [{ id: 'claude', name: 'Claude' }, { id: 'codex', name: 'Codex' }, { id: 'opencode', name: 'OpenCode' }];
const SHOWN = 120;
const RECENT = 12000;

function stateName(a: Agent): string {
  if (a.state === 'working') return t('working');
  if (a.state === 'waiting') return t('waiting for you');
  if (a.state === 'done') return a.parent ? t('finished') : t('closed');
  return t('stopped');
}
const COLOR: { [state: string]: Color } = { working: 'accent', waiting: 'warn', done: 'accent2', stopped: 'dim' };

function span(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return s + 's';
  const m = Math.floor(s / 60);
  return m < 60 ? m + 'm ' + (s % 60) + 's' : Math.floor(m / 60) + 'h ' + (m % 60) + 'm';
}
function clock(at: number): string {
  const d = new Date(at);
  const two = (n: number) => (n < 10 ? '0' : '') + n;
  return two(d.getHours()) + ':' + two(d.getMinutes()) + ':' + two(d.getSeconds());
}
function tokens(n: number): string { return n >= 1000 ? Math.round(n / 1000) + 'k' : String(n); }
const NAMES = ['Orion', 'Luna', 'Atlas', 'Aurora', 'Apollo', 'Stella', 'Phoenix', 'Athena', 'Altair', 'Lyra', 'Draco', 'Selene', 'Sirius', 'Iris', 'Titan', 'Vega',
  'Perseus', 'Electra', 'Castor', 'Celeste', 'Helios', 'Andromeda', 'Rigel', 'Calypso', 'Cosmo', 'Nova', 'Leonis', 'Cassiopeia', 'Zenith', 'Maia', 'Pollux', 'Astra'];

/** Dá um nome a quem ainda não tem, dos mais antigos para os mais novos, sem repetir no projeto. O ponto de partida vem do id: ao reabrir, tende a ser o mesmo. */
function christen(agents: Agent[]): void {
  const used: { [name: string]: boolean } = {};
  for (const a of agents) { if (a.name) used[a.name] = true; if (A.given[a.id]) used[A.given[a.id]] = true; }
  for (const a of agents.filter(x => !A.given[x.id]).sort((x, y) => x.started - y.started || (x.id < y.id ? -1 : 1))) {
    let h = 7;
    for (let i = 0; i < a.id.length; i++) h = (h * 31 + a.id.charCodeAt(i)) % 1000003;
    let k = 0;
    const pick = () => NAMES[(h + k) % NAMES.length] + (k < NAMES.length ? '' : ' ' + (Math.floor(k / NAMES.length) + 1));
    while (used[pick()]) k++;
    A.given[a.id] = pick();
    used[A.given[a.id]] = true;
  }
}
function called(a: Agent): string { const n = A.names[a.id]; return (n === undefined ? a.name : n) || A.given[a.id] || a.title; }
function model(a: Agent): string { return a.model.replace(/^claude-/, ''); }
function folder(p: string): string { const v = p.split(/[\\/]/).filter(x => x !== ''); return v.length ? v[v.length - 1] : ''; }

const TOOL_ICON: { [name: string]: string } = {
  Bash: 'terminal', Read: 'file-text', Write: 'edit', Edit: 'edit', NotebookEdit: 'edit', Agent: 'robot', Task: 'robot',
  shell: 'terminal', execute: 'terminal', read: 'file-text', write: 'edit', edit: 'edit', subagent: 'robot', task: 'robot', grep: 'search', glob: 'search',
  websearch: 'search', webfetch: 'download', skill: 'package', WebSearch: 'search', WebFetch: 'download', ToolSearch: 'search', Grep: 'search', Glob: 'search', Skill: 'package',
};

/** Aparência de um acontecimento: ícone, cor e nome. */
function look(e: AgentEvent): { icon: string; color: Color; name: string } {
  switch (e.kind) {
    case 'user': return { icon: 'message', color: 'fg', name: t('You') };
    case 'say': return { icon: 'message', color: 'blue', name: t('Said') };
    case 'message': return { icon: 'message', color: 'purple', name: t('Message') };
    case 'report': return { icon: 'check', color: 'accent2', name: t('Report') };
    case 'notice': return { icon: 'info', color: 'dim', name: t('Notice') };
  }
  const color: Color = e.running ? 'accent' : e.ok === false ? 'err' : 'dim';
  return { icon: TOOL_ICON[e.tool] || 'box', color, name: e.tool };
}

/** Nome da pasta; com duas iguais no mesmo provedor, mostra também a de cima. */
function label(p: AgentProject, all: AgentProject[]): string {
  const name = folder(p.path);
  if (!all.some(q => q !== p && folder(q.path) === name)) return name || '?';
  return p.path.split(/[\\/]/).filter(x => x !== '').slice(-2).join('/');
}

function count(name: string, working: number): string { return working ? name + '  • ' + working : name; }

const SHELL = ['Bash', 'shell', 'execute'];
function isShell(tool: string): boolean { return SHELL.indexOf(tool) >= 0; }

function doing(a: Agent): string {
  if (a.now) return isShell(a.now.tool) ? '$ ' + a.now.text : a.now.tool + ' ' + a.now.title;
  return a.state === 'working' ? t('thinking…') : stateName(a);
}

function createdBy(a: Agent, names: { [id: string]: string }): string { return a.parent ? t('Created by {name}', { name: names[a.parent] || '?' }) : ''; }

function graph(agents: Agent[], links: AgentLink[], names: { [id: string]: string }): Node {
  const now = Date.now();
  const nodes: GraphNode[] = agents.map(a => ({
    id: a.id, parent: a.parent, title: called(a) + ' · ' + a.title, subtitle: doing(a),
    caption: [createdBy(a, names), a.role, model(a), a.effort].filter(x => x !== '').join(' · '),
    color: COLOR[a.state], pulse: a.state === 'working', dim: a.state === 'stopped' || !a.live,
  }));
  // uma ligação por par, com o número de mensagens trocadas nos dois sentidos
  const count: { [pair: string]: number } = {};
  const last: { [pair: string]: number } = {};
  const pairOf = (x: string, y: string) => (x < y ? x + '|' + y : y + '|' + x);
  for (const l of links) { const k = pairOf(l.from, l.to); count[k] = (count[k] || 0) + 1; last[k] = Math.max(last[k] || 0, l.at); }
  const done: { [pair: string]: boolean } = {};
  const edges: any[] = [];
  const add = (from: string, to: string, dashed: boolean, busy: boolean, color: Color) => {
    const k = pairOf(from, to);
    if (done[k]) return;
    done[k] = true;
    const s = A.link;
    edges.push({ from, to, dashed, color, pulse: busy || now - (last[k] || 0) < RECENT, label: count[k] ? '✉ ' + count[k] : '', selected: s !== null && pairOf(s.from, s.to) === k });
  };
  for (const a of agents) if (a.parent) add(a.parent, a.id, false, a.state === 'working', COLOR[a.state]);
  for (const l of links) add(l.from, l.to, true, false, 'purple');
  return ced.graph('agents', { nodes, edges, selected: A.selected, action: 'select', edgeAction: 'link' });
}

/** Linha de um acontecimento; aberta, mostra o conteúdo e a saída. */
function row(owner: string, e: AgentEvent, title?: string): Node[] {
  const v = look(e);
  const key = owner + ':' + e.seq;
  const open = A.open === key;
  const main = title || (e.kind === 'tool' ? e.title : e.title || e.text);
  const time = e.running ? t('running for {time}', { time: span(Date.now() - e.at) }) : e.ms !== null && e.kind === 'tool' ? span(e.ms) : '';
  const out: Node[] = [ced.item({
    title: main || v.name, subtitle: [clock(e.at), v.name, time].filter(x => x !== '').join('  ·  '),
    lead: { kind: 'icon', icon: v.icon, color: v.color }, selected: open, action: 'open', payload: { key },
    badges: e.ok === false ? [ced.badge(t('failed'), 'err')] : [],
  })];
  if (!open) return out;
  const full = ced.agents.event(owner, e.seq);
  if (!full) return out;
  if (full.text) { out.push(ced.text(e.kind === 'tool' ? (isShell(e.tool) ? t('COMMAND') : t('REQUEST')) : t('TEXT'), 'small')); out.push(ced.code(full.text, height(full.text))); }
  if (full.result) { out.push(ced.text(t('OUTPUT'), 'small')); out.push(ced.code(full.result, height(full.result))); }
  out.push(ced.spacer(6));
  return out;
}
function height(text: string): number { return Math.min(320, 26 + 17 * Math.max(text.split('\n').length, Math.ceil(text.length / 60))); }

function list(rows: Node[][], none: string): Node {
  if (!rows.length) return ced.text(none, 'dim');
  const flat: Node[] = [];
  for (const r of rows.slice(0, SHOWN)) for (const n of r) flat.push(n);
  return ced.scroll(flat, 'fill');
}

/** Mensagens com quem falou com quem, a mais recente primeiro. */
function messages(links: AgentLink[], names: { [id: string]: string }): Node[][] {
  return links.slice().reverse().map(l => {
    const r = row(l.owner, l);
    r.unshift(ced.text((names[l.from] || '?') + '  »  ' + (names[l.to] || '?'), 'small'));
    return r;
  });
}

/** Botões de uma conversa fechada: continuar de onde parou ou dar por acabada. */
function again(root: Agent | undefined): Node[] {
  if (!root || root.live) return [];
  if (Date.now() - (A.resumed[root.id] || 0) < 20000) return [ced.spinner(t('Opening in the terminal…'))];
  return [ced.row([
    ced.ibtn('play', 'resume', { label: t('Continue'), kind: 'primary', payload: { id: root.id }, tip: t('Continue this conversation from where it stopped, in a terminal') }),
    ced.ibtn('check', 'finish', { label: t('Finished'), payload: { id: root.id }, tip: t('This work is over: take it out of the list') }),
  ])];
}

/** Botão que tira do painel um subagente que já acabou. */
function over(a: Agent): Node[] {
  if (!a.parent || a.state === 'working') return [];
  return [ced.ibtn('check', 'finish', { payload: { id: a.id }, tip: t('This work is over: take it out of the list') })];
}

/** O título da conversa ou, ao trocar o nome do robô, o campo para isso. */
function naming(a: Agent): Node[] {
  if (A.naming === a.id) return [ced.row([
    ced.input('robot', { hint: A.given[a.id], action: 'saveName', width: 230 }),
    ced.ibtn('check', 'saveName', { kind: 'primary', tip: t('Save the name (empty goes back to the automatic one)') }),
    ced.ibtn('x', 'cancelName', { tip: t('Cancel') }),
  ])];
  return [ced.text(a.title, 'dim')];
}

function inspectAgent(a: Agent, agents: Agent[], links: AgentLink[], names: { [id: string]: string }): Node {
  const mine = links.filter(l => l.from === a.id || l.to === a.id);
  const events = ced.agents.events(a.id, SHOWN).reverse();
  const commands = events.filter(e => e.kind === 'tool');
  const body = A.tab === 'messages' ? list(messages(mine, names), t('No messages yet.'))
    : A.tab === 'commands' ? list(commands.map(e => row(a.id, e)), t('No commands yet.'))
    : list(events.map(e => row(a.id, e)), t('Nothing happened yet.'));
  const end = a.state === 'working' ? Date.now() : a.updated;
  const top: Node[] = [
    ced.row([ced.text(called(a), 'title'), ced.right([...over(a), ced.ibtn('edit', 'rename', { payload: { id: a.id }, tip: t('Name this robot') }), ced.ibtn('x', 'clear', { tip: t('Close details') })])]),
    ...naming(a),
    ced.row([
      ced.chip(stateName(a), { color: COLOR[a.state] }),
      ced.chip(model(a) || '?', { color: 'blue' }),
      ced.chip(span(end - a.started), { icon: 'history' }),
      ced.chip(t('{n} tools', { n: a.tools }), { icon: 'terminal' }),
      ced.chip(t('{n} tokens in context', { n: tokens(a.context) }), { icon: 'layers' }),
    ], { wrap: true }),
  ];
  for (const n of again(agents.filter(x => x.id === a.session && !x.parent)[0])) top.push(n);
  if (a.parent) top.push(ced.text(createdBy(a, names), 'dim'));
  if (a.now) {
    const full = ced.agents.event(a.id, a.now.seq);
    top.push(ced.text(t('RUNNING NOW · {tool} · {time}', { tool: a.now.tool, time: span(Date.now() - a.now.at) }), 'accent'));
    top.push(ced.code((full && full.text) || a.now.title, 74));
  }
  top.push(ced.tabs([
    { id: 'activity', label: t('Activity') },
    { id: 'messages', label: t('Messages') + (mine.length ? ' ' + mine.length : '') },
    { id: 'commands', label: t('Commands') + (a.tools ? ' ' + a.tools : '') },
  ], A.tab, 'tab'));
  top.push(body);
  return ced.col(top, { gap: 6 });
}

function inspectLink(from: string, to: string, links: AgentLink[], names: { [id: string]: string }): Node {
  const both = links.filter(l => (l.from === from && l.to === to) || (l.from === to && l.to === from));
  return ced.col([
    ced.row([ced.text(t('Conversation'), 'title'), ced.right([ced.ibtn('x', 'clear', { tip: t('Close details') })])]),
    ced.text((names[from] || '?') + '  «»  ' + (names[to] || '?'), 'dim'),
    list(messages(both, names), t('No messages yet.')),
  ], { gap: 6 });
}

const STEP: { [state: string]: Color } = { running: 'accent', done: 'ok', failed: 'err', todo: 'dim' };

function current(k: AgentTask): TaskStep | undefined { return k.steps.filter(s => s.state === 'running')[0]; }
function sameProject(k: AgentTask, path: string): boolean { return k.path === path || k.project === folder(path); }

/** Tempo de um passo: o que levou, o que está levando contra o previsto, ou a previsão. */
function stepTime(s: TaskStep): string {
  if (s.state === 'done') return s.start ? span(s.end - s.start) : '';
  if (s.state === 'failed') return t('failed');
  if (s.you) return t('waiting for you');
  if (s.state === 'todo') return s.expect ? '~' + span(s.expect * 1000) : '';
  const ran = Date.now() - s.start;
  if (!s.expect) return span(ran);
  return ran > s.expect * 1000 ? t('{time}, late (expected ~{expected})', { time: span(ran), expected: span(s.expect * 1000) }) : t('{time} of ~{expected}', { time: span(ran), expected: span(s.expect * 1000) });
}

function shelf(k: AgentTask): Shelf { return k.rejected ? 'rejected' : k.steps.every(s => s.state === 'done') ? 'done' : 'open'; }

function taskView(k: AgentTask, agents: Agent[]): Node[] {
  const now = current(k);
  const done = k.steps.filter(s => s.state === 'done').length;
  const failed = k.steps.some(s => s.state === 'failed');
  const open = A.tasks[k.id] === undefined ? !!now : A.tasks[k.id];
  const nodes: Node[] = [ced.item({
    title: k.title || k.id, subtitle: (now ? now.name : failed ? t('failed') : done === k.steps.length ? t('finished') : t('waiting')) + ' · ' + clock(k.begun),
    lead: { kind: 'icon', icon: open ? 'chevron-down' : 'chevron-right', color: now ? 'accent' : 'dim' }, badges: [{ text: done + '/' + k.steps.length, color: failed ? 'err' : now ? 'accent' : 'ok' }],
    action: 'task', payload: { id: k.id, open: !open },
    actions: [k.rejected ? { icon: 'undo', action: 'reject', payload: { id: k.id, rejected: false }, tip: t('Take out of Rejected') } : { icon: 'x', action: 'reject', payload: { id: k.id, rejected: true }, tip: t('Move to Rejected') }],
  })];
  if (!open) return nodes;
  // só o que ficou pela metade pode continuar
  if (shelf(k) === 'open') for (const n of again(agents.filter(a => a.id === k.session && !a.parent)[0])) nodes.push(n);
  k.steps.forEach((s, i) => {
    const late = s.state === 'running' && !s.you && s.expect > 0 && Date.now() - s.start > s.expect * 1000;
    nodes.push(ced.item({
      title: s.name, detail: stepTime(s), subtitle: s.note || undefined, dim: s.state === 'todo',
      lead: { kind: 'dot', color: late ? 'warn' : STEP[s.state], line: k.steps.length === 1 ? undefined : i === 0 ? 'bottom' : i === k.steps.length - 1 ? 'top' : 'both' },
    }));
  });
  if (k.image) nodes.push(ced.taskImage(k.id, k.image, { source: k.source, height: 200 }));
  return nodes;
}

/** Sem seleção: o que cada agente está fazendo e as últimas mensagens. */
function overview(tasks: AgentTask[], agents: Agent[], links: AgentLink[], names: { [id: string]: string }): Node {
  const busy = agents.filter(a => a.state === 'working');
  const children: Node[] = [ced.text(t('Overview'), 'title'), ced.text(t('Click an agent or a line of the graph to inspect it.'), 'dim')];
  if (tasks.length) {
    const rows: Node[] = [];
    const on = (s: Shelf) => tasks.filter(k => shelf(k) === s);
    const name = (s: Shelf, text: string) => ({ id: s, label: text + (on(s).length ? ' ' + on(s).length : '') });
    rows.push(ced.tabs([name('open', t('Open')), name('done', t('Finished')), name('rejected', t('Rejected'))], A.shelf, 'shelf', { scroll: true }));
    if (!on(A.shelf).length) rows.push(ced.text(t('Nothing here.'), 'dim'));
    for (const k of on(A.shelf).slice(0, 20)) for (const n of taskView(k, agents)) rows.push(n);
    children.push(ced.section('tasks', t('Tasks'), rows, { count: tasks.length }));
  }
  children.push(ced.section('busy', t('Working now'), busy.length ? busy.map(a => ced.item({
    title: called(a), detail: a.title, subtitle: doing(a), lead: { kind: 'icon', icon: 'robot', color: COLOR[a.state] }, action: 'select', payload: { id: a.id },
  })) : [ced.text(t('Nobody is working.'), 'dim')], { count: busy.length }));
  const talk: Node[] = [];
  for (const r of messages(links, names).slice(0, 30)) for (const n of r) talk.push(n);
  children.push(ced.section('talk', t('Latest messages'), talk.length ? talk : [ced.text(t('No messages yet.'), 'dim')], { count: links.length }));
  return ced.scroll(children, 'fill');
}

function clear(): void { A.naming = ''; A.link = null; A.selected = ''; A.open = ''; ced.ui.refresh(); }

ced.ui.registerPanel({
  id: 'main', title: 'Agents', get tooltip() { return t('AI agents: Claude, Codex and OpenCode'); }, icon: 'icon.svg', place: 'tab', refreshMs: 1000,
  render() {
    const data = ced.agents.projects();
    if (!data.ready) return ced.col([ced.spacer(10), ced.spinner(t('Reading the agents…'))]);
    // começa por quem está em uso; depois só o usuário troca
    if (!A.provider) A.provider = data.projects.length ? data.projects[0].provider : 'claude';
    // uma tarefa nova leva ao projeto dela, a não ser que você esteja inspecionando algo
    const all = ced.agents.tasks();
    const newest = all.reduce((m, k) => (k.begun > m.begun ? k : m), { begun: 0 } as AgentTask);
    if (newest.begun > A.begun) {
      A.begun = newest.begun;
      A.shelf = 'open';
      const at = data.projects.filter(p => sameProject(newest, p.path))[0];
      if (at && !A.selected && !A.link) { A.provider = at.provider; A.project[at.provider] = at.path; }
    }
    const provider = A.provider;
    const list = data.projects.filter(p => p.provider === provider);
    if (!list.some(p => p.path === A.project[provider])) A.project[provider] = list.length ? list[0].path : '';
    const { agents, links } = ced.agents.list(provider, A.project[provider]);
    christen(agents);
    const names: { [id: string]: string } = {};
    const here: { [id: string]: boolean } = {};
    for (const a of agents) { if (a.name === A.names[a.id]) delete A.names[a.id]; names[a.id] = called(a); here[a.id] = true; }
    const working = agents.filter(a => a.state === 'working').length;
    const tasks = all.filter(k => sameProject(k, A.project[provider]));
    A.busy = working > 0 || tasks.some(k => !!current(k));

    const bar = ced.col([
      ced.row([
        ced.tabs(PROVIDERS.map(p => ({ id: p.id, label: count(p.name, data.projects.filter(q => q.provider === p.id).reduce((n, q) => n + q.working, 0)) })), provider, 'provider'),
        ced.right([
          ced.machine(),
          ced.spacer(6),
          ced.chip(t('{n} messages', { n: links.length }), { icon: 'message', color: 'purple' }),
          ced.chip(t('{n} agents', { n: agents.length }), { icon: 'robot', color: 'accent2' }),
          ced.chip(t('{n} working', { n: working }), { icon: 'play', color: working ? 'accent' : 'dim' }),
          ced.spacer(8),
        ]),
      ]),
      ced.tabs(list.map(p => ({ id: p.path, label: count(label(p, list), p.working), tip: p.path })), A.project[provider], 'project', { scroll: true }),
    ], { gap: 0 });
    if (!agents.length) return ced.col([bar, ced.spacer(30), ced.text(t('No agents here. Open {name} in the terminal and they show up by themselves.', { name: PROVIDERS.filter(p => p.id === provider)[0].name }), 'dim')]);

    const chosen = agents.filter(a => a.id === A.selected)[0];
    const side = chosen ? inspectAgent(chosen, agents, links, names)
      : A.link && here[A.link.from] && here[A.link.to] ? inspectLink(A.link.from, A.link.to, links, names)
      : overview(tasks, agents, links, names);
    return ced.col([bar, ced.split(graph(agents, links, names), side, { width: 400 })], { gap: 0 });
  },
  actions: {
    select: (p: { id: string }) => { A.naming = ''; A.selected = p.id; A.link = null; A.open = ''; ced.ui.refresh(); },
    rename: (p: { id: string }) => {
      const a = ced.agents.list(A.provider, A.project[A.provider]).agents.filter(x => x.id === p.id)[0];
      if (!a) return;
      A.naming = A.naming === a.id ? '' : a.id;
      ced.ui.setInput('robot', called(a));
      ced.ui.refresh();
    },
    saveName: () => {
      if (!A.naming) return;
      A.names[A.naming] = ced.agents.rename(A.naming, ced.ui.input('robot'));
      A.naming = '';
      ced.ui.refresh();
    },
    cancelName: () => { A.naming = ''; ced.ui.refresh(); },
    link: (p: { from: string; to: string }) => { A.link = p; A.selected = ''; A.open = ''; ced.ui.refresh(); },
    clear,
    shelf: (p: { tab: Shelf }) => { A.shelf = p.tab; ced.ui.refresh(); },
    resume: (p: { id: string }) => { ced.agents.resume(p.id); A.resumed[p.id] = Date.now(); ced.ui.refresh(); },
    finish: (p: { id: string }) => { ced.agents.finish(p.id); if (A.selected) clear(); },
    reject: (p: { id: string; rejected: boolean }) => { ced.agents.rejectTask(p.id, p.rejected); },
    task: (p: { id: string; open: boolean }) => { A.tasks[p.id] = p.open; ced.ui.refresh(); },
    open: (p: { key: string }) => { A.open = A.open === p.key ? '' : p.key; ced.ui.refresh(); },
    tab: (p: { tab: Tab }) => { A.tab = p.tab; A.open = ''; ced.ui.refresh(); },
    provider: (p: { tab: Provider }) => { A.provider = p.tab; clear(); },
    project: (p: { tab: string }) => { if (A.provider) A.project[A.provider] = p.tab; clear(); },
  },
  onTick() { if (A.busy) ced.ui.refresh(); },
  onFsChange() { /* os agentes têm atualização própria */ },
});
