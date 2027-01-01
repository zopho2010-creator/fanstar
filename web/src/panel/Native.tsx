import {ServerGlance} from '@/pages/ServerPage';
import type {Placement} from '@/protocol';
import type {Chat} from '@/sync/store';
import {Empty} from '@/ui/parts';
import {STATUS} from './layout';
import {Status} from './status';

/** The plugins fan draws itself, because they show what no plugin may read. */
export function Native({chat, placement}: {chat: Chat; placement: Placement}) {
  switch (placement.component_id) {
    case STATUS: return <Status chat={chat} />;
    case 'c_server': return <ServerGlance />;
    default: return <Empty>暂无内容</Empty>;
  }
}
