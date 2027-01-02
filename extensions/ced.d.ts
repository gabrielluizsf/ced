// Tipos da API de extensões do Ced. Extensões são TypeScript: o Ced converte (Oxc) e executa (Boa).
// Tudo que a extensão faz no mundo exige permissão declarada em extension.json.

type Color = 'fg' | 'dim' | 'accent' | 'accent2' | 'ok' | 'warn' | 'err' | 'blue' | 'purple' | 'orange' | (string & {});

interface ExecResult { code: number; ok: boolean; stdout: string; stderr: string; timedOut: boolean }

interface Action { icon: string; action: string; payload?: unknown; tip?: string; kind?: 'danger' | 'primary'; confirm?: string; enabled?: boolean }

type Lead =
  | { kind: 'letter'; text: string; color?: Color }
  | { kind: 'icon'; icon: string; color?: Color }
  | { kind: 'avatar'; text: string }
  | { kind: 'dot'; color?: Color; line?: 'top' | 'bottom' | 'both' | 'none' }
  | Lanes;

/** Linha entre duas colunas: 'in' = do topo até o ponto, 'out' = do ponto até embaixo, 'pass' = atravessa. */
interface LaneLine { from: number; to: number; part: 'in' | 'out' | 'pass'; color?: Color }
/** Pedaço de uma árvore de ramos. `lanes`: total de colunas, igual em todas as linhas; `ring`: destaque; `hollow`: ponto vazado. */
interface Lanes { kind: 'lanes'; lane: number; lanes: number; lines: LaneLine[]; color?: Color; ring?: boolean; hollow?: boolean }

interface ChipOpts { icon?: string; color?: Color }
interface ItemOpts {
  title: string; detail?: string; subtitle?: string; lead?: Lead;
  badges?: Node[]; actions?: Action[]; action?: string; payload?: unknown;
  selected?: boolean; dim?: boolean; mono?: boolean; bold?: boolean; alwaysActions?: boolean;
  /** Árvore: nível de recuo (0 = raiz) e, numa pasta, a seta de aberta ou fechada. A extensão decide o que aparece dentro. */
  depth?: number; fold?: 'open' | 'closed';
}

interface Node { t: string; [k: string]: unknown }

/** Uma linha de `ced.diff`. 'chg' = removida à esquerda e acrescentada à direita; 'gap' = aviso em `l` de trecho omitido. */
interface DiffRow { k: 'ctx' | 'del' | 'add' | 'chg' | 'gap'; a?: number; b?: number; l?: string; r?: string }

interface TabItem { id: string; label?: string; icon?: string; tip?: string; badge?: string }

interface PanelDef {
  id: string;
  title: string;
  tooltip?: string;
  /** Nome do arquivo SVG da extensão (ex.: "icon.svg"). */
  icon?: string;
  /** Se > 0, `onTick` é chamado nesse intervalo enquanto o painel estiver aberto (atualização automática). */
  refreshMs?: number;
  /** Intervalo de `onBackground`, em ms (mínimo 2000; padrão 3000). */
  backgroundMs?: number;
  /** 'popup' (padrão): janela centralizada. 'tab': aba ao lado dos arquivos abertos. */
  place?: 'popup' | 'tab';
  render(): Node;
  /** Ações disparadas pela interface (`action: "nome"`). */
  actions?: { [name: string]: (payload: any) => unknown };
  onOpen?(): unknown;
  onClose?(): unknown;
  /**
   * O usuário abriu um arquivo com um dos nomes de `"opens"` (extension.json, ex.: `["db"]`; pede ui:"panel").
   * O painel é aberto e recebe o caminho completo, no lugar do editor. Imagens e linguagens que o Ced conhece ficam no editor.
   */
  onFile?(path: string): unknown;
  onTick?(): unknown;
  /** Com o painel fechado: a cada `backgroundMs` e quando algo muda nos arquivos. Só para manter o número do botão (`setPanelBadge`); faça o mínimo. */
  onBackground?(): unknown;
  /** Algo mudou nos arquivos do projeto. Padrão: chama `onTick`. */
  onFsChange?(): unknown;
}

