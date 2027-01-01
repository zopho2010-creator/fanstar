// The branches around the folder of a Bot as rows and lines: the newest on top, the main folder at the left.

export interface Twig {
  name: string; head: string;
  /** Times are in seconds, as Git has them. */
  at: number; files: number; ahead: number; unsaved: number; merged: boolean;
  /** The commits of the main folder where it left, and where it came back; without the first one that is longer ago than was looked. */
  from: string | null; into: string | null;
  /** The topic it belongs to; `made`: a Bot made it there itself. */
  of?: Maker;
}
export interface Maker { chat_id: string; bot_id: string; title: string; made: boolean }
export interface Known { name: string; at: number; of?: Maker }
export interface Commit { id: string; at: number; title: string }
export interface Tree {
  git: true; folder: string; main: {on: string; commit?: string | null; at?: number | null; unsaved: number};
  /** The branch this topic works in; without one it works in the folder itself. */
  own: string | null; commits: Commit[]; branches: Twig[]; open: Known[]; merged: Known[];
}
export interface Plain { git: false; folder: string | null; entries: Array<{name: string; folder: boolean; git: boolean}>; more: number }

export type TreeRow = {kind: 'main'} | {kind: 'commit'; commit: Commit} | {kind: 'branch'; branch: Twig};
/** `from` and `into` are rows; a line whose beginning is not known goes on past the last one. */
export interface Lane { branch: Twig; row: number; from: number; into: number | null; lane: number }

export function layout({commits, branches}: Pick<Tree, 'commits' | 'branches'>) {
  const index = (id: string | null) => (id === null ? -1 : commits.findIndex(c => c.id === id));
  // Each stands by its time, but always above where it left and below where it came back.
  const placed = branches.map(branch => {
    const from = index(branch.from), last = from < 0 ? commits.length : from;
    let before = branch.into === null ? 0 : index(branch.into) + 1;
    while (before < last && commits[before].at > branch.at) before++;
    return {branch, before};
  }).sort((a, b) => a.before - b.before || b.branch.at - a.branch.at);
  const rows: TreeRow[] = [], where = new Map<string, number>();
  for (let k = 0; k <= commits.length; k++) {
    for (const {branch} of placed.filter(p => p.before === k)) rows.push({kind: 'branch', branch});
    if (k < commits.length) { where.set(commits[k].id, rows.length); rows.push(k ? {kind: 'commit', commit: commits[k]} : {kind: 'main'}); }
  }
  if (!commits.length) rows.unshift({kind: 'main'});
  const ends: number[] = [], lines: Lane[] = [];
  rows.forEach((r, row) => {
    if (r.kind !== 'branch') return;
    const from = where.get(r.branch.from ?? '') ?? rows.length, into = r.branch.into === null ? null : where.get(r.branch.into) ?? null;
    lines.push({branch: r.branch, row, from, into, lane: 0});
  });
  // Side by side only where they would cross.
  for (const line of lines.toSorted((a, b) => (a.into ?? a.row) - (b.into ?? b.row))) {
    const begin = line.into ?? line.row, free = ends.findIndex(end => end <= begin);
    line.lane = free < 0 ? ends.length : free;
    ends[line.lane] = line.from;
  }
  return {rows, lines, lanes: ends.length, main: rows.findIndex(r => r.kind === 'main')};
}

/** Which row is the one this topic works in: the newest it has something new in, else its own, else the folder. */
export function hereOf(tree: Tree, chat: string, bot: string): string | null {
  const mine = tree.branches.filter(b => b.of?.chat_id === chat && b.of.bot_id === bot).toSorted((a, b) => b.at - a.at);
  return (mine.find(b => !b.merged && (b.files || b.ahead)) ?? mine.find(b => b.name === tree.own))?.name ?? null;
}
export const stateOfBranch = (b: Pick<Twig, 'merged' | 'files' | 'ahead' | 'into'>) => (b.merged ? (b.into ? '已合并' : '无未合并的改动') : b.files ? `${b.files} 个文件未合并` : b.ahead ? `${b.ahead} 次提交未合并` : '无未合并的改动');
