//! The browser glue of the encode worker: its messages.  Each request runs
//! at once, so two can run at the same time.  The page decides how many it
//! posts.

use stem_protocol::encode::{EncodeReply, EncodeRequest, name_of, out_of};
use stem_protocol::kind_of;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

mod aac;
mod encode;

use encode::{Codec, encode};

fn scope() -> DedicatedWorkerGlobalScope {
    js_sys::global().unchecked_into()
}

fn send(reply: EncodeReply) {
    let (o, transfer) = reply.to_js();
    // Under test the page is the test runner, so messages are kept instead.
    #[cfg(test)]
    {
        let _ = transfer;
        tests::SENT.with_borrow_mut(|sent| sent.push(o.into()));
    }
    #[cfg(not(test))]
    {
        if let Err(e) = scope().post_message_with_transfer(&o, &transfer) {
            web_sys::console::error_2(&"encode-worker: a message to the page was lost:".into(), &e);
        }
    }
}

fn log(text: &str) {
    send(EncodeReply::Log(text.into()));
}

pub fn start() {
    console_error_panic_hook::set_once();
    let handler = Closure::<dyn FnMut(MessageEvent)>::new(|e: MessageEvent| {
        wasm_bindgen_futures::spawn_local(handle(e.data()));
    });
    scope().set_onmessage(Some(handler.as_ref().unchecked_ref()));
    handler.forget();
    send(EncodeReply::Alive);
}

/// Answers one message of the page: with the reply of the encode, or with
/// `encode-error`.
async fn handle(msg: JsValue) {
    let (kind, name, out) = (kind_of(&msg), name_of(&msg), out_of(&msg));
    let request = EncodeRequest::from_js(&msg);
    // The request holds what it needs of the message.
    drop(msg);
    let result = match request {
        Ok(EncodeRequest::Mp3 { name, kbps, source }) => {
            encode(Codec::Mp3 { kbps }, name, source).await
        }
        Ok(EncodeRequest::Flac { name, source }) => encode(Codec::Flac, name, source).await,
        Ok(EncodeRequest::Alac { name, source }) => encode(Codec::Alac, name, source).await,
        Ok(EncodeRequest::Aac { name, source }) => encode(Codec::Aac, name, source).await,
        Err(bad) => Err(bad.text),
    };
    if let Err(text) = result {
        send(EncodeReply::Error {
            of: kind,
            text,
            name,
            path: out,
        });
    }
}

#[cfg(test)]
mod tests;