/** Um agente do Claude Code, do Codex ou do OpenCode: a sessão principal (sem `parent`) ou um subagente. */
interface Agent {
  provider: 'claude' | 'codex' | 'opencode';
  /** Pasta em que a conversa principal começou. */
  project: string;
  id: string; parent: string | null; session: string; title: string; role: string; model: string; effort: string;
  /** Nome que o usuário deu ("" = nenhum). */
  name: string;
  state: 'working' | 'waiting' | 'done' | 'stopped'; live: boolean; cwd: string; started: number; updated: number;
  /** Tokens na última chamada ao modelo. */
  context: number; tools: number;
  /** O que está executando agora. */
  now: AgentEvent | null;
}
interface AgentProject { provider: Agent['provider']; path: string; agents: number; working: number; live: boolean; updated: number }
/** Em `list` e `events`, `text` vem só com a primeira linha; `event` traz tudo e a saída (`result`). */
interface AgentEvent {
  seq: number; at: number; kind: 'user' | 'say' | 'tool' | 'message' | 'report' | 'notice'; tool: string; title: string; text: string;
  ok: boolean | null; ms: number | null; incoming: boolean; running: boolean; result?: string | null;
}
/** Um passo: `expect` = segundos previstos (0 = não se sabe); `you` = espera o usuário. */
interface TaskStep { name: string; state: 'todo' | 'running' | 'done' | 'failed'; note: string; start: number; end: number; you: boolean; guess: number; expect: number }
/** Tarefa anunciada por um agente. `path` é a pasta do projeto; `image` muda a cada imagem nova (0 = nenhuma). */
interface AgentTask { id: string; project: string; path: string; title: string; steps: TaskStep[]; begun: number; updated: number; image: number; source: string; rejected: boolean; /** Conversa que faz a tarefa ("" = não se sabe). */ session: string }
interface AgentLink extends AgentEvent { from: string; to: string; owner: string }

interface GraphNode { id: string; parent?: string | null; title: string; subtitle?: string; caption?: string; icon?: string; color?: Color; pulse?: boolean; dim?: boolean }
interface GraphEdge { from: string; to: string; label?: string; color?: Color; pulse?: boolean; dashed?: boolean }

