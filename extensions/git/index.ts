/// <reference path="../ced.d.ts" />
// Extensão Git do Ced. Atualiza sozinha: ao abrir, a cada 2,5 s, quando os arquivos mudam e depois de cada ação.

interface FileEntry { x: string; y: string; path: string; orig?: string; kind: 'ordinary' | 'untracked' | 'unmerged' }
interface Commit { hash: string; short: string; author: string; when: string; subject: string; refs: string[] }
interface Branch { name: string; current: boolean; remote: boolean }
interface Stash { ref: string; msg: string }

const S = {
  tab: 'changes' as 'changes' | 'history' | 'branches',
  repo: false, loaded: false, busy: false,
  branch: '', upstream: '', ahead: 0, behind: 0, detached: false,
  files: [] as FileEntry[], log: [] as Commit[], branches: [] as Branch[], stashes: [] as Stash[],
  merging: false, selected: '', detail: '', error: '', notRepo: '', noRepoYet: false, pending: '',
};

const t = ced.i18n.t;

async function git(...args: string[]): Promise<ExecResult> { return ced.exec('git', args); }

function parseStatus(out: string): void {
  S.files = []; S.branch = ''; S.upstream = ''; S.ahead = 0; S.behind = 0; S.detached = false;
  for (const line of out.split('\n')) {
    if (line.startsWith('# branch.head ')) { S.branch = line.slice(14); S.detached = S.branch === '(detached)'; }
    else if (line.startsWith('# branch.upstream ')) S.upstream = line.slice(18);
    else if (line.startsWith('# branch.ab ')) {
      const m = /\+(\d+) -(\d+)/.exec(line);
      if (m) { S.ahead = Number(m[1]); S.behind = Number(m[2]); }
    }
    else if (line.startsWith('1 ')) { const p = line.split(' '); S.files.push({ x: p[1][0], y: p[1][1], path: p.slice(8).join(' '), kind: 'ordinary' }); }
    else if (line.startsWith('2 ')) {
      const p = line.split(' '); const rest = p.slice(9).join(' ').split('\t');
      S.files.push({ x: p[1][0], y: p[1][1], path: rest[0], orig: rest[1], kind: 'ordinary' });
    }
    else if (line.startsWith('u ')) { const p = line.split(' '); S.files.push({ x: 'U', y: 'U', path: p.slice(10).join(' '), kind: 'unmerged' }); }
    else if (line.startsWith('? ')) S.files.push({ x: '?', y: '?', path: line.slice(2), kind: 'untracked' });
  }
}

function parseLog(out: string): Commit[] {
  const v: Commit[] = [];
  for (const rec of out.split('\x1e')) {
    const f = rec.replace(/^\n/, '').split('\x1f');
    if (f.length < 6) continue;
    v.push({ hash: f[0], short: f[1], author: f[2], when: f[3], subject: f[4], refs: f[5] ? f[5].split(', ').filter(r => r !== '') : [] });
  }
  return v;
}

