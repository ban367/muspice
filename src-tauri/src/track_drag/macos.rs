//! 自分の画面に見せるドラッグの内容と、ほかのアプリに見せる内容を分ける（macOS。役割は`mod.rs`）

use super::CURRENT;
use crate::track_copy::{CopyContent, write_to_pasteboard};
use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, NSObject, ProtocolObject, Sel};
use objc2::{AnyThread, DefinedClass, Message, define_class, ffi, msg_send, sel};
use objc2_app_kit::{NSDragOperation, NSDraggingContext, NSDraggingInfo, NSPasteboard};
use objc2_foundation::{NSPoint, NSString};
use std::cell::RefCell;
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, WebviewWindow};

/// 用意できたファイルを、ドラッグが始まるまで持っておく時間
///
/// OSのドラッグは、画面の`dragstart`のすぐ後に始まる。始まらなかったドラッグのファイルを、
/// 後の別のドラッグに入れない。
const WAIT_FOR_START: Duration = Duration::from_secs(1);

type Info = ProtocolObject<dyn NSDraggingInfo>;
type Enter = unsafe extern "C-unwind" fn(&AnyObject, Sel, &Info) -> NSDragOperation;
type Exit = unsafe extern "C-unwind" fn(&AnyObject, Sel, &Info);
type Perform = unsafe extern "C-unwind" fn(&AnyObject, Sel, &Info) -> Bool;
type End = unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, NSPoint, NSDragOperation);

/// 包む前のメソッド
struct Originals {
    class: &'static AnyClass,
    entered: Enter,
    updated: Enter,
    exited: Exit,
    perform: Perform,
    ended: End,
    /// アプリ専用のペーストボードの名前
    page_pasteboard: String,
}

static ORIGINALS: OnceLock<Originals> = OnceLock::new();

/// このアプリの画面から始めたドラッグの状態
#[derive(Default)]
struct Session {
    /// 今のドラッグ（始まっていなければ`None`）
    drag: Option<OsDrag>,
    /// ドラッグが始まる前に用意できた、曲のファイル（番号・用意できた時刻・内容）
    waiting: Option<(u64, Instant, CopyContent)>,
}

/// OSのドラッグ
struct OsDrag {
    /// OSが付けた、ドラッグごとの番号
    sequence: isize,
    /// ほかのアプリが読むペーストボード
    pasteboard: Retained<NSPasteboard>,
    /// 画面が入れた元のデータ（曲のファイルを入れた後だけ、値がある）
    page: Option<Retained<NSPasteboard>>,
}

thread_local! {
    /// 今のドラッグ（メインスレッドだけで使う）
    static SESSION: RefCell<Session> = RefCell::default();
}

