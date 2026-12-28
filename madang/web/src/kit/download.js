/** Gets a text from the one place outside that the pages of the administration may read: see ARCHITECTURE.md section 8. */
export const ORIGIN = 'https://raw.githubusercontent.com/';
export const MOST = 512 * 1024;
const PATIENCE = 30_000;

/** The server answers for nothing here: it checks what arrives. Errors have the words for the user. */
export async function download(source, signal, get = fetch) {
  if (!source?.startsWith(ORIGIN)) throw new Error('받을 수 없는 주소입니다.');
  let answer;
  let bytes;
  try {
    answer = await get(source, {
      credentials: 'omit', referrerPolicy: 'no-referrer', redirect: 'error', cache: 'no-store',
      signal: AbortSignal.any([signal, AbortSignal.timeout(PATIENCE)]),
    });
    if (answer.ok) bytes = await read(answer);
  } catch (error) {
    if (signal.aborted || error instanceof RangeError) throw error;
    throw new Error('GitHub에 닿지 못했습니다. 이 컴퓨터의 인터넷 연결을 확인하십시오.', {cause: error});
  }
  if (answer.status === 404) throw new Error('저장소나 파일이 없습니다. 이름이 맞고 공개 저장소인지 확인하십시오.');
  if (answer.status === 429) throw new Error('GitHub이 잠시 받지 않습니다. 몇 분 뒤에 다시 하십시오.');
  if (!answer.ok) throw new Error(`GitHub이 파일을 주지 않았습니다(${answer.status}).`);
  try {
    return new TextDecoder('utf-8', {fatal: true, ignoreBOM: true}).decode(bytes);
  } catch {
    throw new Error('글로 된 파일이 아닙니다.');
  }
}

/** Stops as soon as it is too much, whatever the answer says of its length. */
async function read(answer) {
  const parts = [];
  let size = 0;
  for (const reader = answer.body.getReader(); ;) {
    const {done, value} = await reader.read();
    if (done) break;
    size += value.length;
    if (size > MOST) {
      void reader.cancel();
      throw new RangeError('512 KiB보다 큰 파일입니다.');
    }
    parts.push(value);
  }
  return new Uint8Array(await new Blob(parts).arrayBuffer());
}