async function load(): Promise<void> {
  if (S.busy) return;
  S.busy = true;
  try {
    const root = ced.workspace.root;
    if (!root) { S.repo = false; S.noRepoYet = false; S.notRepo = t('Open a folder to use Git.'); return; }
    const st = await git('status', '--porcelain=v2', '--branch');
    if (!st.ok) { S.repo = false; S.noRepoYet = st.stderr.indexOf('not a git repository') >= 0; S.notRepo = S.noRepoYet ? t('This folder is not a Git repository yet.') : st.stderr.trim(); return; }
    S.repo = true; S.notRepo = '';
    parseStatus(st.stdout);
    const [lg, br, sh, mg] = await Promise.all([
      git('log', '-n', '80', '--format=%H%x1f%h%x1f%an%x1f%cr%x1f%s%x1f%D%x1e'),
      git('branch', '-a', '--format=%(HEAD)|%(refname:short)'),
      git('stash', 'list', '--format=%gd|%gs'),
      git('rev-parse', '-q', '--verify', 'MERGE_HEAD'),
    ]);
    S.log = lg.ok ? parseLog(lg.stdout) : [];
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
  const i = p.lastIndexOf('/');
  return i < 0 ? { name: p, dir: '' } : { name: p.slice(i + 1), dir: p.slice(0, i) };
}

function fileItem(f: FileEntry, side: 'staged' | 'changes' | 'conflict'): Node {
  const letter = side === 'staged' ? f.x : (f.kind === 'untracked' ? '?' : f.y);
  const n = nameOf(f.path);
  const acts: Action[] = [];
  if (side === 'staged') acts.push({ icon: 'minus', action: 'unstage', payload: f.path, tip: t('Unstage') });
  else if (side === 'conflict') acts.push({ icon: 'check', action: 'stage', payload: f.path, tip: t('Mark as resolved') });
  else {
    acts.push({ icon: 'undo', action: 'discard', payload: { path: f.path, untracked: f.kind === 'untracked' }, tip: t('Discard changes'), kind: 'danger', confirm: t('Discard the changes in «{path}»? This cannot be undone.', { path: f.path }) });
    acts.push({ icon: 'plus', action: 'stage', payload: f.path, tip: t('Stage') });
  }
  return ced.item({ title: n.name, detail: n.dir, lead: { kind: 'letter', text: letter, color: letterColor(letter) }, actions: acts, dim: false });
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
      ced.right([S.pending ? ced.spinner(S.pending) : ced.text('', 'dim')]),
    ]),
  ];
  if (S.error) v.push(ced.row([ced.text(S.error, 'err'), ced.right([ced.ibtn('x', 'dismiss', { tip: t('Close') })])]));
  if (conflicts.length) v.push(ced.section('conflicts', t('Conflicts'), conflicts.map(f => fileItem(f, 'conflict')), { count: conflicts.length }));
  if (staged.length) v.push(ced.section('staged', t('Staged'), staged.map(f => fileItem(f, 'staged')), { count: staged.length, actions: [{ icon: 'minus', action: 'unstageAll', tip: t('Unstage everything') }] }));
  if (changed.length) v.push(ced.section('changes', t('Changes'), changed.map(f => fileItem(f, 'changes')), { count: changed.length, actions: [{ icon: 'plus', action: 'stageAll', tip: t('Stage everything') }] }));
  if (!staged.length && !changed.length && !conflicts.length) v.push(ced.col([ced.spacer(18), ced.text(t('All clean — nothing to commit.'), 'dim')]));
  return v;
}

function historyView(): Node[] {
  const v: Node[] = [];
  S.log.forEach((c, i) => {
    const isHead = i === 0;
    const badges: Node[] = c.refs.map(r => {
      const head = r.indexOf('HEAD -> ') === 0;
      const name = head ? r.slice(8) : r;
      return ced.chip(name, { icon: r.indexOf('tag: ') === 0 ? 'tag' : 'git-branch', color: head ? 'accent' : (r.indexOf('origin/') === 0 ? 'purple' : 'blue') });
    });
    const acts: Action[] = [];
    if (isHead) acts.push({ icon: 'undo', action: 'undoCommit', tip: t('Undo last commit (keeps the changes)'), confirm: t('Undo the last commit? The changes go back to «Staged» and the message returns to the commit box.') });
    acts.push({ icon: 'rotate-ccw', action: 'revert', payload: c.hash, tip: t('Revert (creates a commit that undoes this one)'), confirm: t('Create a commit that reverts {commit}?', { commit: c.short }) });
    if (!isHead) acts.push({ icon: 'skip-back', action: 'resetHard', payload: c.hash, tip: t('Go back to this commit (reset --hard)'), kind: 'danger', confirm: t('Go back to {commit}? ALL uncommitted changes and the following commits will be lost.', { commit: c.short }) });
    v.push(ced.item({
      title: c.subject, subtitle: c.short + ' · ' + c.author + ' · ' + c.when, badges, actions: acts,
      lead: { kind: 'dot', color: isHead ? 'accent' : 'dim', line: S.log.length === 1 ? 'none' : (i === 0 ? 'bottom' : (i === S.log.length - 1 ? 'top' : 'both')) },
      action: 'select', payload: c.hash, selected: S.selected === c.hash,
    }));
    if (S.selected === c.hash && S.detail) v.push(ced.code(S.detail, 160));
  });
  if (!v.length) v.push(ced.col([ced.spacer(18), ced.text(t('No commits yet.'), 'dim')]));
  return v;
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
  onOpen: load, onTick: load, onFsChange: load,
  actions: {
    tab: (p: { tab: string }) => { S.tab = p.tab as typeof S.tab; ced.ui.refresh(); },
    dismiss: () => { S.error = ''; ced.ui.refresh(); },
    init: () => run(t('repository created'), 'init'),
    commit,
    undoCommit,
    stage: (p: string) => run(t('file staged'), 'add', '--', p),
    unstage: (p: string) => run(t('file unstaged'), 'restore', '--staged', '--', p),
    stageAll: () => run(t('everything staged'), 'add', '-A'),
    unstageAll: () => run(t('nothing staged'), 'reset', '-q'),
    discard: (p: { path: string; untracked: boolean }) => p.untracked ? run(t('file removed'), 'clean', '-f', '--', p.path) : run(t('changes discarded'), 'restore', '--', p.path),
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
