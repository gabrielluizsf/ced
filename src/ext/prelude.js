// Carregado antes do código de cada extensão. Define o objeto global `ced`.
// Tudo que sai daqui passa por __out (nativo em Rust), onde as permissões são verificadas.
(function (g) {
  var calls = {}, nextCall = g.__first || 1, panels = {}, order = [], inputs = {};

  function out(kind, obj) {
    var err = __out(kind, JSON.stringify(obj));
    if (err) throw new Error(err);
  }
  function fail(e) {
    try { out('error', { text: String(e && e.message ? e.message : e) }); } catch (_) {}
  }
  function guard(fn) {
    try {
      var r = fn();
      if (r && typeof r.then === 'function') r.then(null, fail);
    } catch (e) { fail(e); }
  }
  function o(t, base, opts) {
    var n = { t: t };
    var k;
    for (k in base) n[k] = base[k];
    if (opts) for (k in opts) n[k] = opts[k];
    return n;
  }

  var ui = {
    registerPanel: function (def) {
      if (!def || !def.id || typeof def.render !== 'function') throw new Error('registerPanel: needs id and render()');
      announce(def);
      if (!panels[def.id]) order.push(def.id);
      panels[def.id] = def;
    },
    refresh: function (id) { out('refresh', { id: id || '' }); },
    input: function (id) { return inputs[id] === undefined ? '' : inputs[id]; },
    setInput: function (id, value) { inputs[id] = String(value); out('setInput', { id: id, value: String(value) }); },
    open: function (id) { out('open', { id: id }); },
    setStatusItem: function (node) { out('statusItem', { node: node || null }); },
    setPanelBadge: function (text) { out('panelBadge', { text: text == null ? '' : String(text) }); },
  };

  // uma passada só: um valor com {outro} dentro não é expandido de novo
  function translate(text, values) {
    var t = __tr(String(text));
    if (!values) return t;
    return t.replace(/\{([a-z0-9_]+)\}/g, function (m, k) { return Object.prototype.hasOwnProperty.call(values, k) ? String(values[k]) : m; });
  }
  function catalog() { return JSON.parse(__langs()); }
  var i18n = {
    t: translate,
    languages: function () { return catalog().list; },
    current: function () { return catalog().current; },
    set: function (id) { out('lang.set', { id: String(id) }); },
    register: function (def) {
      var strings = (def && def.strings) || {};
      var pairs = Object.keys(strings).map(function (k) {
        if (typeof strings[k] !== 'string') throw new Error(translate('language: translations must be text'));
        return [k, strings[k]];
      });
      out('lang.register', { id: String(def && def.id), name: String(def && def.name), strings: pairs });
    },
    registerGlossary: function (def) { out('lang.glossary', { entries: (def && def.entries) || [], patterns: (def && def.patterns) || [] }); },
  };

  function announce(def) {
    out('panel', { id: def.id, title: def.title || def.id, tooltip: def.tooltip || def.title || def.id, icon: def.icon || '', refreshMs: def.refreshMs || 0, backgroundMs: def.onBackground ? Math.max(2000, def.backgroundMs || 3000) : 0, place: def.place || 'popup' });
  }

  function ask(op, id, seq, name) {
    var r = JSON.parse(__agents(op, id === undefined ? '' : String(id), op === 'list' ? String(seq) : Number(seq) || 0, name === undefined ? '' : String(name)));
    if (r && r.error) throw new Error(r.error);
    return r;
  }

  var ced = {
    version: '1',
    i18n: i18n,
    exec: function (program, args) {
      return new Promise(function (resolve, reject) {
        var id = nextCall++;
        calls[id] = resolve;
        try { out('exec', { call: id, program: String(program), args: (args || []).map(String) }); }
        catch (e) { delete calls[id]; reject(e); }
      });
    },
    status: function (m) { out('status', { text: String(m) }); },
    log: function () { out('log', { text: Array.prototype.slice.call(arguments).join(' ') }); },
    workspace: { get root() { return __root(); } },
    ui: ui,
    agents: {
      projects: function () { return ask('projects'); },
      rejectTask: function (id, rejected) { ask(rejected ? 'reject' : 'restore', id); },
      resume: function (id) { ask('resume', id); },
      finish: function (id) { ask('finish', id); },
      rename: function (id, name) { return ask('name', id, 0, name); },
      tasks: function () { return ask('tasks'); },
      list: function (provider, project) { return ask('list', provider, project); },
      events: function (id, limit) { return ask('events', id, limit); },
      event: function (id, seq) { return ask('event', id, seq); },
    },
    // ---- construtores de interface (devolvem dados; o Ced desenha) ----
    col: function (children, opts) { return o('col', { children: children }, opts); },
    row: function (children, opts) { return o('row', { children: children }, opts); },
    right: function (children) { return { t: 'right', children: children }; },
    text: function (text, style, opts) { return o('text', { text: String(text), style: style || '' }, opts); },
    button: function (label, action, opts) { return o('button', { label: label, action: action }, opts); },
    ibtn: function (icon, action, opts) { return o('ibtn', { icon: icon, action: action }, opts); },
    item: function (opts) { return o('item', {}, opts); },
    section: function (id, title, children, opts) { return o('section', { id: id, title: title, children: children }, opts); },
    chip: function (text, opts) { return o('chip', { text: String(text) }, opts); },
    badge: function (text, color) { return { t: 'badge', text: String(text), color: color || '' }; },
    input: function (id, opts) { return o('input', { id: id }, opts); },
    textarea: function (id, opts) { return o('textarea', { id: id }, opts); },
    check: function (id, label, opts) { return o('check', { id: id, label: label }, opts); },
    tabs: function (items, active, action, opts) { return o('tabs', { items: items, active: active, action: action }, opts); },
    scroll: function (children, height) { return height === 'fill' ? { t: 'scroll', children: children, fill: true } : { t: 'scroll', children: children, height: height || 300 }; },
    code: function (text, height, opts) { return o('code', { text: String(text), height: height || 200 }, opts); },
    table: function (id, opts) { return o('table', { id: id }, opts); },
    diff: function (id, opts) { return o('diff', { id: id }, opts); },
    split: function (main, side, opts) { return o('split', { children: [main, side] }, opts); },
    graph: function (id, opts) { return o('graph', { id: id }, opts); },
    taskImage: function (task, version, opts) { return o('taskImage', { task: task, version: version }, opts); },
    machine: function () { return { t: 'machine' }; },
    sep: function () { return { t: 'sep' }; },
    spacer: function (size) { return { t: 'spacer', size: size || 8 }; },
    spinner: function (text) { return { t: 'spinner', text: text || '' }; },
  };
  g.ced = ced;

  // ---- ganchos chamados pelo Ced ----
  g.__ced_relang = function () { order.forEach(function (id) { guard(function () { announce(panels[id]); }); }); };
  g.__ced_panels = function () { return JSON.stringify(order); };
  g.__ced_render = function (id) {
    var p = panels[id];
    if (!p) return 'null';
    try { return JSON.stringify(p.render()); }
    catch (e) { fail(e); return JSON.stringify({ t: 'text', text: translate('Error while drawing: {e}', { e: e }), style: 'err' }); }
  };
  g.__ced_open = function (id) { var p = panels[id]; if (p && p.onOpen) guard(function () { return p.onOpen(); }); };
  g.__ced_file = function (id, path) { var p = panels[id]; if (p && p.onFile) guard(function () { return p.onFile(path); }); };
  g.__ced_close = function (id) { var p = panels[id]; if (p && p.onClose) guard(function () { return p.onClose(); }); };
  g.__ced_tick = function (id) { var p = panels[id]; if (p && p.onTick) guard(function () { return p.onTick(); }); };
  g.__ced_background = function (id) { var p = panels[id]; if (p && p.onBackground) guard(function () { return p.onBackground(); }); };
  g.__ced_fs = function (id) { var p = panels[id]; if (p) { var f = p.onFsChange || p.onTick; if (f) guard(function () { return f.call(p); }); } };
  g.__ced_event = function (id, action, payloadJson, inputsJson) {
    var p = panels[id];
    if (!p) return;
    try { inputs = JSON.parse(inputsJson || '{}'); } catch (_) {}
    var h = p.actions && p.actions[action];
    if (!h) { fail(translate('unknown action: {name}', { name: action })); return; }
    var payload; try { payload = JSON.parse(payloadJson); } catch (_) { payload = null; }
    guard(function () { return h(payload); });
  };
  g.__ced_inputs = function (inputsJson) { try { inputs = JSON.parse(inputsJson || '{}'); } catch (_) {} };
  g.__ced_resolve = function (call, resultJson) {
    var r = calls[call];
    if (!r) return;
    delete calls[call];
    r(JSON.parse(resultJson));
  };
})(globalThis);
