import {useParams} from 'react-router-dom';
import {api} from '@/api';
import {useStore} from '@/sync/store';
import {Empty, Page} from '@/ui/parts';
import {attempt} from '@/ui/popups';
import {SetupRows} from './BotForm';

/** Where and with what a Bot runs. Nobody needs this page to talk to one. */
export default function BotAdvanced() {
  const {id = ''} = useParams(), bot = useStore(s => s.bots[id]);
  if (!bot || bot.deleted) return <Page title="运行" up="/contacts"><Empty>未找到该 Bot</Empty></Page>;
  return <Page title="运行" up={`/bot/${id}`}><SetupRows setup={bot} change={what => attempt(api('PATCH', `/bots/${id}`, what))} /></Page>;
}
