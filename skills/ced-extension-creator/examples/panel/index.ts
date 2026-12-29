/// <reference path="./ced.d.ts" />

interface Todo { file: string; line: string; text: string; kind: string }

const S = { loading: false, error: '', todos: [] as Todo[] };

async function load(): Promise<void> {
  if (S.loading) return;
  S.loading = true;
  try {
    const r = await ced.exec('git', ['grep', '-n', '-I', '-E', '(TODO|FIXME)']);
    // git grep: 0 = found, 1 = nothing found, anything else = a real error
    S.error = r.code > 1 || r.code < 0 ? r.stderr.trim() || 'git failed' : '';
    S.todos = r.ok ? r.stdout.split('\n').map(parse).filter((t): t is Todo => t !== null) : [];
  } finally {
    S.loading = false;
    ced.ui.refresh();
  }
}

function parse(row: string): Todo | null {
  const m = /^([^:]+):(\d+):.*?(TODO|FIXME)\W*(.*)$/.exec(row);
  return m && { file: m[1], line: m[2], kind: m[3], text: m[4].trim() || m[3] };
}

function render(): Node {
  const query = ced.ui.input('filter').toLowerCase();
  const shown = S.todos.filter(t => (t.file + t.text).toLowerCase().includes(query));
  const rows = shown.slice(0, 300).map(t => ced.item({
    title: t.text,
    subtitle: `${t.file}:${t.line}`,
    lead: { kind: 'dot', color: t.kind === 'FIXME' ? 'warn' : 'accent' },
    badges: [ced.badge(t.kind, t.kind === 'FIXME' ? 'warn' : 'dim')],
  }));
  return ced.col([
    ced.row([ced.text('TODOs', 'title'), ced.right([ced.ibtn('sync', 'reload', { tip: 'Search again' })])]),
    ced.input('filter', { hint: 'Filter by file or text' }),
    S.error ? ced.text(S.error, 'err') : ced.text(S.loading ? 'Searching...' : `${shown.length} found`, 'dim'),
    ced.scroll(rows, 'fill'),
  ]);
}

ced.ui.registerPanel({
  id: 'main',
  title: 'TODOs',
  tooltip: 'TODO and FIXME comments',
  icon: 'icon.svg',
  place: 'tab',
  render,
  onOpen: load,
  onFsChange: load,
  actions: { reload: load },
});
