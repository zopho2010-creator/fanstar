// What the gateway sends. Fields are only ever added; empty ones are left out.

export type Permission = 'read' | 'ask' | 'edits' | 'full';
export interface Person { id: string; name: string; avatar?: string | null; username?: string }
export interface Me { id: string; username: string; name: string; role: 'admin' | 'user'; avatar: string | null; about?: string; call_name?: string; wishes?: string; preferences: Record<string, unknown>; readonly?: boolean }
export interface Contact { kind: 'user' | 'bot'; id: string; state: 'friend' | 'removed' | 'blocked'; remark: string | null }
export interface FriendRequest { id: string; from_id: string; note: string; state: 'pending' | 'accepted' | 'ignored'; created_at: number }
/** What I keep about a chat; nobody else sees it. */
export interface Pref {
  chat_id: string; read_seq: number; mention_seq: number; hidden_before_seq: number;
  muted: boolean; pinned: boolean; gone: boolean;
  /** The place of a pinned chat; none until it was dragged somewhere. */
  sort: number | null;
  /** The topic that opens with the row of the Bot; none: the chat itself. */
  /** How I laid out the plugins beside it. */
  desk?: Tile[] | null;
}
export type TileSize = 'icon' | 'small' | 'wide' | 'large';
export interface Tile { id: string; size: TileSize }

/** `group`: whose model it is, when a program with models of several providers says so. */
export interface Choice { id: string; name: string; group?: string }
export interface Update { state: 'fetching' | 'waiting' | 'failed'; note: string }
export interface Program { path: string; version: string }
export interface Quota { group: string; models: string[]; minutes: number; left: number; resets_at: number | null }
export interface Account {
  id: string; name: string; state: 'ready' | 'signed_out' | 'signing_in' | 'checking';
  note: string; link: string | null; quotas: Quota[]; quota_at: number | null;
}
export interface Harness {
  id: string; name: string; version: string; state: 'ready' | 'signed_out' | 'missing_part' | 'failed' | 'checking'; note: string;
  models: Choice[]; model: string | null; efforts: Choice[]; effort: string | null; permissions: Permission[]; steer: boolean; ranges: boolean;
  /** It can be closed in, so that others in a group only look. */
  rooms?: boolean;
  /** It makes a conversation shorter by itself. */
  shortens?: boolean;
  /** Protocols of model APIs it can use instead of its own account. */
  apis?: string[];
  hidden?: boolean; programs?: Program[]; program?: string | null; accounts?: Account[]; login?: boolean; many?: boolean;
  /** The owner added it by its command. */
  custom?: boolean;
  updates?: boolean; updating?: boolean; update_note?: string; history?: boolean; remembered?: number;
}
export interface Model { id: string; name: string; images?: boolean; tools?: boolean; context?: number; output?: number; typed?: boolean }
export interface Balance { left: number | null; unit: string; at: number; way: string }
/** A model API: my own, or one I am allowed to use (then without address, balance and problem). The key never comes back. */
export interface Api {
  id: string; mine: boolean; name: string; protocol: 'openai' | 'anthropic'; base_url?: string; enabled: boolean; removed: boolean; models: Model[]; chosen: string[] | null;
  problem?: string; detail?: string; balance?: Balance; balance_from?: {path: string; field: string; unit: string}; created_at: number;
}
export type Awake = 'off' | 'work' | 'always';
export interface Machine {
  id: string; name: string; platform: string; version: string; protocol: number | null; harnesses: Harness[]; online: boolean;
  last_seen_at: number | null; created_at: number; removed: boolean; directories: string[];
  update_available?: boolean; update?: Update | null;
  /** It takes newer programs by itself; when it is kept from going to sleep; and whether its screen can be switched off. */
  auto_update?: boolean; awake?: Awake; screen?: boolean;
  /** It is recognised when it is added again, whatever its name. */
  known?: boolean;
}
/** My own Bot with everything I set. */
export interface Bot {
  id: string; owner_id: string; name: string; shape: number; color: number; duty: string; machine_id: string | null; harness: string | null; api_id: string | null; directory: string | null;
  model: string | null; effort: string | null; permission: Permission; joinable: boolean; pack_id: string | null; archived: boolean; deleted: boolean; created_at: number;
  account?: string | null;
  /** With so many tokens in its context it is made shorter; 0 or none: close to what the model can hold. */
  context_limit?: number | null;
  /** Who it is, in my words. Only I see it; `duty` is its first sentence. */
  persona: string;
  /** It runs on the computer of a friend. */
  lent?: boolean;
}
/** Enough to draw a Bot and say how it is. */
export interface Look { id: string; name: string; shape: number; color: number; machine_id?: string | null; archived?: boolean; work?: boolean }
/** A Bot as everybody in a chat with it sees it. */
export interface BotProfile {
  id: string; owner_id: string; name: string; shape: number; color: number; duty: string; model: string | null; effort: string | null; context_limit?: number | null; permission: Permission;
  archived: boolean; online?: boolean; machine_removed?: boolean; outdated?: boolean; harness?: Harness | null; pack?: {id: string; name: string} | null;
  /** Whether it works on a computer; and why its model API cannot be used at the moment. */
  computer?: boolean; off?: string | null;
}
export type Level = 'workspace' | 'folders' | 'commands';
export interface Folder { path: string; write: boolean }
/** What a friend may do on a computer of mine: have Bots of their own there. */
export interface MachineShare { machine_id: string; user_id: string; harnesses: string[]; level: Level; folders: Folder[]; show_quota: boolean; revoked: boolean }
/** A computer of a friend I may have Bots on, with the programs I may use. */
export interface SharedMachine { id: string; owner_id: string; name: string; platform: string; protocol: number | null; online: boolean; harnesses: Harness[]; level: Level; show_quota: boolean; revoked: boolean }
/** A Bot of a friend, as far as I may know it: it can come into a group we are both in. */
export interface FriendBot { id: string; name: string; shape: number; color: number; online: boolean; joinable: boolean }

