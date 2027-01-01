/// <reference path="../ced.d.ts" />
// Antes e depois de um arquivo: pede o diff ao Git, interpreta e monta a tela de comparação.
// Vai na frente do index.ts no mesmo programa (ver src/ext/bundled.rs).

interface DiffLine { k: ' ' | '-' | '+' | 'gap'; a: number; b: number; text: string }
interface ParsedDiff { lines: DiffLine[]; added: number; removed: number; binary: boolean; cut: boolean; renamed: boolean; noEolOld: boolean; noEolNew: boolean }
interface Compare { path: string; orig?: string; side: 'staged' | 'changes'; untracked: boolean; raw: string | null; diff: ParsedDiff | null; error: string }

const MAX_DIFF_LINES = 3000;
const MAX_LINE_CHARS = 500;

function parseDiff(out: string): ParsedDiff {
  const d: ParsedDiff = { lines: [], added: 0, removed: 0, binary: false, cut: false, renamed: false, noEolOld: false, noEolNew: false };
  const all = out.split('\n');
  // o Git sempre termina a saída com quebra de linha: sem ela, o Ced cortou no meio
  if (out !== '' && out[out.length - 1] !== '\n') d.cut = true;
  all.pop();
  let a = 0, b = 0, oldLeft = 0, newLeft = 0, nextB = 1, last = '';
  const push = (k: DiffLine['k'], x: number, y: number, text: string): void => {
    if (d.lines.length >= MAX_DIFF_LINES) { d.cut = true; return; }
    d.lines.push({ k, a: x, b: y, text: text.length > MAX_LINE_CHARS ? text.slice(0, MAX_LINE_CHARS) + '…' : text });
  };
  for (const line of all) {
    const c = line[0];
    if (c === '\\') {
      if (last !== '+') d.noEolOld = true;
      if (last !== '-') d.noEolNew = true;
    } else if (oldLeft > 0 || newLeft > 0) {
      // com diff.suppressBlankEmpty a linha de contexto vazia vem sem o espaço
      const k = c === '-' || c === '+' ? c : ' ';
      const text = line.slice(1).replace(/\r$/, '');
      last = k;
      if (k === '-') { d.removed++; oldLeft--; push(k, a++, 0, text); }
      else if (k === '+') { d.added++; newLeft--; push(k, 0, b++, text); }
      else { oldLeft--; newLeft--; push(k, a++, b++, text); }
    } else if (line.indexOf('@@ ') === 0) {
      const m = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(line);
      if (!m) continue;
      a = Number(m[1]); oldLeft = m[2] === undefined ? 1 : Number(m[2]);
      b = Number(m[3]); newLeft = m[4] === undefined ? 1 : Number(m[4]);
      // com zero linhas, o número é o da linha anterior ao trecho
      const first = newLeft === 0 ? b + 1 : b;
      if (first > nextB) push('gap', 0, 0, String(first - nextB));
      nextB = first + newLeft;
    } else if (line.indexOf('Binary files ') === 0 || line === 'GIT binary patch') d.binary = true;
    else if (line.indexOf('rename from ') === 0) d.renamed = true;
  }
  return d;
}

/// Linhas para o `ced.diff`: lado a lado, cada removida fica em frente à acrescentada que a substituiu.
function diffRows(lines: DiffLine[], split: boolean): DiffRow[] {
  const rows: DiffRow[] = [];
  let dels: DiffLine[] = [], adds: DiffLine[] = [];
  const flush = (): void => {
    for (let i = 0; i < Math.max(dels.length, adds.length); i++) {
      const x = dels[i], y = adds[i];
      rows.push({ k: x && y ? 'chg' : x ? 'del' : 'add', a: x && x.a, b: y && y.b, l: x && x.text, r: y && y.text });
    }
    dels = []; adds = [];
  };
  for (const l of lines) {
    if (split && l.k === '-') { if (adds.length) flush(); dels.push(l); continue; }
    if (split && l.k === '+') { adds.push(l); continue; }
    flush();
    if (l.k === 'gap') rows.push({ k: 'gap', l: t('⋯ {n} unchanged lines', { n: l.text }) });
    else if (l.k === '-') rows.push({ k: 'del', a: l.a, l: l.text });
    else if (l.k === '+') rows.push({ k: 'add', b: l.b, l: l.text });
    else rows.push({ k: 'ctx', a: l.a, b: l.b, l: l.text, r: split ? l.text : undefined });
  }
  flush();
  return rows;
}

