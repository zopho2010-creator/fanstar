import {api} from '@/api';
import type {Bot} from '@/protocol';
import {useStore, type Chat} from '@/sync/store';
import {editName, editText} from '@/ui/edit';

// Every name that can be changed is changed here, wherever it stands.

export const renameBot = (bot: Bot) => editName(bot.name, name => api('PATCH', `/bots/${bot.id}`, {name}));
export const renameMachine = (machine: {id: string; name: string}) => editName(machine.name, name => api('PATCH', `/machines/${machine.id}`, {name}));
export const renameGroup = (chat: Chat) => editName(chat.title ?? '', title => api('PATCH', `/groups/${chat.id}`, {title}), {title: '群名称'});
export const renameTopic = (chat: Chat) => editName(chat.title ?? '', title => api('PATCH', `/chats/${chat.id}`, {title}), {title: '话题名称'});
/** What I call a friend; nobody else sees it. */
export const editRemark = (id: string) => editText({title: '备注', value: useStore.getState().contacts[id]?.remark ?? '', max: 30, empty: true, hint: '仅自己可见', save: remark => api('PATCH', `/contacts/user/${id}`, {remark})});