export interface Member { kind: 'user' | 'bot'; id: string; nickname: string | null; duty?: string | null; left: boolean }
export interface TextPart { kind: 'text'; text: string; mentions?: string[] }
/** With `seconds` it is a voice message; `text` is what was said in it, once something has written it down. `held`: it is on the computer of the Bot that sent it. */
export interface FilePart { kind: 'file'; id: string; name: string; mime: string; size: number; width: number | null; height: number | null; seconds?: number; text?: string; held?: boolean }
export interface EventPart { kind: 'event'; event: 'friends' | 'created' | 'added' | 'removed' | 'left' | 'renamed' | 'placed' | 'note' | 'not_shared' | 'branched' | 'imported' | 'compacted' | 'compact_undone' | 'brief'; by: string; who: string[]; text: string; about?: string; /** `note`: the topic it tells of. */ topic?: string; /** `compacted`: tokens. */ before?: number; after?: number }
export interface BotCard { kind: 'card'; type: 'bot'; id: string; name: string; shape: number; color: number; text: string }
export interface TaskCard { kind: 'card'; type: 'task'; id: string; place: string; name: string; icon: string; color: number; text: string }
export interface ComponentCard { kind: 'card'; type: 'component'; id: string; version: number; name: string; icon: string; color: number; text: string }
export interface HandoverCard { kind: 'card'; type: 'handover'; id: string; name: string; shape: number; color: number; messages: number; files: number; text: string }
export interface MachineCard { kind: 'card'; type: 'machine'; id: string; name: string; text: string }
export type CardPart = BotCard | MachineCard | ComponentCard | TaskCard | HandoverCard;
export interface EndedPart { kind: 'ended'; state: RunState; reason: string | null }
/** What a friend left with my assistant: `lines` as they said it, the text beside it in order. */
export interface LetterPart { kind: 'letter'; user_id: string; name: string; chat_id: string; from: number; to: number; count: number; begin: number; end: number; lines: string[] }
/** Several messages passed on together, each under the name of who said it where they come from. In a quote `items` is empty. */
export interface RecordItem { from: {name: string; avatar?: string; bot?: {shape: number; color: number}}; at: number; parts: Part[] }
export interface RecordPart { kind: 'record'; title: string; items: RecordItem[] }
export type Part = LetterPart | RecordPart | TextPart | FilePart | EventPart | CardPart | EndedPart;
export interface Reaction { emoji: string; users: string[] }
export interface Quote { id: string; seq: number; sender_kind: Message['sender_kind']; sender_id?: string; part?: Part; recalled: boolean }
export interface Message {
  id: string; seq: number; sender_kind: 'user' | 'bot' | 'system'; sender_id?: string;
  parts: Part[]; client_id?: string; created_at: number; recalled: boolean; quote?: Quote; reactions?: Reaction[];
}