function diffArgs(c: Compare): string[] {
  const opts = ['diff', '--no-ext-diff', '--no-textconv', '--no-color', '--submodule=short', '-U3', '-M'];
  // o «./» impede que um arquivo chamado «-» seja lido como a entrada padrão
  if (c.untracked) return [...opts, '--no-index', '--', '/dev/null', './' + c.path];
  if (c.side === 'staged') opts.push('--cached');
  return [...opts, '--', ...(c.side === 'staged' && c.orig ? [c.orig] : []), c.path];
}

/// Lê de novo o diff do arquivo aberto. Os caminhos do `git status` partem da raiz do repositório.
async function loadCompare(): Promise<void> {
  const c = S.compare;
  if (!c) return;
  const up = await git('rev-parse', '--show-cdup');
  const r = await git('-C', up.stdout.trim(), LITERAL, ...diffArgs(c));
  if (S.compare !== c) return;
  // com --no-index o código 1 só quer dizer «há diferenças»
  const ok = r.ok || (c.untracked && r.code === 1 && r.stdout !== '');
  c.error = ok ? '' : r.stderr.trim() || t('{label} failed', { label: 'diff' });
  if (r.stdout !== c.raw) { c.raw = r.stdout; c.diff = parseDiff(r.stdout); }
}

/// Fecha a comparação quando o arquivo não tem mais alterações daquele lado.
function keepCompare(): void {
  const c = S.compare;
  if (!c) return;
  const f = S.files.find(x => x.path === c.path);
  const there = !!f && (c.side === 'staged' ? f.kind === 'ordinary' && f.x !== '.' : f.kind === 'untracked' || (f.kind === 'ordinary' && f.y !== '.'));
  if (!f || !there) { S.compare = null; return; }
  c.orig = f.orig;
  c.untracked = f.kind === 'untracked';
}

async function openCompare(p: { path: string; side: 'staged' | 'changes' }): Promise<void> {
  S.compare = { path: p.path, side: p.side, untracked: false, raw: null, diff: null, error: '' };
  keepCompare();
  ced.ui.refresh();
  await loadCompare();
  ced.ui.refresh();
}

function compareView(c: Compare): Node {
  const d = c.diff;
  const head: Node[] = [ced.ibtn('arrow-left', 'closeCompare', { tip: t('Back to the list') }), ced.text(c.path, 'mono'), ced.chip(c.side === 'staged' ? t('Staged') : t('Changes'))];
  if (d && !d.binary) head.push(ced.chip('+' + d.added, { color: 'ok' }), ced.chip('-' + d.removed, { color: 'err' }));
  head.push(ced.right([ced.ibtn('list', 'compareMode', { label: S.split ? t('Unified view') : t('Side by side') })]));
  const v: Node[] = [ced.row(head, { wrap: true })];
  if (c.orig && c.side === 'staged') v.push(ced.text(t('Renamed from {path}', { path: c.orig }), 'dim'));
  if (c.error) v.push(ced.text(c.error, 'err'));
  else if (!d) v.push(ced.spinner(t('loading…')));
  else if (d.binary) v.push(ced.text(t('Binary file: there is no text to compare.'), 'dim'));
  else if (!d.lines.length) v.push(ced.text(d.cut ? t('This change is too large to show.') : t('No content changes.'), 'dim'));
  else {
    if (d.cut) v.push(ced.text(t('Large change: only the beginning is shown.'), 'warn'));
    if (d.noEolOld !== d.noEolNew) v.push(ced.text(d.noEolOld ? t('Before: no newline at end of file.') : t('After: no newline at end of file.'), 'dim'));
    v.push(ced.diff('compare', { rows: diffRows(d.lines, S.split), split: S.split, headers: S.split ? [t('Before'), t('After')] : undefined, height: 'fill' }));
  }
  return ced.col(v, { gap: 6 });
}
