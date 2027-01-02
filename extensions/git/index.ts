/// <reference path="../ced.d.ts" />
// Extensão Git do Ced. Atualiza sozinha: ao abrir, a cada 2,5 s, quando os arquivos mudam e depois de cada ação.

interface FileEntry { x: string; y: string; path: string; orig?: string; kind: 'ordinary' | 'untracked' | 'unmerged' }
interface Commit { hash: string; parents: string[]; short: string; author: string; when: string; subject: string; refs: string[] }
interface GraphRow { lane: number; lines: LaneLine[]; after: LaneLine[] }
interface Folder { path: string; name: string; folders: Map<string, Folder>; files: FileEntry[]; count: number }
type Side = 'staged' | 'changes' | 'conflict';
interface Branch { name: string; current: boolean; remote: boolean }
interface Stash { ref: string; msg: string }

const S = {
  tab: 'changes' as 'changes' | 'history' | 'branches',
  repo: false, loaded: false, busy: false,
  branch: '', upstream: '', ahead: 0, behind: 0, detached: false,
  files: [] as FileEntry[], unmerged: [] as string[], log: [] as Commit[], branches: [] as Branch[], stashes: [] as Stash[],
  asTree: true, closed: new Set<string>(), allBranches: true, head: '', graph: [] as GraphRow[], lanes: 1, mine: new Set<string>(),
  merging: false, selected: '', detail: '', error: '', notRepo: '', noRepoYet: false, pending: '',
  compare: null as Compare | null, split: true,
};

const t = ced.i18n.t;
/// Um nome de arquivo com «*» ou «[» é só um nome, e não um molde que pega outros arquivos.
const LITERAL = '--literal-pathspecs';

async function git(...args: string[]): Promise<ExecResult> { return ced.exec('git', args); }

/// As mudanças de uma saída de `git status --porcelain=v2 -z`.
function changed(out: string): FileEntry[] {
  const files: FileEntry[] = [];
  const lines = out.split('\0');
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.startsWith('1 ')) { const p = line.split(' '); files.push({ x: p[1][0], y: p[1][1], path: p.slice(8).join(' '), kind: 'ordinary' }); }
    else if (line.startsWith('2 ')) {
      const p = line.split(' ');
      // no formato -z o nome antigo vem no registro seguinte
      files.push({ x: p[1][0], y: p[1][1], path: p.slice(9).join(' '), orig: lines[++i], kind: 'ordinary' });
    }
    else if (line.startsWith('u ')) { const p = line.split(' '); files.push({ x: 'U', y: 'U', path: p.slice(10).join(' '), kind: 'unmerged' }); }
    else if (line.startsWith('? ')) files.push({ x: '?', y: '?', path: line.slice(2), kind: 'untracked' });
  }
  return files;
}

function parseStatus(out: string): void {
  S.branch = ''; S.upstream = ''; S.ahead = 0; S.behind = 0; S.detached = false;
  for (const line of out.split('\0')) {
    if (line.startsWith('# branch.head ')) { S.branch = line.slice(14); S.detached = S.branch === '(detached)'; }
    else if (line.startsWith('# branch.upstream ')) S.upstream = line.slice(18);
    else if (line.startsWith('# branch.ab ')) {
      const m = /\+(\d+) -(\d+)/.exec(line);
      if (m) { S.ahead = Number(m[1]); S.behind = Number(m[2]); }
    }
  }
  S.files = changed(out);
  S.unmerged = S.files.filter(f => f.kind === 'unmerged').map(f => f.path);
}

function parseLog(out: string): Commit[] {
  const v: Commit[] = [];
  for (const rec of out.split('\x1e')) {
    const f = rec.replace(/^\n/, '').split('\x1f');
    if (f.length < 7) continue;
    v.push({ hash: f[0], short: f[1], author: f[2], when: f[3], subject: f[4], refs: f[5] ? f[5].split(', ').filter(r => r !== '') : [], parents: f[6].trim().split(' ').filter(p => p !== '') });
  }
  return v;
}