interface Ced {
  version: string;
  /** Executa um programa (sem shell) na pasta do projeto. Exige permissions.exec com o nome do programa. */
  exec(program: string, args?: string[]): Promise<ExecResult>;
  /** Mensagem na barra de status. Exige ui:"status". */
  status(msg: string): void;
  log(...a: unknown[]): void;
  workspace: { readonly root: string };
  /**
   * Idiomas da interface. O texto em inglês é a chave; sem tradução, ele mesmo aparece.
   * `register`, `registerGlossary` e `set` exigem ui:"language"; o inglês ("en") é embutido e não pode ser substituído.
   * Uma extensão com essa permissão não tem o próprio código traduzido automaticamente.
   */
  i18n: {
    /** Só valores de texto, com os mesmos marcadores `{nome}` da chave. Um dado inválido rejeita o registro inteiro. */
    register(language: { id: string; name: string; strings: { [english: string]: string } }): void;
    languages(): { id: string; name: string }[];
    current(): string;
    /** Troca o idioma e grava a escolha. Não vale durante a carga da extensão. */
    set(id: string): void;
    /**
     * Ensina palavras e moldes ao tradutor offline (o Ced não traz nenhum). `pos`: n, n+ (plural por padrão), v, a, a<
     * (antes do substantivo), r, d, c, o, b, p, j, m, g, f, s, w. Cada idioma ("en", "pt", "es", "zh"…): formas separadas
     * por ";"; substantivo "palavra/m|f/plural"; verbo "infinitivo/particípio/gerúndio". Moldes: `{ en: 'Failed to {X}', pt: 'Falha ao {X}' }`.
     */
    registerGlossary(glossary: {
      entries?: { pos: string; [language: string]: string }[];
      patterns?: { en?: string; pt?: string; es?: string; zh?: string }[];
    }): void;
    /** Traduz um texto da própria extensão; `values` preenche os `{nome}`. Não exige permissão. */
    t(text: string, values?: { [name: string]: string | number }): string;
  };
  /** Agentes do Claude Code, do Codex e do OpenCode nesta máquina. Exige permissions.agents:"read"; os que mudam algo, "manage". */
  agents: {
    /** Provedores e projetos com agentes: os abertos agora primeiro, depois os mais recentes. `ready`: já leu os registros. */
    projects(): { ready: boolean; projects: AgentProject[] };
    /** Continua uma conversa fechada num terminal livre do Ced. Exige "manage". */
    resume(id: string): void;
    /** Dá por acabado o trabalho de uma conversa fechada: ela sai da lista. Exige "manage". */
    finish(id: string): void;
    /** Dá um nome ao agente, guardado no Ced, e devolve o nome já limpo (até 40 letras; "" tira). Exige "manage". */
    rename(id: string, name: string): string;
    /** Exige "manage". Manda uma tarefa para as reprovadas ou traz de volta. */
    rejectTask(id: string, rejected: boolean): void;
    /** Tarefas do último mês, da mais nova para a mais antiga. */
    tasks(): AgentTask[];
    /** Agentes de um projeto e as mensagens entre eles. */
    list(provider: string, project: string): { agents: Agent[]; links: AgentLink[] };
    /** Os `limit` mais recentes (padrão: todos os guardados), do mais antigo para o mais novo. */
    events(id: string, limit?: number): AgentEvent[];
    event(id: string, seq: number): AgentEvent | null;
  };
  ui: {
    /** Cria um botão na barra superior que abre um painel. Exige ui:"panel". */
    registerPanel(def: PanelDef): void;
    /** Mantém um componente na barra de status (null tira). Exige ui:"status". */
    setStatusItem(node: Node | null): void;
    /** Mostra um contador circular no botão da extensão. Exige ui:"panel". */
    setPanelBadge(text: string | number | null): void;
    /** Redesenha o painel. */
    refresh(id?: string): void;
    input(id: string): string;
    setInput(id: string, value: string): void;
    open(id: string): void;
  };
  /**
   * `back`, só no nó de fora da tela: ação que volta à tela anterior. A janela fica sem o X e o Esc chama essa ação;
   * se ela não sair da tela na hora, o Esc fecha o painel.
   */
  col(children: Node[], opts?: { gap?: number; back?: string }): Node;
  row(children: Node[], opts?: { gap?: number; wrap?: boolean }): Node;
  right(children: Node[]): Node;
  text(text: string, style?: 'title' | 'h2' | 'dim' | 'mono' | 'small' | Color, opts?: { strong?: boolean }): Node;
  button(label: string, action: string, opts?: { kind?: 'primary' | 'danger'; payload?: unknown; confirm?: string; tip?: string; enabled?: boolean; small?: boolean }): Node;
  ibtn(icon: string, action: string, opts?: { label?: string; tip?: string; kind?: 'primary' | 'danger'; payload?: unknown; confirm?: string; enabled?: boolean }): Node;
  item(opts: ItemOpts): Node;
  section(id: string, title: string, children: Node[], opts?: { count?: number; open?: boolean; actions?: Action[] }): Node;
  chip(text: string, opts?: ChipOpts): Node;
  badge(text: string, color?: Color): Node;
  input(id: string, opts?: { hint?: string; value?: string; action?: string; width?: number }): Node;
  textarea(id: string, opts?: { hint?: string; value?: string; rows?: number; action?: string }): Node;
  check(id: string, label: string, opts?: { checked?: boolean }): Node;
  /** `scroll`: rola para o lado quando as abas não cabem. */
  tabs(items: TabItem[], active: string, action: string, opts?: { scroll?: boolean }): Node;
  scroll(children: Node[], height?: number | 'fill'): Node;
  /** `rail`: continua ao lado do texto as linhas de uma árvore de ramos (`lead.kind: 'lanes'`). */
  code(text: string, height?: number, opts?: { rail?: { lanes: number; lines: LaneLine[] } }): Node;
  /** Área principal e um painel lateral que o usuário redimensiona (embaixo, se a janela for estreita). `side`: de que lado fica (padrão: direita). */
  split(main: Node, side: Node, opts?: { width?: number; side?: 'left' | 'right' }): Node;
  /**
   * Tabela de dados: cabeçalho fixo, rolagem nos dois eixos, só as linhas visíveis são desenhadas.
   * `null` aparece como NULL; passar o mouse mostra a célula inteira; clicar copia. `height` padrão: 300.
   */
  table(id: string, opts: { columns: string[]; rows: (string | null)[][]; height?: number | 'fill' }): Node;
  /**
   * Antes e depois de um texto, com números de linha (`a` antigo, `b` novo) e só as linhas visíveis desenhadas.
   * `split`: lado a lado, com `l` à esquerda e `r` à direita; senão, uma coluna só com o texto em `l`.
   * `height` padrão: 300.
   */
  diff(id: string, opts: { rows: DiffRow[]; split?: boolean; height?: number | 'fill' }): Node;
  /** Grafo com zoom e arrasto, no espaço disponível. `action` recebe `{ id }`; `edgeAction`, `{ from, to }`. */
  graph(id: string, opts: { nodes: GraphNode[]; edges?: GraphEdge[]; selected?: string; action?: string; edgeAction?: string }): Node;
  /** Uso e temperatura da CPU e memória livre. O Ced atualiza sozinho; a extensão não recebe os números. */
  machine(): Node;
  /** Imagem mais recente de uma tarefa; clicar abre a original. */
  taskImage(task: string, version: number, opts?: { source?: string; height?: number }): Node;
  sep(): Node;
  spacer(size?: number): Node;
  spinner(text?: string): Node;
}

declare const ced: Ced;
