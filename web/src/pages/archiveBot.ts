import {api} from '@/api';
import {ask, attempt} from '@/ui/popups';

/** Only Bots are archived. The chat with one leaves the list and comes back with it. */
export async function archiveBot(bot: {id: string; name: string}) {
  if (!await ask({title: `归档 ${bot.name}？`, body: '任务将停止。聊天记录保留，可在通讯录中恢复。', yes: '归档', danger: false})) return;
  await attempt(api('PATCH', `/bots/${bot.id}`, {archived: true}), '已归档');
}