// fixas: nos temas de uma cor só, as do tema seriam quase iguais entre ramos vizinhos
const LANE_COLORS: Color[] = ['accent', '#f0883e', '#bc8cff', '#58a6ff', '#e3b341', '#f778ba'];
function laneColor(lane: number): Color { return LANE_COLORS[lane % LANE_COLORS.length]; }

/// Distribui os commits em colunas: cada coluna aberta espera o próximo commit daquele ramo.
function layGraph(log: Commit[]): void {
  const open: (string | null)[] = [];
  const seen = new Set<string>();
  const free = (): number => { const i = open.indexOf(null); return i < 0 ? open.length : i; };
  S.lanes = 1;
  S.graph = log.map(c => {
    const waiting = open.indexOf(c.hash);
    const lane = waiting < 0 ? free() : waiting;
    const lines: LaneLine[] = [];
    open.forEach((h, j) => {
      if (h === c.hash) { lines.push({ from: j, to: lane, part: 'in', color: laneColor(j) }); open[j] = null; }
      else if (h !== null) lines.push({ from: j, to: j, part: 'pass', color: laneColor(j) });
    });
    if (lane === open.length) open.push(null);
    S.lanes = Math.max(S.lanes, open.length);
    seen.add(c.hash);
    c.parents.forEach((p, k) => {
      // com o relógio errado o pai pode vir antes do filho: não há mais o que esperar
      if (seen.has(p)) return;
      let to = open.indexOf(p);
      const joins = to >= 0;
      if (!joins) { to = k === 0 ? lane : free(); open[to] = p; }
      lines.push({ from: lane, to, part: 'out', color: laneColor(joins && k === 0 ? lane : to) });
    });
    S.lanes = Math.max(S.lanes, open.length);
    while (open.length && open[open.length - 1] === null) open.pop();
    const after: LaneLine[] = [];
    open.forEach((h, j) => { if (h !== null) after.push({ from: j, to: j, part: 'pass', color: laneColor(j) }); });
    return { lane, lines, after };
  });
}

/// Commits que fazem parte do ramo atual (dos que foram lidos).
function reachable(log: Commit[], head: string): Set<string> {
  const parents = new Map<string, string[]>();
  for (const c of log) parents.set(c.hash, c.parents);
  const found = new Set<string>();
  const todo = [head];
  while (todo.length) {
    const h = todo.pop() as string;
    const next = parents.get(h);
    if (!next || found.has(h)) continue;
    found.add(h);
    todo.push(...next);
  }
  return found;
}

let counting = false;
/// Só o número do botão, com o painel fechado. Sem travas: não atrapalha um commit feito por fora ao mesmo tempo.
async function count(): Promise<void> {
  if (S.busy || counting) return;
  counting = true;
  try {
    if (!ced.workspace.root) { ced.ui.setPanelBadge(''); return; }
    const st = await git('--no-optional-locks', 'status', '--porcelain=v2', '-z');
    if (S.busy) return;
    if (!st.ok) { ced.ui.setPanelBadge(''); return; }
    const n = changed(st.stdout).length;
    ced.ui.setPanelBadge(n ? String(n) : '');
  } finally { counting = false; }
}

