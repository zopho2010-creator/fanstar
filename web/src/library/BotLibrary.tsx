import {useNavigate} from 'react-router-dom';
import {Plus} from 'lucide-react';
import {api} from '@/api';
import {useStore} from '@/sync/store';
import {Card, Empty, Gap, Ic, Page} from '@/ui/parts';
import {attempt} from '@/ui/popups';
import {HolderRoutes, HolderTabs, useId, useKindTab} from './Items';
import {PackRow} from './PackRow';
import {NAME} from './parts';

/** What a Bot can do beside what its program has: one pack. */
export default function BotLibrary() {
  const id = useId(), go = useNavigate(), bot = useStore(s => s.bots[id]), pack = useStore(s => s.packs[bot?.pack_id ?? '']), at = `/bot/${id}/abilities`, [kind, setKind] = useKindTab();
  if (!bot) return <Page title="能力包" up="/contacts"><Empty>未找到该 Bot</Empty></Page>;
  const holder = {at, bot: id, pack: pack?.removed ? undefined : pack};
  return (
    <HolderRoutes holder={holder}>
      <Page title="能力包" up={`/bot/${id}`} right={<Ic icon={Plus} label={`添加 ${NAME[kind]}`} onClick={() => go(`${at}/${kind}/add`)} />}>
        <Card><PackRow t="当前能力包" value={bot.pack_id} change={pack_id => void attempt(api('PATCH', `/bots/${id}`, {pack_id}))} /></Card>
        <Gap />
        <HolderTabs holder={holder} kind={kind} onKind={setKind} />
      </Page>
    </HolderRoutes>
  );
}
