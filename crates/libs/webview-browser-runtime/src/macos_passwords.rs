use block2::{DynBlock, RcBlock};
use chacha20poly1305::{
    AeadCore, KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, OsRng, Payload},
};
use desktop_i18n::I18n;
use objc2::{
    DeclaredClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::NSAlert;
use objc2_foundation::{NSObject, NSString};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController,
    WKUserScript, WKUserScriptInjectionTime,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io::Write,
    ptr::null_mut,
    rc::Rc,
    time::{Duration, Instant},
};
use wry::WebViewExtMacOS;
use zeroize::Zeroizing;

type Reply = dyn Fn(*mut AnyObject, *mut NSString);
type Callback = Box<dyn FnOnce(&Value)>;
thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(0) };
    static PENDING: RefCell<HashMap<u64,(Instant,Callback)>>=RefCell::new(HashMap::new());
}

// Only sealed data crosses the helper's control pipe. Web content cannot use this protocol.
fn request(site: &str, revision: Option<u64>, blob: Option<Vec<u8>>, callback: Callback) {
    let id = NEXT.with(|next| {
        let n = next.get().wrapping_add(1);
        next.set(n);
        n
    });
    let message = json!({"id":id,"site":site,"revision":revision,"blob":blob});
    if PENDING.with(|pending| pending.borrow().len() >= 8)
        || writeln!(std::io::stdout().lock(), "browser-vault {message}").is_err()
    {
        callback(&Value::Null);
        return;
    }
    PENDING
        .with(|p| p.borrow_mut().insert(id, (Instant::now() + Duration::from_secs(12), callback)));
}

pub(crate) fn receive(line: &str) {
    let Ok(data) = serde_json::from_str::<Value>(line) else { return };
    let Some(id) = data["id"].as_u64() else { return };
    let callback = PENDING.with(|p| p.borrow_mut().remove(&id));
    if let Some((_, callback)) = callback {
        callback(&data["result"]);
    }
}

// Never hold a submitted login indefinitely if the broker disappears.
pub(crate) fn expire_requests() -> Option<Instant> {
    let now = Instant::now();
    let expired = PENDING.with(|p| {
        p.borrow_mut().extract_if(|_, (deadline, _)| *deadline <= now).collect::<Vec<_>>()
    });
    for (_, (_, reply)) in expired {
        reply(&Value::Null);
    }
    PENDING.with(|p| p.borrow().values().map(|(deadline, _)| *deadline).min())
}

fn cipher(create: bool) -> Option<XChaCha20Poly1305> {
    let dir = webview_storage::webview_data_dir();
    let path = dir.join("browser-vault.key");
    if create && !path.try_exists().ok()? {
        let mut temp = tempfile::NamedTempFile::new_in(&dir).ok()?;
        let key = Zeroizing::new(XChaCha20Poly1305::generate_key(&mut OsRng).to_vec());
        temp.write_all(&key[..]).ok()?;
        temp.as_file().sync_all().ok()?;
        if let Err(e) = temp.persist_noclobber(&path) {
            if e.error.kind() != std::io::ErrorKind::AlreadyExists {
                return None;
            }
        }
    }
    let key = Zeroizing::new(std::fs::read(path).ok()?);
    XChaCha20Poly1305::new_from_slice(&key).ok()
}

fn seal(cipher: &XChaCha20Poly1305, aad: &[u8], msg: &[u8]) -> Option<Vec<u8>> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let mut bytes = nonce.to_vec();
    bytes.extend(cipher.encrypt(&nonce, Payload { msg, aad }).ok()?);
    Some(bytes)
}

fn unseal(cipher: &XChaCha20Poly1305, aad: &[u8], blob: &Value) -> Option<Zeroizing<String>> {
    let bytes: Vec<u8> = serde_json::from_value(blob.clone()).ok()?;
    let (nonce, msg) = bytes.split_at_checked(24)?;
    let clear = cipher.decrypt(XNonce::from_slice(nonce), Payload { msg, aad }).ok()?;
    Some(Zeroizing::new(String::from_utf8(clear).ok()?))
}

fn respond(reply: &DynBlock<Reply>, value: Option<&str>) {
    let text = value.map(NSString::from_str);
    let object =
        text.as_ref().map_or(null_mut(), |s| Retained::as_ptr(s).cast_mut().cast::<AnyObject>());
    reply.call((object, null_mut()));
}

