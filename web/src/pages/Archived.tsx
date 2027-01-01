import {useMyBots} from '@/sync/select';
import {Face} from '@/ui/Face';
import {Empty, Page, Row} from '@/ui/parts';

export default function Archived() {
  const bots = useMyBots(true);
  return (
    <Page title="已归档的 Bot" up="/contacts">
      {bots.map(b => <Row key={b.id} chev to={`/bot/${b.id}`} lead={<Face id={b.id} size={44} />} t={b.name} sub={b.duty} />)}
      {bots.length ? null : <Empty>暂无已归档的 Bot</Empty>}
    </Page>
  );
}