export type RunState = 'starting' | 'running' | 'waiting' | 'done' | 'failed' | 'stopped' | 'unknown';
export interface Run {
  id: string; bot_id: string; session_id: string; goes_on?: boolean; state: RunState; reason?: string; detail?: string; requested_by: string; decider_id: string;
  stop_requested: boolean; yields: boolean; created_at: number; progress_at?: number; ended_at?: number; usage?: Record<string, number>;
  model?: string; ran_on?: string; effort?: string; permission: Permission; replies?: Array<{message_id: string; from_pos: number}>;
}
export interface Diff { path: string; old: string; new: string }
export type Answer = {option: string} | {values: Record<string, unknown>} | 'decline';
interface Answered { answer?: Answer | null; answered_by?: string }
export interface Ask extends Answered {
  kind: 'ask'; about: 'permission' | 'question'; title: string; detail: string; cut?: boolean; tool: string; paths: string[]; diffs: Diff[];
  options: Array<{id: string; name: string; kind: string}>; fields: Schema | null; closed: boolean;
}
export interface Schema { type?: string; title?: string; description?: string; properties?: Record<string, Schema>; required?: string[]; enum?: string[]; enumNames?: string[]; oneOf?: Array<{const: string; title?: string}>; anyOf?: Array<{const: string; title?: string}>; items?: Schema; default?: unknown }
export interface StepBody { kind: 'step'; id?: string | null; title: string; tool: string; status: 'running' | 'done' | 'failed'; paths: string[]; parent?: string | null; source?: {kind: string; name: string; source: Source}; more?: boolean; output?: string; diffs?: Diff[]; /** What a command is for; all of it; and which of these lack their end. */ about?: string; command?: string; cut?: Array<'command' | 'output' | 'diffs'>; pictures?: Array<{held: string; mime: string; width: number; height: number}>; at?: number; took?: number }
export interface Plan { kind: 'plan'; items: Array<{text: string; state: 'open' | 'doing' | 'done'}> }
export type Body = {kind: 'text'; text: string} | {kind: 'thought'; text: string} | Notice | StepBody | Plan | Ask;
/** `compacted` tells how it goes, and how many tokens there were before and after. */
export interface Notice { kind: 'notice'; code: string; text: string; status?: StepBody['status']; before?: number; after?: number }
export interface RunPart { run_id: string; pos: number; body: Body }
/** A message a Bot has to answer; without a run it still waits. */
export interface Due {
  message_id: string; bot_id: string; turn: number; seq: number; session_id: string; goes_on?: boolean; run_id?: string; root_id: string; via: 'user' | 'relay' | 'summary';
  hop: number; from_bot?: string; requested_by: string; dropped: boolean; hurry: boolean; late?: boolean;
}
export interface SharedStatus { pushed: boolean; branch?: string; trouble?: string; detail?: string }
export interface Slot {
  bot_id: string; session_id: string; goes_on?: boolean; model: string | null; effort: string | null; permission: Permission | null; directory: string | null;
  branch: Branch | null; paused: boolean; previous_id: string | null; session_model: string | null; session_effort: string | null; fresh: boolean;
  session_title?: string | null; context_limit?: number | null; repo?: string | null; shared?: SharedStatus | null; show_quota?: boolean; for_members?: boolean; context?: {used?: number; size?: number | null; model?: string | null} | null;
  /** What it left running, by the time of the server. */
  behind?: Behind[] | null;
}
export interface Behind { id: string; name: string; at: number }
export interface Branch { name: string; head?: string; ahead: number; files: number; note?: string; /** Something in its checkout is not committed yet. */ unsaved?: boolean }
export interface Group { coordinator_id: string | null; relay_limit: number; worktrees: boolean; panel_locked: boolean; repo: string | null; goal: string }
export interface Round { root_id: string; hops: number; allowed: number }
/** A Bot suggests handing work to another Bot; a person decides. */
export interface Proposal { id: string; run_id: string; bot_id: string; to_bot: string; note: string; state: 'open' | 'done' | 'ignored' }

