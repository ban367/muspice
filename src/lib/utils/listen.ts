/**
 * イベントの購読の解除
 *
 * `events.xxx.listen()`・`onFocusChanged()`は、購読を解除する関数をPromiseで返す。購読に失敗した
 * （Promiseが拒否された）場合も、解除の時に未処理の拒否にならないようにする。
 */

/**
 * 購読を解除する（購読に失敗していた場合は、何もしない）
 * @param listenings - `listen()`が返したPromise
 */
export function stopListening(...listenings: Promise<() => void>[]): void {
  for (const listening of listenings) {
    listening.then(
      (stop) => stop(),
      () => {}
    );
  }
}

/** 購読できるイベント（`events.xxx`） */
interface ListenableEvent<Payload> {
  listen: (handler: (event: { payload: Payload }) => void) => Promise<() => void>;
}

/**
 * 処理の間だけ、イベントを受け取る（処理が終わったら、成功でも失敗でも、購読を解除する）
 *
 * 画面を閉じると止まる処理（ダイアログの中で始めて、終わるまで待つもの）の、進み具合の通知に使う。
 * 画面を閉じても続く処理は、ストアで購読する（`stores/convert.svelte.ts`が手本）。
 * 購読に失敗した時は、処理を始めずに、その失敗を投げる。
 *
 * @param event - 購読するイベント（`events.organizeProgress`など）
 * @param onEvent - 通知の中身を受け取る関数
 * @param run - 実行する処理
 * @returns 処理の結果
 */
export async function listenWhile<Payload, T>(
  event: ListenableEvent<Payload>,
  onEvent: (payload: Payload) => void,
  run: () => Promise<T>
): Promise<T> {
  const unlisten = await event.listen((received) => onEvent(received.payload));
  try {
    return await run();
  } finally {
    unlisten();
  }
}