define_class!(
    // SAFETY:
    // - `NSObject`は、継承に条件がない
    // - `PageDraggingInfo`は、`Drop`を実装しない
    #[unsafe(super(NSObject))]
    #[ivars = (Retained<Info>, Retained<NSPasteboard>)]
    struct PageDraggingInfo;

    /// 画面に見せるドラッグの情報（ペーストボードだけを差し替え、ほかは元の情報に任せる）
    impl PageDraggingInfo {
        #[unsafe(method_id(draggingPasteboard))]
        fn dragging_pasteboard(&self) -> Retained<NSPasteboard> {
            self.ivars().1.clone()
        }

        // wryが呼ぶため、転送に任せずに定義する（objc2の開発用のビルドは、定義のないメソッドの
        // 呼び出しを誤りとみなす）
        #[unsafe(method(draggingLocation))]
        fn dragging_location(&self) -> NSPoint {
            self.ivars().0.draggingLocation()
        }

        // WebKitは、ドラッグの間ずっと、後から作られるファイル（file promise）を探して項目を
        // 調べる。画面が入れたデータにはないため、曲のファイルを1つずつ調べさせない
        #[unsafe(method(enumerateDraggingItemsWithOptions:forView:classes:searchOptions:usingBlock:))]
        fn enumerate_items(
            &self,
            _options: usize,
            _view: *mut AnyObject,
            _classes: *mut AnyObject,
            _search_options: *mut AnyObject,
            _block: *mut DynBlock<dyn Fn()>,
        ) {
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forwarding_target(&self, _selector: Sel) -> *const Info {
            Retained::as_ptr(&self.ivars().0)
        }
    }
);

impl PageDraggingInfo {
    fn new(original: Retained<Info>, page: Retained<NSPasteboard>) -> Retained<Self> {
        let this = Self::alloc().set_ivars((original, page));
        // SAFETY: `NSObject`の`init`を呼ぶだけ（引数はない）
        unsafe { msg_send![super(this), init] }
    }

    fn as_info(&self) -> &Info {
        // SAFETY: `NSDraggingInfo`のメソッドには、自分で答えるか、元の情報へ転送する
        unsafe { &*ptr::from_ref(self).cast::<Info>() }
    }
}

/// 曲のファイルを外へドラッグできるようにする（起動時に、メインウィンドウで1回だけ呼ぶ）
///
/// できない場合は、ログに残して続ける（外へドラッグできないだけで、ほかの動きは変わらない）。
pub fn install(app: &AppHandle, window: &WebviewWindow) {
    let page_pasteboard = format!("{}.drag", app.config().identifier);
    let result = window.with_webview(move |webview| {
        // SAFETY: Tauriが渡す、有効なWKWebViewのポインター（メインスレッドで呼ばれる）
        let Some(webview) = (unsafe { webview.inner().cast::<AnyObject>().as_ref() }) else {
            return;
        };
        match wrap(webview, page_pasteboard) {
            Ok(()) => log::info!("Track files can be dragged out of the window"),
            Err(e) => log::warn!("Cannot drag track files out of the window: {}", e),
        }
    });
    if let Err(e) = result {
        log::warn!("Cannot drag track files out of the window: {}", e);
    }
}

/// WebViewのクラスの、ドラッグのメソッドを包む
fn wrap(webview: &AnyObject, page_pasteboard: String) -> Result<(), &'static str> {
    // SAFETY: どのオブジェクトも持つメソッド（監視のためにOSが差し込むクラスではなく、元のクラスを返す）
    let class: &'static AnyClass = unsafe { msg_send![webview, class] };
    if !allows_only_copy(webview, class) {
        return Err("the web view does not limit drags to copying");
    }
    let find = |selector| {
        class
            .instance_method(selector)
            .map(|method| (selector, method))
            .ok_or("the web view does not handle drags as expected")
    };
    let entered = find(sel!(draggingEntered:))?;
    let updated = find(sel!(draggingUpdated:))?;
    let exited = find(sel!(draggingExited:))?;
    let perform = find(sel!(performDragOperation:))?;
    let ended = find(sel!(draggingSession:endedAtPoint:operation:))?;

    // SAFETY: AppKitが決めている、それぞれのメソッドの型への変換
    let originals = unsafe {
        Originals {
            class,
            entered: std::mem::transmute::<Imp, Enter>(entered.1.implementation()),
            updated: std::mem::transmute::<Imp, Enter>(updated.1.implementation()),
            exited: std::mem::transmute::<Imp, Exit>(exited.1.implementation()),
            perform: std::mem::transmute::<Imp, Perform>(perform.1.implementation()),
            ended: std::mem::transmute::<Imp, End>(ended.1.implementation()),
            page_pasteboard,
        }
    };
    ORIGINALS
        .set(originals)
        .map_err(|_| "it has already been set up")?;

    // SAFETY: 関数のポインターどうしの変換。型は、包む前のメソッドと同じ
    let wrappers = unsafe {
        [
            (entered, std::mem::transmute::<Enter, Imp>(dragging_entered)),
            (updated, std::mem::transmute::<Enter, Imp>(dragging_updated)),
            (exited, std::mem::transmute::<Exit, Imp>(dragging_exited)),
            (perform, std::mem::transmute::<Perform, Imp>(perform_drag)),
            (ended, std::mem::transmute::<End, Imp>(dragging_ended)),
        ]
    };
    for ((selector, method), wrapper) in wrappers {
        // SAFETY: 登録済みのクラスと、同じ型の関数を渡す。親のクラスだけが持つメソッドは、
        // 親のクラスを変えずに、このクラスに足される
        unsafe {
            ffi::class_replaceMethod(
                ptr::from_ref(class).cast_mut(),
                selector,
                wrapper,
                ffi::method_getTypeEncoding(method),
            );
        }
    }
    Ok(())
}