/** What a Bot would do outside this chat in my name, until I agree or not. */
interface Offered { id: string; run_id: string; bot_id: string; state: Proposal['state'] }
/** To a chat, or to a friend there is none with in my list; `messages` of this chat are passed on with it. */
export interface MessageOffer extends Offered { kind: 'message'; what: {chat: string | null; user: string | null; name: string; text: string; messages: string[]} }
export interface GroupOffer extends Offered { kind: 'group'; what: {title: string; users: string[]; bots: string[]} }
/** Only what becomes different. An empty account is the login of the computer. */
export interface BotOffer extends Offered { kind: 'bot'; what: {id: string; name?: string; persona?: string; model?: string; effort?: string; account?: string} }
export type Offer = MessageOffer | GroupOffer | BotOffer;

/** Something one Bot knows, alone with me (`bot`) or in one group (`member`, its place is `group/Bot`); or what a Bot proposes for the
    text all my Bots know (`user`) or for what a group is for (`intro`). A list has only the beginning of a long one. */
export interface Memory {
  id: string; scope: 'user' | 'bot' | 'member' | 'intro'; place_id: string; text: string; always: boolean; pending: boolean; deleted: boolean;
  by_kind: 'user' | 'bot'; by_id: string; source: {chat_id?: string; seq?: number; run_id?: string; import?: string}; created_at: number; updated_at: number;
  /** Since the run it is shown for. */
  changed?: boolean;
  /** Saved in place of an earlier one. */
  instead?: boolean;
}
/** How many memories a run was given, and how many it saved. */
export interface Uses { run_id: string; count: number; saved?: number }

// ---- the library

export type Source = 'pack' | 'fan' | 'account' | 'machine' | 'builtin';
/** A skill or an MCP server of mine; its contents and versions are read when it is opened. Secrets only say whether they are set. */
export interface Ability {
  id: string; kind: 'skill' | 'mcp'; name: string; about: string; license: string; source?: string; only_for?: string | null; looks: boolean; version: number;
  secrets: Array<{name: string; set: boolean}>; proposed_by?: string | null; why?: string; removed?: boolean; builtin?: boolean;
}
export interface Launch { command?: string; args?: string[]; env?: Record<string, string>; url?: string; headers?: Record<string, string> }
export type AbilityBody = Launch & {files?: Array<{path: string; data: string}>};
export interface AbilityDetail { version: number; versions: Array<{version: number; created_at?: number}>; body: AbilityBody }
/** Skills and MCP servers by their ids, for as many Bots as one likes. */
export interface Pack { id: string; name: string; items: string[]; removed?: boolean }
export interface StockItem { kind: 'skill' | 'mcp' | 'plugin' | 'app' | 'tool'; name: string; source: Source; state: 'ready' | 'unknown' | 'missing' | 'failed' | 'refused'; note?: string; tools?: string[] }
/** What can be typed with a `/` where a Bot works. */
export interface Command { name: string; run: string; about?: string; hint?: string; skill?: boolean }
/** What a Harness said it has; `unread` are the kinds it says nothing about. */
export interface Stock { items: StockItem[]; unread: Array<StockItem['kind']> }
export interface BotStock {
  inventory: Stock | null; at?: number; pack: {id: string; name: string} | null; permission: Permission; problems: Array<{code: string; text: string}>;
}