fn dialog(i18n: I18n, site: &str, title: &str, confirm: bool) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(i18n.__(title)));
    alert.setInformativeText(&NSString::from_str(site));
    let _ = alert.addButtonWithTitle(&NSString::from_str(i18n.__(if confirm {
        "取消"
    } else {
        "确定"
    })));
    if confirm {
        let _ = alert.addButtonWithTitle(&NSString::from_str(i18n.__("保存")));
    }
    alert.runModal() == 1001
}

fn login(site: String, candidate: Option<Zeroizing<String>>, reply: RcBlock<Reply>, i18n: I18n) {
    let origin = site.clone();
    request(
        &site,
        None,
        None,
        Box::new(move |data| {
            let Some(scope) = data["scope"].as_str() else {
                respond(&reply, None);
                if candidate.is_some() {
                    dialog(i18n, &origin, "无法连接密码管理服务", false);
                }
                return;
            };
            let aad = json!([scope, origin]).to_string();
            if candidate.is_none() && data["fill"] != true
                || candidate.is_some() && data["offer"] != true
            {
                respond(&reply, None);
                return;
            }
            let saved = (!data["blob"].is_null())
                .then(|| cipher(false))
                .flatten()
                .and_then(|key| unseal(&key, aad.as_bytes(), &data["blob"]));
            let Some(candidate) = candidate else {
                respond(&reply, saved.as_ref().map(|s| s.as_str()));
                return;
            };
            respond(&reply, None);
            if saved.as_ref().is_some_and(|old| old.as_str() == candidate.as_str()) {
                return;
            }
            if saved.is_none() && !data["blob"].is_null() {
                dialog(i18n, &origin, "无法解密此网站的密码", false);
                return;
            }
            let title = if saved.is_some() {
                "更新此网站的密码？"
            } else {
                "保存此网站的密码？"
            };
            if !dialog(i18n, &origin, title, true) {
                return;
            }
            let Some(blob) =
                cipher(true).and_then(|key| seal(&key, aad.as_bytes(), candidate.as_bytes()))
            else {
                dialog(i18n, &origin, "无法保存密码", false);
                return;
            };
            let target = origin.clone();
            request(
                &origin,
                data["revision"].as_u64(),
                Some(blob),
                Box::new(move |ok| {
                    if ok.as_bool() != Some(true) {
                        dialog(i18n, &target, "无法保存密码", false);
                    }
                }),
            );
        }),
    );
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<Cell<I18n>>]
    struct ShijuPasswordHandler;
    unsafe impl NSObjectProtocol for ShijuPasswordHandler {}
    unsafe impl WKScriptMessageHandlerWithReply for ShijuPasswordHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn on_request(&self,_controller:&WKUserContentController,message:&WKScriptMessage,reply:&DynBlock<Reply>){
            let frame=unsafe{message.frameInfo()};
            let origin=unsafe{frame.securityOrigin()};
            if !unsafe{frame.isMainFrame()} || unsafe{origin.protocol()}.to_string()!="https" {
                respond(reply,None);return;
            }
            let host=unsafe{origin.host()}.to_string();
            let port=unsafe{origin.port()};
            let site=if port==0 || port==443 {format!("https://{host}")}else{format!("https://{host}:{port}")};
            let Ok(body)=unsafe{message.body()}.downcast::<NSString>() else{respond(reply,None);return;};
            let body=Zeroizing::new(body.to_string());
            if body.len()>12000 {respond(reply,None);return;}
            let candidate=if body.is_empty(){None}else{Some(body)};
            login(site,candidate,reply.copy(),self.ivars().get());
        }
    }
);

pub(crate) fn install(view: &wry::WebView, i18n: Rc<Cell<I18n>>) {
    if AnyClass::get(c"WKContentWorld").is_none() {
        return;
    }
    let controller = view.manager();
    let mtm = controller.mtm();
    let handler = mtm.alloc::<ShijuPasswordHandler>().set_ivars(i18n);
    let handler: Retained<ShijuPasswordHandler> = unsafe { msg_send![super(handler), init] };
    unsafe {
        let world =
            WKContentWorld::worldWithName(&NSString::from_str("dev.shiju.browser.passwords"), mtm);
        controller.addScriptMessageHandlerWithReply_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            &NSString::from_str("browserPasswords"),
        );
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            mtm.alloc(),
            &NSString::from_str(include_str!("login_form.js")),
            WKUserScriptInjectionTime::AtDocumentStart,
            true,
            &world,
        );
        controller.addUserScript(&script);
    }
}

#[cfg(test)]
#[path = "macos_passwords_tests.rs"]
mod tests;