/// アプリの外へのドラッグで、「コピー」だけを許しているか
///
/// 「移動」を許していると、Finderへ落とした時に、曲のファイルがライブラリの外へ移される。
fn allows_only_copy(webview: &AnyObject, class: &AnyClass) -> bool {
    let selector = sel!(draggingSession:sourceOperationMaskForDraggingContext:);
    if class.instance_method(selector).is_none() {
        return false;
    }
    let session: *const AnyObject = ptr::null();
    // SAFETY: AppKitが決めている型で呼ぶ（WebKitは、ドラッグの情報を使わずに答える）
    let mask: NSDragOperation = unsafe {
        msg_send![
            webview,
            draggingSession: session,
            sourceOperationMaskForDraggingContext: NSDraggingContext::OutsideApplication
        ]
    };
    mask == NSDragOperation::Copy
}

/// 用意できた曲のファイルを、今のドラッグに入れる（メインスレッドで呼ぶ）
pub fn attach(drag: u64, content: CopyContent) {
    if CURRENT.load(Ordering::SeqCst) != drag {
        return;
    }
    SESSION.with_borrow_mut(|session| match &mut session.drag {
        Some(drag) => drag.put_files(&content),
        None => session.waiting = Some((drag, Instant::now(), content)),
    });
}

impl Session {
    /// このアプリの画面から始めたドラッグが、画面に入った（始まりにも、必ず届く）
    fn enter(&mut self, info: &Info) {
        let sequence = info.draggingSequenceNumber();
        if self
            .drag
            .as_ref()
            .is_some_and(|drag| drag.sequence == sequence)
        {
            return;
        }
        let drag = self.drag.insert(OsDrag {
            sequence,
            pasteboard: info.draggingPasteboard(),
            page: None,
        });
        if let Some((number, ready_at, content)) = self.waiting.take()
            && number == CURRENT.load(Ordering::SeqCst)
            && ready_at.elapsed() < WAIT_FOR_START
        {
            drag.put_files(&content);
        }
    }

    fn end(&mut self) {
        CURRENT.fetch_add(1, Ordering::SeqCst);
        // アプリ専用のペーストボードの内容は、残しておく（画面は、ドラッグが終わった後に`drop`を
        // 受け取って読む）
        *self = Self::default();
    }
}

impl OsDrag {
    /// 画面が入れたデータを、アプリ専用のペーストボードへ写してから、曲のファイルに置き換える
    fn put_files(&mut self, content: &CopyContent) {
        let Some(originals) = ORIGINALS.get() else {
            return;
        };
        // 2回目は、写す元がもう曲のファイルになっている
        if self.page.is_some() {
            return;
        }
        let page =
            NSPasteboard::pasteboardWithName(&NSString::from_str(&originals.page_pasteboard));
        if !copy_pasteboard(&self.pasteboard, &page) {
            log::warn!("Cannot keep the data of the drag; the track files are not offered");
            return;
        }
        // 書けなかった時も、画面には元のデータを見せる（OSのほうは、もう空になっている）
        self.page = Some(page);
        if !write_to_pasteboard(&self.pasteboard, content) {
            log::warn!("Cannot offer the track files to other applications");
        }
    }
}

/// ペーストボードの内容を、すべての種類について写す（1つでも写せなければfalse）
///
/// WebKitは、項目を1つだけ、正式な形ではない名前の種類も使って入れる。`NSPasteboardItem`は、
/// その種類を受け付けないため、ペーストボードへ直接書く。
fn copy_pasteboard(from: &NSPasteboard, to: &NSPasteboard) -> bool {
    let Some(types) = from.types() else {
        return false;
    };
    // SAFETY: 内容を後から渡すオブジェクト（owner）は使わない
    unsafe { to.declareTypes_owner(&types, None) };
    types.iter().all(|kind| match from.dataForType(&kind) {
        Some(data) => to.setData_forType(Some(&data), &kind),
        None => true,
    })
}

/// 画面に見せるドラッグの情報で、包む前のメソッドを呼ぶ
///
/// 曲のファイルを入れていないドラッグ・ほかのアプリからのドラッグは、元の情報のまま呼ぶ。
fn with_page_info<R>(info: &Info, call: impl FnOnce(&Info) -> R) -> R {
    match page_pasteboard(info) {
        Some(page) => call(PageDraggingInfo::new(info.retain(), page).as_info()),
        None => call(info),
    }
}