// ---- the sidebar

export interface Icon { name: string; icon: string; color: number }
/** One component in one chat. Its contents are read when it is opened; `items_rev` says how new they are. */
export interface Placement extends Icon {
  id: string; component_id: string; version: number; hash: string; sub: string; sort: number; placed_by: string | null; items_rev: number; created_at: number; removed_at: number | null; native: boolean;
  disabled?: boolean; disabled_reason?: string | null; listed_state?: 'listed' | 'unlisted' | null; latest_version?: number; has_update?: boolean;
  /** It shows something on the desk without being opened. */
  card?: boolean;
}
/** What a run did to the contents of a component. */
export interface Change { id: string; placement_id: string; run_id?: string; by_kind: 'user' | 'bot'; by_id: string; added: number; changed: number; removed: number; undone: boolean; created_at: number }
/** Made by a Bot: everybody in the chat may look at it, `user_id` asked for it and alone can add it; with a component once it was taken. */
export interface Draft extends Icon { id: string; run_id: string; user_id?: string; component_id: string | null; hash: string; created_at: number }
export type FieldType = 'text' | 'long' | 'number' | 'bool' | 'date' | 'moment' | 'choice' | 'member' | 'image' | 'images' | 'texts';
export interface Field { type: FieldType; name?: string; required?: boolean; choices?: Choice[]; default?: unknown; unit?: string; hidden?: boolean; pos?: number; suggest?: string[] }
export interface Collection { name: string; about: string; title: string; fields: Record<string, Field>; tasks?: boolean; remind?: {at: string; who: string | null} }
export interface Manifest extends Icon {
  about: string; format: number; collections: Record<string, Collection>; permissions: string[]; hosts: string[]; sample: Record<string, Fields[]>; license: string; news: string; native?: boolean;
  card?: {style: 'list' | 'number' | 'image'; collection: string; field?: string; done?: Fields[]} | null;
}
export type Fields = Record<string, unknown>;
export interface Item { collection: string; id: string; body: Fields; by_kind: 'user' | 'bot'; by_id: string; created_at: number; updated_at: number; deleted: boolean }
export interface Edit { collection: string; id?: string; fields?: Fields | null }

export interface UserNews {
  type: 'user'; rev: number; reset: boolean; me: Me | null; prefs: Pref[]; contacts: Contact[]; requests: FriendRequest[]; people: Person[];
  machines: Machine[]; bots: Bot[]; machine_shares?: MachineShare[]; shared_machines?: SharedMachine[]; memory?: {rev: number; pending: number; bots: Record<string, number>} | null; abilities: Ability[]; packs: Pack[]; apis: Api[];
}
export interface Work { runs: Run[]; parts: RunPart[]; dues: Due[]; changes: Change[]; drafts: Draft[]; uses: Uses[]; proposals: Proposal[]; offers?: Offer[] }
export interface ChatNews extends Work {
  type: 'chat'; id: string; rev: number; reset: boolean; kind: 'direct' | 'group'; title: string | null; owner_id: string | null; last_seq: number;
  /** A topic: the chat with the Bot it belongs to. */
  parent_id?: string | null;
  /** I talk to the assistant of a friend; it is kept until then. */
  guest_until?: number | null;
  members: Member[]; messages: Message[]; people: Person[]; bots: BotProfile[]; group: Group | null; rounds: Round[]; slots: Slot[]; placements: Placement[];
}
export interface Older extends Work { messages: Message[]; more: boolean }
/** How the face of a Bot moves until it says something; `any`: one of the others by chance. */
export type Motion = 'look' | 'hop' | 'sway' | 'breathe' | 'roll' | 'any';
export type News = UserNews | ChatNews | {type: 'ready'; lines?: string[]; motion?: Motion; speech?: boolean} | {type: 'signed_out'};