async function load(): Promise<void> {
  if (S.busy) return;
  S.busy = true;
  try {
    const root = ced.workspace.root;
    if (!root) { S.repo = false; S.noRepoYet = false; S.notRepo = t('Open a folder to use Git.'); ced.ui.setPanelBadge(''); return; }
    const st = await git('status', '--porcelain=v2', '--branch', '-z');
    if (!st.ok) { S.repo = false; S.noRepoYet = st.stderr.indexOf('not a git repository') >= 0; S.notRepo = S.noRepoYet ? t('This folder is not a Git repository yet.') : st.stderr.trim(); ced.ui.setPanelBadge(''); return; }
    S.repo = true; S.notRepo = '';
    parseStatus(st.stdout);
    ced.ui.setPanelBadge(S.files.length ? String(S.files.length) : '');
    keepCompare();
    await loadCompare();
    const which = S.allBranches ? ['--branches', '--remotes', '--tags'] : [];
    const [lg, br, sh, mg, hd] = await Promise.all([
      git('log', '-n', '80', '--format=%H%x1f%h%x1f%an%x1f%cr%x1f%s%x1f%D%x1f%P%x1e', 'HEAD', ...which, '--'),
      git('branch', '-a', '--format=%(HEAD)|%(refname:short)'),
      git('stash', 'list', '--format=%gd|%gs'),
      git('rev-parse', '-q', '--verify', 'MERGE_HEAD'),
      git('rev-parse', '-q', '--verify', 'HEAD'),
    ]);
    S.log = lg.ok ? parseLog(lg.stdout) : [];
    S.head = hd.ok ? hd.stdout.trim() : '';
    S.mine = reachable(S.log, S.head);
    layGraph(S.log);
    S.branches = br.stdout.split('\n').filter(l => l.length > 2).map(l => {
      const name = l.slice(2).trim();
      return { name, current: l[0] === '*', remote: name.indexOf('/') >= 0 && name !== 'HEAD' && /^(origin|upstream)\//.test(name) };
    }).filter(b => b.name.indexOf('HEAD') < 0);
    S.stashes = sh.stdout.split('\n').filter(l => l !== '').map(l => { const i = l.indexOf('|'); return { ref: l.slice(0, i), msg: l.slice(i + 1) }; });
    S.merging = mg.ok;
    S.loaded = true;
  } finally { S.busy = false; ced.ui.refresh(); }
}

/// Executa uma ação git, mostra o erro (se houver) e atualiza a tela.
async function run(label: string, ...args: string[]): Promise<boolean> {
  S.pending = label; S.error = ''; ced.ui.refresh();
  const r = await git(...args);
  S.pending = '';
  if (!r.ok) { S.error = (r.stderr || r.stdout).trim() || t('{label} failed', { label }); ced.status('Git: ' + t('{label} failed', { label })); }
  else ced.status('Git: ' + label);
  S.busy = false;
  await load();
  return r.ok;
}

function letterColor(c: string): Color {
  switch (c) { case 'M': return 'warn'; case 'A': return 'ok'; case '?': return 'ok'; case 'D': return 'err'; case 'U': return 'err'; case 'R': return 'accent'; default: return 'dim'; }
}
function letterTip(c: string): string {
  const m: { [k: string]: string } = { M: t('Modified'), A: t('Added'), D: t('Deleted'), R: t('Renamed'), C: t('Copied'), '?': t('New (untracked)'), U: t('Conflict') };
  return m[c] || c;
}
function nameOf(p: string): { name: string; dir: string } {
  // uma pasta inteira nova vem do Git como «pasta/»
  const i = p.lastIndexOf('/', p.length - 2);
  return i < 0 ? { name: p, dir: '' } : { name: p.slice(i + 1), dir: p.slice(0, i) };
}

function fileItem(f: FileEntry, side: Side, depth?: number): Node {
  const letter = side === 'staged' ? f.x : (f.kind === 'untracked' ? '?' : f.y);
  const n = nameOf(f.path);
  const acts: Action[] = [];
  if (side === 'staged') acts.push({ icon: 'minus', action: 'unstage', payload: f.path, tip: t('Unstage') });
  else if (side === 'conflict') acts.push({ icon: 'check', action: 'stage', payload: f.path, tip: t('Mark as resolved') });
  else {
    acts.push({ icon: 'undo', action: 'discard', payload: { path: f.path, untracked: f.kind === 'untracked' }, tip: t('Discard changes'), kind: 'danger', confirm: t('Discard the changes in «{path}»? This cannot be undone.', { path: f.path }) });
    acts.push({ icon: 'plus', action: 'stage', payload: f.path, tip: t('Stage') });
  }
  return ced.item({ title: n.name, detail: depth === undefined ? n.dir : '', depth: depth || 0, lead: { kind: 'letter', text: letter, color: letterColor(letter) }, actions: acts, dim: false,
    // uma pasta nova inteira («pasta/») não tem o que comparar, e um conflito se resolve no próprio arquivo
    action: side !== 'conflict' && !f.path.endsWith('/') ? 'compare' : undefined, payload: { path: f.path, side } });
}

function folderOf(name: string, path: string): Folder { return { path, name, folders: new Map(), files: [], count: 0 }; }

function buildTree(files: FileEntry[]): Folder {
  const root = folderOf('', '');
  for (const f of files) {
    const dir = nameOf(f.path).dir;
    let at = root;
    at.count++;
    for (const part of dir === '' ? [] : dir.split('/')) {
      let next = at.folders.get(part);
      if (!next) { next = folderOf(part, at.path ? at.path + '/' + part : part); at.folders.set(part, next); }
      at = next;
      at.count++;
    }
    at.files.push(f);
  }
  return root;
}

/// Pastas primeiro, depois arquivos. Uma pasta que só tem outra pasta vira uma linha só («src/ext»).
function treeRows(at: Folder, side: Side, depth: number, rows: Node[]): void {
  const byName = (a: string, b: string): number => a < b ? -1 : a > b ? 1 : 0;
  for (const first of Array.from(at.folders.values()).sort((a, b) => byName(a.name, b.name))) {
    let dir = first;
    let label = first.name;
    while (dir.files.length === 0 && dir.folders.size === 1) { dir = Array.from(dir.folders.values())[0]; label += '/' + dir.name; }
    const key = side + ':' + dir.path;
    const open = !S.closed.has(key);
    // agir na pasta inteira daria por resolvido um conflito que está dentro dela
    const conflicted = S.unmerged.some(p => p.startsWith(dir.path + '/'));
    const acts: Action[] = conflicted ? [] : side === 'staged'
      ? [{ icon: 'minus', action: 'unstage', payload: dir.path, tip: t('Unstage this folder') }]
      : [{ icon: 'plus', action: 'stage', payload: dir.path, tip: t('Stage this folder') }];
    rows.push(ced.item({ title: label, detail: String(dir.count), depth, fold: open ? 'open' : 'closed', lead: { kind: 'icon', icon: 'folder', color: 'accent' }, actions: acts, action: 'fold', payload: key }));
    if (open) treeRows(dir, side, depth + 1, rows);
  }
  for (const f of at.files.slice().sort((a, b) => byName(a.path, b.path))) rows.push(fileItem(f, side, depth));
}

function fileRows(files: FileEntry[], side: Side): Node[] {
  if (!S.asTree) return files.map(f => fileItem(f, side));
  const rows: Node[] = [];
  treeRows(buildTree(files), side, 0, rows);
  return [ced.col(rows, { gap: 0 })];
}

function header(): Node {
  const chips: Node[] = [ced.chip(S.detached ? t('detached HEAD') : S.branch, { icon: 'git-branch', color: 'accent' })];
  if (S.ahead > 0) chips.push(ced.chip('↑' + S.ahead, { color: 'ok' }));
  if (S.behind > 0) chips.push(ced.chip('↓' + S.behind, { color: 'warn' }));
  if (S.merging) chips.push(ced.chip(t('merge in progress'), { icon: 'git-merge', color: 'warn' }));
  const right: Node[] = [
    ced.ibtn('arrow-up', 'push', { tip: S.upstream ? t('Push') : t('Publish branch (push -u origin)'), enabled: !S.pending }),
    ced.ibtn('arrow-down', 'pull', { tip: t('Pull (pull --ff-only)'), enabled: !S.pending }),
    ced.ibtn('download', 'fetch', { tip: t('Fetch (fetch --all --prune)'), enabled: !S.pending }),
  ];
  if (S.merging) right.push(ced.ibtn('x', 'mergeAbort', { tip: t('Abort merge'), kind: 'danger', confirm: t('Abort the merge in progress?') }));
  return ced.row([...chips, ced.right(right)]);
}

function changesView(): Node[] {
  const staged = S.files.filter(f => f.kind === 'ordinary' && f.x !== '.');
  const changed = S.files.filter(f => f.kind === 'untracked' || (f.kind === 'ordinary' && f.y !== '.'));
  const conflicts = S.files.filter(f => f.kind === 'unmerged');
  const amend = ced.ui.input('amend') === 'true';
  const canCommit = (staged.length > 0 || amend) && conflicts.length === 0 && !S.pending;
  const v: Node[] = [
    ced.textarea('msg', { hint: t('Commit message   (Ctrl+Enter to commit)'), rows: 3, action: 'commit' }),
    ced.row([
      ced.ibtn('check', 'commit', { label: amend ? 'Commit (amend)' : 'Commit', kind: 'primary', enabled: canCommit, tip: staged.length ? t('{n} file(s) staged', { n: staged.length }) : t('Nothing staged') }),
      ced.check('amend', t('Amend last commit')),
      ced.right([S.pending ? ced.spinner(S.pending) : ced.text('', 'dim'), ced.ibtn(S.asTree ? 'list' : 'folder', 'layout', { tip: S.asTree ? t('Show as a list') : t('Show as a tree') })]),
    ]),
  ];
  if (S.error) v.push(ced.row([ced.text(S.error, 'err'), ced.right([ced.ibtn('x', 'dismiss', { tip: t('Close') })])]));
  if (conflicts.length) v.push(ced.section('conflicts', t('Conflicts'), fileRows(conflicts, 'conflict'), { count: conflicts.length }));
  if (staged.length) v.push(ced.section('staged', t('Staged'), fileRows(staged, 'staged'), { count: staged.length, actions: [{ icon: 'minus', action: 'unstageAll', tip: t('Unstage everything') }] }));
  if (changed.length) v.push(ced.section('changes', t('Changes'), fileRows(changed, 'changes'), { count: changed.length, actions: [{ icon: 'plus', action: 'stageAll', tip: t('Stage everything') }] }));
  if (!staged.length && !changed.length && !conflicts.length) v.push(ced.col([ced.spacer(18), ced.text(t('All clean — nothing to commit.'), 'dim')]));
  return v;
}

function historyView(): Node[] {
  const v: Node[] = [];
  S.log.forEach((c, i) => {
    const isHead = c.hash === S.head;
    const mine = S.mine.has(c.hash);
    const g = S.graph[i];
    const badges: Node[] = c.refs.map(r => {
      const head = r.indexOf('HEAD -> ') === 0;
      const name = head ? r.slice(8) : r;
      return ced.chip(name, { icon: r.indexOf('tag: ') === 0 ? 'tag' : 'git-branch', color: head ? 'accent' : (r.indexOf('origin/') === 0 ? 'purple' : 'blue') });
    });
    const acts: Action[] = [];
    if (isHead) acts.push({ icon: 'undo', action: 'undoCommit', tip: t('Undo last commit (keeps the changes)'), confirm: t('Undo the last commit? The changes go back to «Staged» and the message returns to the commit box.') });
    // desfazer ou voltar só faz sentido para commits do ramo atual
    if (mine) acts.push({ icon: 'rotate-ccw', action: 'revert', payload: c.hash, tip: t('Revert (creates a commit that undoes this one)'), confirm: t('Create a commit that reverts {commit}?', { commit: c.short }) });
    if (mine && !isHead) acts.push({ icon: 'skip-back', action: 'resetHard', payload: c.hash, tip: t('Go back to this commit (reset --hard)'), kind: 'danger', confirm: t('Go back to {commit}? ALL uncommitted changes and the following commits will be lost.', { commit: c.short }) });
    v.push(ced.item({
      title: c.subject, subtitle: c.short + ' · ' + c.author + ' · ' + c.when, badges, actions: acts,
      dim: !mine, lead: { kind: 'lanes', lane: g.lane, lanes: S.lanes, lines: g.lines, color: laneColor(g.lane), ring: isHead, hollow: c.parents.length > 1 },
      action: 'select', payload: c.hash, selected: S.selected === c.hash,
    }));
    if (S.selected === c.hash && S.detail) v.push(ced.code(S.detail, 160, { rail: { lanes: S.lanes, lines: g.after } }));
  });
  if (!v.length) v.push(ced.col([ced.spacer(18), ced.text(t('No commits yet.'), 'dim')]));
  const scope = ced.row([ced.text(S.allBranches ? t('All branches') : t('Current branch only'), 'dim'),
    ced.right([ced.ibtn('git-branch', 'scope', { tip: S.allBranches ? t('Show only the current branch') : t('Show all branches') })])]);
  return [scope, ced.col(v, { gap: 0 })];
}

function branchesView(): Node[] {
  const local = S.branches.filter(b => !b.remote);
  const remote = S.branches.filter(b => b.remote);
  const row = (b: Branch): Node => ced.item({
    title: b.name, bold: b.current, lead: { kind: 'icon', icon: 'git-branch', color: b.current ? 'accent' : 'dim' },
    badges: b.current ? [ced.chip(t('current'), { color: 'accent' })] : [],
    actions: b.current ? [] : [
      { icon: 'log-in', action: 'checkout', payload: b.name, tip: t('Switch to this branch (checkout)') },
      { icon: 'git-merge', action: 'merge', payload: b.name, tip: t('Merge this branch into the current one'), confirm: t('Merge «{from}» into «{into}»?', { from: b.name, into: S.branch }) },
      ...(b.remote ? [] : [{ icon: 'trash', action: 'deleteBranch', payload: b.name, tip: t('Delete branch'), kind: 'danger' as const, confirm: t('Delete the branch «{branch}»? (if it is not fully merged, Git refuses)', { branch: b.name }) }]),
    ],
  });
  const v: Node[] = [
    ced.row([ced.input('newbranch', { hint: t('New branch from here…'), action: 'createBranch', width: 300 }), ced.ibtn('plus', 'createBranch', { tip: t('Create and switch to the new branch') })]),
    ced.section('b-local', t('Branches'), local.map(row), { count: local.length }),
  ];
  if (remote.length) v.push(ced.section('b-remote', t('Remote'), remote.map(row), { count: remote.length, open: false }));
  v.push(ced.section('b-stash', t('Stash'), S.stashes.map(s => ced.item({
    title: s.msg, detail: s.ref, lead: { kind: 'icon', icon: 'archive', color: 'dim' },
    actions: [{ icon: 'download', action: 'stashPop', payload: s.ref, tip: t('Apply and remove (pop)') }, { icon: 'trash', action: 'stashDrop', payload: s.ref, tip: t('Discard'), kind: 'danger', confirm: t('Discard this stash?') }],
  })), { count: S.stashes.length, actions: [{ icon: 'plus', action: 'stash', tip: t('Stash the current changes') }] }));
  return v;
}

function render(): Node {
  if (!S.loaded && !S.notRepo) return ced.col([ced.spacer(30), ced.spinner(t('Reading the repository…'))]);
  if (!S.repo) {
    const v: Node[] = [ced.spacer(24), ced.text(S.notRepo || t('No repository.'), 'dim')];
    if (ced.workspace.root && S.noRepoYet) v.push(ced.ibtn('git-commit', 'init', { label: t('Initialize repository (git init)'), kind: 'primary' }));
    return ced.col(v);
  }
  if (S.compare) return compareView(S.compare);
  const tabs = ced.tabs([
    { id: 'changes', icon: 'git-commit', tip: t('Changes'), badge: S.files.length ? String(S.files.length) : undefined },
    { id: 'history', icon: 'history', tip: t('History') },
    { id: 'branches', icon: 'git-branch', tip: t('Branches and stash') },
  ], S.tab, 'tab');
  const body = S.tab === 'changes' ? changesView() : S.tab === 'history' ? historyView() : branchesView();
  return ced.col([header(), tabs, ced.scroll(body, 'fill')], { gap: 6 });
}

async function commit(): Promise<void> {
  const msg = ced.ui.input('msg').trim();
  const amend = ced.ui.input('amend') === 'true';
  if (!msg && !amend) { S.error = t('Write the commit message.'); ced.ui.refresh(); return; }
  const args = ['commit']; if (amend) args.push('--amend'); if (msg) args.push('-m', msg); else args.push('--no-edit');
  if (await run(amend ? t('commit amended') : t('commit created'), ...args)) { ced.ui.setInput('msg', ''); ced.ui.setInput('amend', 'false'); }
}

async function undoCommit(): Promise<void> {
  const last = await git('log', '-1', '--format=%B');
  const parent = await git('rev-parse', '-q', '--verify', 'HEAD~1');
  const ok = parent.ok ? await run(t('last commit undone'), 'reset', '--soft', 'HEAD~1') : await run(t('initial commit undone'), 'update-ref', '-d', 'HEAD');
  if (ok && last.ok) { ced.ui.setInput('msg', last.stdout.trim()); S.tab = 'changes'; ced.ui.refresh(); }
}

ced.ui.registerPanel({
  id: 'main', title: 'Git', get tooltip() { return t('Git — commits, branches and history'); }, icon: 'icon.svg', refreshMs: 2500,
  render,
  onOpen: load, onTick: load, onFsChange: load, onBackground: count,
  actions: {
    tab: (p: { tab: string }) => { S.tab = p.tab as typeof S.tab; ced.ui.refresh(); },
    layout: () => { S.asTree = !S.asTree; ced.ui.refresh(); },
    fold: (key: string) => { if (!S.closed.delete(key)) S.closed.add(key); ced.ui.refresh(); },
    scope: async () => { S.allBranches = !S.allBranches; S.busy = false; await load(); },
    dismiss: () => { S.error = ''; ced.ui.refresh(); },
    init: () => run(t('repository created'), 'init'),
    compare: openCompare,
    closeCompare: () => { S.compare = null; ced.ui.refresh(); },
    compareMode: () => { S.split = !S.split; ced.ui.refresh(); },
    commit,
    undoCommit,
    stage: (p: string) => run(t('file staged'), LITERAL, 'add', '--', p),
    unstage: (p: string) => run(t('file unstaged'), LITERAL, 'restore', '--staged', '--', p),
    stageAll: () => run(t('everything staged'), 'add', '-A'),
    unstageAll: () => run(t('nothing staged'), 'reset', '-q'),
    discard: (p: { path: string; untracked: boolean }) => p.untracked ? run(t('file removed'), LITERAL, 'clean', '-f', '--', p.path) : run(t('changes discarded'), LITERAL, 'restore', '--', p.path),
    select: async (h: string) => {
      if (S.selected === h) { S.selected = ''; S.detail = ''; ced.ui.refresh(); return; }
      S.selected = h; S.detail = t('loading…'); ced.ui.refresh();
      const r = await git('show', '--stat', '--format=%B', h);
      S.detail = r.stdout.trim() || r.stderr.trim(); ced.ui.refresh();
    },
    revert: (h: string) => run(t('commit reverted'), 'revert', '--no-edit', h),
    resetHard: (h: string) => run(t('went back to the commit'), 'reset', '--hard', h),
    checkout: (b: string) => run('branch ' + b, 'switch', b.replace(/^origin\//, '')),
    merge: (b: string) => run(t('merge of {branch}', { branch: b }), 'merge', b),
    mergeAbort: () => run(t('merge aborted'), 'merge', '--abort'),
    deleteBranch: (b: string) => run(t('branch deleted'), 'branch', '-d', b),
    createBranch: async () => { const n = ced.ui.input('newbranch').trim(); if (n && await run(t('branch {branch} created', { branch: n }), 'switch', '-c', n)) ced.ui.setInput('newbranch', ''); },
    fetch: () => run('fetch', 'fetch', '--all', '--prune'),
    pull: () => run('pull', 'pull', '--ff-only'),
    push: () => S.upstream ? run('push', 'push') : run(t('branch published'), 'push', '-u', 'origin', S.branch),
    stash: () => run(t('stash created'), 'stash', 'push', '-u'),
    stashPop: (r: string) => run(t('stash applied'), 'stash', 'pop', r),
    stashDrop: (r: string) => run(t('stash discarded'), 'stash', 'drop', r),
  },
});

void load();