/// 画面に見せるペーストボード（差し替えなくてよければ`None`）
fn page_pasteboard(info: &Info) -> Option<Retained<NSPasteboard>> {
    if !is_from_page(info) {
        return None;
    }
    let sequence = info.draggingSequenceNumber();
    SESSION.with_borrow(|session| {
        let drag = session.drag.as_ref()?;
        drag.page.clone().filter(|_| drag.sequence == sequence)
    })
}

/// このアプリの画面から始めたドラッグか（ほかのアプリからのドラッグは、元が分からない）
fn is_from_page(info: &Info) -> bool {
    let Some(originals) = ORIGINALS.get() else {
        return false;
    };
    info.draggingSource().is_some_and(|source| {
        // SAFETY: どのオブジェクトも持つメソッドに、登録済みのクラスを渡す
        unsafe { msg_send![&source, isKindOfClass: originals.class] }
    })
}

unsafe extern "C-unwind" fn dragging_entered(
    view: &AnyObject,
    command: Sel,
    info: &Info,
) -> NSDragOperation {
    let Some(originals) = ORIGINALS.get() else {
        return NSDragOperation::None;
    };
    if is_from_page(info) {
        SESSION.with_borrow_mut(|session| session.enter(info));
    }
    // SAFETY: 包む前のメソッドを、受け取った引数で呼ぶ（情報は、同じメソッドを持つものに差し替える）
    with_page_info(info, |info| unsafe {
        (originals.entered)(view, command, info)
    })
}

unsafe extern "C-unwind" fn dragging_updated(
    view: &AnyObject,
    command: Sel,
    info: &Info,
) -> NSDragOperation {
    let Some(originals) = ORIGINALS.get() else {
        return NSDragOperation::None;
    };
    // SAFETY: 包む前のメソッドを、受け取った引数で呼ぶ（情報は、同じメソッドを持つものに差し替える）
    with_page_info(info, |info| unsafe {
        (originals.updated)(view, command, info)
    })
}

unsafe extern "C-unwind" fn dragging_exited(view: &AnyObject, command: Sel, info: &Info) {
    let Some(originals) = ORIGINALS.get() else {
        return;
    };
    // SAFETY: 包む前のメソッドを、受け取った引数で呼ぶ（情報は、同じメソッドを持つものに差し替える）
    with_page_info(info, |info| unsafe {
        (originals.exited)(view, command, info)
    })
}

unsafe extern "C-unwind" fn perform_drag(view: &AnyObject, command: Sel, info: &Info) -> Bool {
    let Some(originals) = ORIGINALS.get() else {
        return Bool::NO;
    };
    // SAFETY: 包む前のメソッドを、受け取った引数で呼ぶ（情報は、同じメソッドを持つものに差し替える）
    with_page_info(info, |info| unsafe {
        (originals.perform)(view, command, info)
    })
}

