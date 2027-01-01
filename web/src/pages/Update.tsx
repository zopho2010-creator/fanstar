import {cancelUpdate, checkUpdate, fetchUpdate, installUpdate, useUpdate} from '@/device/update';
import {fileSize} from '@/lib/time';
import {StarRing} from '@/ui/Mark';
import {Btn} from '@/ui/parts';
import {attempt, notify, openPopup, Popup, useClose} from '@/ui/popups';

/** A newer version of the Android app, from being offered to being installed. It goes on loading when this is closed. */
function UpdateBox() {
  const {here, offer, state, done} = useUpdate(), close = useClose();
  if (!offer) return <Popup title="版本更新"><p className="dim pb-4 text-center text-[14px]">当前 {here}，已是最新版本</p></Popup>;
  const install = async () => { if (await installUpdate()) close(); else notify('请先允许繁星安装应用', {tone: 'danger'}); };
  const [title, text] = {
    offered: [`有新版本 ${offer.version}`, `当前 ${here}，安装包 ${fileSize(offer.size)}`],
    fetching: [`正在下载 ${offer.version}`, `${fileSize(done)}，共 ${fileSize(offer.size)}`],
    ready: [`${offer.version} 已下载`, '安装时繁星会关闭，聊天和登录都保留'],
    failed: [`${offer.version} 下载失败`, '请检查网络后重试'],
  }[state];
  return (
    <Popup title={title}>
      <div className="pb-2 text-center">
        {state === 'fetching' ? (
          <>
            <div className="mb-2 flex justify-center"><StarRing size={40} label="正在下载更新" /></div>
            <div className="meter my-3 h-2!" role="progressbar" aria-label="下载进度" aria-valuemin={0} aria-valuemax={offer.size} aria-valuenow={done}><i style={{width: `${Math.min(100, done / offer.size * 100)}%`}} /></div>
          </>
        ) : null}
        <p className="dim text-[14px] tabular-nums">{text}</p>
        {state === 'fetching' ? <Btn size="lg" wide className="mt-5" onClick={() => { cancelUpdate(); close(); }}>取消</Btn>
          : <div className="pairbtn mt-5"><Btn onClick={close}>以后再说</Btn><Btn kind="main" onClick={() => void (state === 'ready' ? attempt(install()) : fetchUpdate())}>{state === 'ready' ? '安装' : state === 'failed' ? '重试' : '更新'}</Btn></div>}
      </div>
    </Popup>
  );
}
export const offerUpdate = () => { openPopup(<UpdateBox />); };
export async function openUpdate() {
  if (useUpdate.getState().state === 'offered' && !await attempt(checkUpdate())) return;
  offerUpdate();
}
