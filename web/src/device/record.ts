// The microphone. An app shell brings its own; the pages only know this shape.

export interface Recording { file: File; seconds: number }
export interface Recorder { stop: () => Promise<Recording>; cancel: () => void }

/** The first the browser can write; the first one plays everywhere. */
const KINDS = ['audio/mp4;codecs=mp4a.40.2', 'audio/mp4', 'audio/webm;codecs=opus', 'audio/ogg;codecs=opus'];
export const canRecord = () => typeof MediaRecorder !== 'undefined' && Boolean(navigator.mediaDevices?.getUserMedia);

export const whyNot = (error: DOMException) => (error.name === 'NotFoundError' ? '未找到麦克风' : '无法使用麦克风，请在设置中允许');

export async function record(): Promise<Recorder> {
  const stream = await navigator.mediaDevices.getUserMedia({audio: true}), mimeType = KINDS.find(k => MediaRecorder.isTypeSupported(k));
  const recorder = new MediaRecorder(stream, {...(mimeType ? {mimeType} : {}), audioBitsPerSecond: 32_000}), pieces: Blob[] = [], began = Date.now();
  recorder.ondataavailable = e => { if (e.data.size) pieces.push(e.data); };
  const over = () => stream.getTracks().forEach(track => track.stop());
  // It also ends by itself, when a call comes in or the microphone is pulled out: what was said until then is still sent.
  const ended = new Promise<number>(done => { recorder.onstop = () => { over(); done(Date.now()); }; });
  recorder.start(1000);
  return {
    stop: async () => {
      if (recorder.state !== 'inactive') recorder.stop();
      const seconds = Math.max(1, Math.round((await ended - began) / 1000));
      const type = recorder.mimeType.split(';')[0] || 'audio/webm', end = type.split('/')[1] === 'mp4' ? 'm4a' : type.split('/')[1];
      return {file: new File(pieces, `语音.${end}`, {type}), seconds};
    },
    cancel: () => { if (recorder.state !== 'inactive') { recorder.onstop = null; recorder.stop(); } over(); },
  };
}