unsafe extern "C-unwind" fn dragging_ended(
    view: &AnyObject,
    command: Sel,
    session: &AnyObject,
    point: NSPoint,
    operation: NSDragOperation,
) {
    SESSION.with_borrow_mut(Session::end);
    if let Some(originals) = ORIGINALS.get() {
        // SAFETY: 包む前のメソッドを、受け取った引数で呼ぶ
        unsafe { (originals.ended)(view, command, session, point, operation) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_drag::begin;
    use objc2_app_kit::{NSPasteboardNameDrag, NSPasteboardTypeFileURL};
    use objc2_foundation::NSData;

    const PAGE_DATA: &str = "com.apple.WebKit.custom-pasteboard-data";
    /// WebKitが足す種類（正式な形の名前ではない）
    const PAGE_MARK: &str = "Apple WebKit dummy pasteboard type";

    define_class!(
        // SAFETY: `NSObject`は継承に条件がなく、`Drop`を実装しない
        #[unsafe(super(NSObject))]
        #[ivars = (Retained<NSPasteboard>, Option<Retained<TestWebView>>, isize)]
        struct TestInfo;

        impl TestInfo {
            #[unsafe(method_id(draggingPasteboard))]
            fn pasteboard(&self) -> Retained<NSPasteboard> {
                self.ivars().0.clone()
            }

            #[unsafe(method_id(draggingSource))]
            fn source(&self) -> Option<Retained<AnyObject>> {
                self.ivars().1.clone().map(Into::into)
            }

            #[unsafe(method(draggingSequenceNumber))]
            fn sequence(&self) -> isize {
                self.ivars().2
            }
        }
    );

    define_class!(
        // SAFETY: `NSObject`は継承に条件がなく、`Drop`を実装しない
        #[unsafe(super(NSObject))]
        #[ivars = (NSDragOperation, RefCell<Vec<String>>)]
        struct TestWebView;

        /// 受け取ったメソッドと、その時に見えたペーストボードの名前を残す
        impl TestWebView {
            #[unsafe(method(draggingEntered:))]
            fn entered(&self, info: &Info) -> NSDragOperation {
                self.record("entered", info);
                NSDragOperation::Copy
            }

            #[unsafe(method(draggingUpdated:))]
            fn updated(&self, info: &Info) -> NSDragOperation {
                self.record("updated", info);
                NSDragOperation::Copy
            }

            #[unsafe(method(draggingExited:))]
            fn exited(&self, info: &Info) {
                self.record("exited", info);
            }

            #[unsafe(method(performDragOperation:))]
            fn perform(&self, info: &Info) -> bool {
                self.record("perform", info);
                true
            }

            #[unsafe(method(draggingSession:endedAtPoint:operation:))]
            fn ended(&self, _session: &AnyObject, _point: NSPoint, _operation: NSDragOperation) {
                self.ivars().1.borrow_mut().push("ended".to_string());
            }

            #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
            fn mask(&self, _session: *mut AnyObject, _context: NSDraggingContext) -> NSDragOperation {
                self.ivars().0
            }
        }
    );

    impl TestWebView {
        fn new(outside: NSDragOperation) -> Retained<Self> {
            let this = Self::alloc().set_ivars((outside, RefCell::default()));
            // SAFETY: `NSObject`の`init`を呼ぶだけ（引数はない）
            unsafe { msg_send![super(this), init] }
        }

        fn record(&self, method: &str, info: &Info) {
            let name = info.draggingPasteboard().name();
            self.ivars().1.borrow_mut().push(format!("{method} {name}"));
        }

        fn take_calls(&self) -> Vec<String> {
            self.ivars().1.take()
        }

        fn enter(&self, info: &TestInfo) -> NSDragOperation {
            // SAFETY: 上で定義したメソッドを、同じ型で呼ぶ（包んだ後も、型は同じ）
            unsafe { msg_send![self, draggingEntered: info] }
        }

        fn update(&self, info: &TestInfo) -> NSDragOperation {
            // SAFETY: 上で定義したメソッドを、同じ型で呼ぶ（包んだ後も、型は同じ）
            unsafe { msg_send![self, draggingUpdated: info] }
        }

        fn end(&self) {
            let session = NSObject::new();
            // SAFETY: 上で定義したメソッドを、同じ型で呼ぶ（包んだ後も、型は同じ）
            unsafe {
                msg_send![
                    self,
                    draggingSession: &*session,
                    endedAtPoint: NSPoint::new(0.0, 0.0),
                    operation: NSDragOperation::Copy
                ]
            }
        }
    }

    fn info(
        pasteboard: &NSPasteboard,
        source: Option<&TestWebView>,
        sequence: isize,
    ) -> Retained<TestInfo> {
        let ivars = (pasteboard.retain(), source.map(Message::retain), sequence);
        // SAFETY: `NSObject`の`init`を呼ぶだけ（引数はない）
        unsafe { msg_send![super(TestInfo::alloc().set_ivars(ivars)), init] }
    }

    /// WebKitが、画面の入れたデータを書いたペーストボード（利用者のドラッグ用のものは使わない）
    fn page_drag(data: &[u8]) -> Retained<NSPasteboard> {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        // SAFETY: AppKitが定義している定数（ペーストボードの名前）を読むだけ
        assert_ne!(&*pasteboard.name(), unsafe { NSPasteboardNameDrag });
        pasteboard.clearContents();
        assert!(pasteboard.setData_forType(
            Some(&NSData::with_bytes(data)),
            &NSString::from_str(PAGE_DATA)
        ));
        assert!(pasteboard.setString_forType(&NSString::new(), &NSString::from_str(PAGE_MARK)));
        pasteboard
    }

    fn page_data(pasteboard: &NSPasteboard) -> Option<Vec<u8>> {
        Some(
            pasteboard
                .dataForType(&NSString::from_str(PAGE_DATA))?
                .to_vec(),
        )
    }

    fn file_urls(pasteboard: &NSPasteboard) -> Vec<String> {
        // SAFETY: AppKitが定義している定数（ペーストボードの種類）を読むだけ
        let kind = unsafe { NSPasteboardTypeFileURL };
        pasteboard
            .pasteboardItems()
            .iter()
            .flatten()
            .filter_map(|item| Some(item.stringForType(kind)?.to_string()))
            .collect()
    }

    fn content(path: &str) -> CopyContent {
        CopyContent {
            files: vec![path.to_string()],
            text: "曲".to_string(),
            ..Default::default()
        }
    }

    /// 包むメソッドはクラスに1回だけ付けるため、流れを1つのテストで確かめる
    #[test]
    fn test_other_apps_get_files_while_the_page_gets_its_own_data() {
        // ファイルの移動を許すWebViewでは、使わない
        let moving = TestWebView::new(NSDragOperation::Copy | NSDragOperation::Move);
        assert!(wrap(&moving, "unused".to_string()).is_err());

        let page = NSPasteboard::pasteboardWithUniqueName();
        let page_name = page.name().to_string();
        let view = TestWebView::new(NSDragOperation::Copy);
        wrap(&view, page_name.clone()).unwrap();
        assert!(wrap(&view, "again".to_string()).is_err());

        // ドラッグが始まった後に、ファイルが用意できた
        let os = page_drag(b"first");
        let os_name = os.name().to_string();
        let first = info(&os, Some(&view), 1);
        let drag = begin();
        assert_eq!(view.enter(&first), NSDragOperation::Copy);
        assert_eq!(view.update(&first), NSDragOperation::Copy);
        attach(drag, content("/music/a.mp3"));
        view.update(&first);
        assert_eq!(
            view.take_calls(),
            [
                format!("entered {os_name}"),
                format!("updated {os_name}"),
                format!("updated {page_name}")
            ]
        );
        assert_eq!(file_urls(&os), ["file:///music/a.mp3"]);
        assert_eq!(page_data(&os), None);
        assert_eq!(page_data(&page).unwrap(), b"first");
        assert!(
            page.types()
                .unwrap()
                .iter()
                .any(|kind| kind.to_string() == PAGE_MARK)
        );
        assert_eq!(file_urls(&page), [""; 0]);

        // 外へ出て、戻って、落とす
        // SAFETY: 上で定義したメソッドを、同じ型で呼ぶ（包んだ後も、型は同じ）
        let () = unsafe { msg_send![&view, draggingExited: &*first] };
        view.enter(&first);
        // SAFETY: 上で定義したメソッドを、同じ型で呼ぶ（包んだ後も、型は同じ）
        let accepted: bool = unsafe { msg_send![&view, performDragOperation: &*first] };
        assert!(accepted);
        view.end();
        assert_eq!(
            view.take_calls(),
            [
                format!("exited {page_name}"),
                format!("entered {page_name}"),
                format!("perform {page_name}"),
                "ended".to_string()
            ]
        );
        // `drop`は、ドラッグが終わった後に読まれる
        assert_eq!(page_data(&page).unwrap(), b"first");

        // 終わったドラッグのファイルは、次のドラッグ（曲ではないもの）に入れない
        let os = page_drag(b"second");
        let os_name = os.name().to_string();
        attach(drag, content("/music/late.mp3"));
        let second = info(&os, Some(&view), 2);
        view.enter(&second);
        attach(drag, content("/music/late.mp3"));
        view.update(&second);
        assert_eq!(
            view.take_calls(),
            [format!("entered {os_name}"), format!("updated {os_name}")]
        );
        assert_eq!(page_data(&os).unwrap(), b"second");
        view.end();

        // ドラッグが始まる前に、ファイルが用意できた
        let os = page_drag(b"third");
        let third = info(&os, Some(&view), 3);
        attach(begin(), content("/music/c.mp3"));
        view.take_calls();
        view.enter(&third);
        assert_eq!(view.take_calls(), [format!("entered {page_name}")]);
        assert_eq!(file_urls(&os), ["file:///music/c.mp3"]);
        assert_eq!(page_data(&page).unwrap(), b"third");

        // ほかのアプリからのドラッグ・終わりが届かないまま始まった次のドラッグは、そのまま通す
        let os = page_drag(b"other");
        let os_name = os.name().to_string();
        view.enter(&info(&os, None, 4));
        view.enter(&info(&os, Some(&view), 5));
        assert_eq!(
            view.take_calls(),
            [format!("entered {os_name}"), format!("entered {os_name}")]
        );
    }
}
