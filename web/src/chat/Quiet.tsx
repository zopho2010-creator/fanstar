import {useStore, type Chat} from '@/sync/store';
import {Row, Toggle} from '@/ui/parts';
import {setPrefs} from './prefs';

export function Quiet({chat}: {chat: Chat}) {
  const muted = useStore(s => s.prefs[chat.id]?.muted ?? false);
  return <Row s t="免打扰" right={<Toggle on={muted} onChange={muted => setPrefs(chat, {muted})} label="免打扰" />} />;
}
