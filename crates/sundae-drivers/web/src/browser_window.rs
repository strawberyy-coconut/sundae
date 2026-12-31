#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use js_sys::{Array, Function, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::JsValue;

use crate::browser_history::BrowserHistoryBackend;

fn window() -> JsValue {
    let global = js_sys::global();
    match Reflect::get(&global, &JsValue::from_str("window")) {
        Ok(value) if !value.is_undefined() && !value.is_null() => value,
        _ => global.into(),
    }
}

fn get_string(object: &JsValue, key: &str) -> String {
    Reflect::get(object, &JsValue::from_str(key))
        .ok()
        .and_then(|value| value.as_string())
        .unwrap_or_default()
}

fn get_function(object: &JsValue, key: &str) -> Option<Function> {
    Reflect::get(object, &JsValue::from_str(key))
        .ok()?
        .dyn_into::<Function>()
        .ok()
}

fn read_location(window: &JsValue) -> String {
    let location =
        Reflect::get(window, &JsValue::from_str("location")).unwrap_or(JsValue::UNDEFINED);
    let pathname = get_string(&location, "pathname");
    let search = get_string(&location, "search");
    let hash = get_string(&location, "hash");
    format!("{pathname}{search}{hash}")
}

fn history_object(window: &JsValue) -> Option<JsValue> {
    Reflect::get(window, &JsValue::from_str("history")).ok()
}

fn call_history(window: &JsValue, method: &str, args: &[JsValue]) -> bool {
    let Some(history) = history_object(window) else {
        return false;
    };
    let Some(function) = get_function(&history, method) else {
        return false;
    };
    let array = Array::new();
    for arg in args {
        array.push(arg);
    }
    function.apply(&history, &array).is_ok()
}

/// The real browser History API backend backed by `window.history` and
/// `popstate` listeners.
///
/// Construct it in the generated wasm application entry point and wrap it in
/// [`crate::WebHistory::new`].
pub struct BrowserWindowBackend {
    window: JsValue,
    external: Rc<RefCell<VecDeque<String>>>,
    _popstate_listener: Closure<dyn FnMut(JsValue)>,
}

impl BrowserWindowBackend {
    /// Attach to the current browser window and subscribe to `popstate`.
    pub fn new() -> Self {
        let window = window();
        let external: Rc<RefCell<VecDeque<String>>> = Rc::new(RefCell::new(VecDeque::new()));
        let queue = Rc::clone(&external);
        let listener_window = window.clone();
        let listener = Closure::wrap(Box::new(move |_event: JsValue| {
            queue
                .borrow_mut()
                .push_back(read_location(&listener_window));
        }) as Box<dyn FnMut(JsValue)>);
        if let Some(add_listener) = get_function(&window, "addEventListener") {
            let _ = add_listener.call2(
                &window,
                &JsValue::from_str("popstate"),
                listener.as_ref().unchecked_ref(),
            );
        }
        Self {
            window,
            external,
            _popstate_listener: listener,
        }
    }
}

impl Default for BrowserWindowBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserHistoryBackend for BrowserWindowBackend {
    fn current_location(&self) -> String {
        read_location(&self.window)
    }

    fn push_state(&mut self, location: &str) {
        let _ = call_history(
            &self.window,
            "pushState",
            &[
                JsValue::NULL,
                JsValue::from_str(""),
                JsValue::from_str(location),
            ],
        );
    }

    fn replace_state(&mut self, location: &str) {
        let _ = call_history(
            &self.window,
            "replaceState",
            &[
                JsValue::NULL,
                JsValue::from_str(""),
                JsValue::from_str(location),
            ],
        );
    }

    fn history_back(&mut self) {
        let _ = call_history(&self.window, "back", &[]);
    }

    fn history_forward(&mut self) {
        let _ = call_history(&self.window, "forward", &[]);
    }

    fn take_external_events(&mut self) -> Vec<String> {
        self.external.borrow_mut().drain(..).collect()
    }
}
