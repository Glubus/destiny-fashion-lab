//! Texture decoding in Web Workers. Each worker runs this same wasm module
//! (the page's compiled module, posted to it), so textures decode on other
//! cores with the very same code while the page stays responsive. Without
//! workers (blocked, failed to start) textures decode on the page, as they
//! would anyway.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

use futures_util::future::try_join_all;
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use tgx::Container;
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, BlobPropertyBag, MessageEvent, Url, Worker, WorkerOptions, WorkerType};

use crate::{Error, load::Image};

/// Workers at most: textures are few per item, and each worker holds its
/// own copy of the module's memory.
const MAX_WORKERS: u32 = 4;

/// The worker: imports the page's wasm-bindgen glue, instantiates the
/// module it is sent, then answers each texture with its pixels.
const WORKER_SOURCE: &str = "
let ready;
onmessage = async ({ data }) => {
  if (data.glue) {
    ready = import(data.glue).then(async (glue) => {
      await glue.default({ module_or_path: data.module });
      return glue;
    });
    return;
  }
  try {
    const [width, height, rgba] = (await ready).viewerDecodeTexture(data.bytes);
    postMessage({ id: data.id, width, height, rgba }, [rgba.buffer]);
  } catch (error) {
    postMessage({ id: data.id, error: String(error) });
  }
};
";

#[wasm_bindgen]
extern "C" {
    /// The URL of the wasm-bindgen glue module this crate is linked into.
    #[wasm_bindgen(thread_local_v2, js_namespace = ["import", "meta"], js_name = url)]
    static GLUE_URL: String;
}

/// Worker side: the width, height and RGBA pixels of one texture.
///
/// # Errors
/// An undecodable texture.
#[wasm_bindgen(js_name = viewerDecodeTexture)]
pub fn decode_texture(bytes: &[u8]) -> Result<Array, String> {
    let image = Image::decode(bytes).map_err(|e| e.to_string())?;
    Ok(Array::of3(
        &image.width.into(),
        &image.height.into(),
        &Uint8Array::from(image.rgba.as_slice()),
    ))
}

/// Decodes the images of `containers` named in `used`, on the workers.
pub(crate) async fn decode_images(
    containers: &[Vec<u8>],
    used: &HashSet<&str>,
) -> Result<HashMap<String, Image>, Error> {
    let containers = containers
        .iter()
        .map(|bytes| Container::parse(bytes))
        .collect::<Result<Vec<_>, _>>()?;
    let files: Vec<_> = containers
        .iter()
        .flat_map(Container::files)
        .filter(|file| used.contains(file.name))
        .collect();
    let images = try_join_all(files.iter().map(|file| decode(file.data))).await?;
    Ok(files
        .iter()
        .map(|file| file.name.to_owned())
        .zip(images)
        .collect())
}

/// Starts the workers ahead of the first texture.
pub(crate) fn start() {
    POOL.with_borrow_mut(|pool| {
        if matches!(pool, Pool::Unstarted) {
            *pool = Workers::spawn().map_or(Pool::Unavailable, Pool::Running);
        }
    });
}

/// One texture's pixels, from a worker, or from the page when the workers
/// are not there or failed.
async fn decode(data: &[u8]) -> Result<Image, Error> {
    start();
    let reply = POOL.with_borrow_mut(|pool| match pool {
        Pool::Running(workers) if !workers.failed => Some(workers.submit(data)),
        _ => None,
    });
    if let Some(reply) = reply
        && let Ok(reply) = JsFuture::from(reply).await
        && let Some(image) = image_from(&reply)
    {
        return Ok(image);
    }
    Image::decode(data)
}

/// The image of a worker's reply, `None` for an error reply.
fn image_from(reply: &JsValue) -> Option<Image> {
    let field = |name: &str| Reflect::get(reply, &JsValue::from_str(name)).ok();
    let rgba: Uint8Array = field("rgba")?.dyn_into().ok()?;
    Some(Image {
        width: field("width")?.as_f64()? as u32,
        height: field("height")?.as_f64()? as u32,
        rgba: rgba.to_vec(),
    })
}

enum Pool {
    Unstarted,
    Running(Workers),
    Unavailable,
}

thread_local! {
    static POOL: RefCell<Pool> = const { RefCell::new(Pool::Unstarted) };
}

struct Workers {
    workers: Vec<Worker>,
    /// Encoded bytes each worker has yet to decode: textures go to the
    /// least loaded, as their sizes vary a thousandfold.
    queued: Vec<usize>,
    next_id: u32,
    /// Each texture under way, by request id.
    pending: HashMap<u32, Request>,
    /// Set when a worker fails: later textures decode on the page.
    failed: bool,
    _on_message: Closure<dyn FnMut(MessageEvent)>,
    _on_error: Closure<dyn FnMut(web_sys::Event)>,
}

/// A texture sent to a worker.
struct Request {
    worker: usize,
    bytes: usize,
    resolve: Function,
    reject: Function,
}

impl Workers {
    fn spawn() -> Option<Self> {
        let count = web_sys::window()?
            .navigator()
            .hardware_concurrency()
            .clamp(2.0, f64::from(MAX_WORKERS) + 1.0) as u32
            - 1;
        let options = BlobPropertyBag::new();
        options.set_type("text/javascript");
        let source = Blob::new_with_str_sequence_and_options(
            &Array::of1(&JsValue::from_str(WORKER_SOURCE)),
            &options,
        )
        .ok()?;
        let url = Url::create_object_url_with_blob(&source).ok()?;
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let init = Object::new();
        Reflect::set(&init, &"glue".into(), &GLUE_URL.with(|url| url.into())).ok()?;
        Reflect::set(&init, &"module".into(), &wasm_bindgen::module()).ok()?;

        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(|event: MessageEvent| {
            let reply = event.data();
            let Some(id) = Reflect::get(&reply, &"id".into())
                .ok()
                .and_then(|id| id.as_f64())
            else {
                return;
            };
            let settle = POOL.with_borrow_mut(|pool| match pool {
                Pool::Running(workers) => {
                    let request = workers.pending.remove(&(id as u32))?;
                    workers.queued[request.worker] -= request.bytes;
                    Some(request)
                }
                _ => None,
            });
            if let Some(request) = settle {
                let errored = Reflect::has(&reply, &"error".into()).unwrap_or(true);
                let settle = if errored {
                    request.reject
                } else {
                    request.resolve
                };
                let _ = settle.call1(&JsValue::NULL, &reply);
            }
        });
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(|_| {
            let pending = POOL.with_borrow_mut(|pool| match pool {
                Pool::Running(workers) => {
                    workers.failed = true;
                    std::mem::take(&mut workers.pending)
                }
                _ => HashMap::new(),
            });
            for request in pending.into_values() {
                let _ = request.reject.call0(&JsValue::NULL);
            }
        });

        let workers = (0..count)
            .map(|_| {
                let worker = Worker::new_with_options(&url, &options).ok()?;
                worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
                worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));
                worker.post_message(&init).ok()?;
                Some(worker)
            })
            .collect::<Option<Vec<_>>>()
            .filter(|workers| !workers.is_empty())?;
        Some(Self {
            queued: vec![0; workers.len()],
            workers,
            next_id: 0,
            pending: HashMap::new(),
            failed: false,
            _on_message: on_message,
            _on_error: on_error,
        })
    }

    /// Sends a copy of `data` to the least loaded worker; the promise
    /// settles with its reply.
    fn submit(&mut self, data: &[u8]) -> Promise {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let worker = (0..self.workers.len())
            .min_by_key(|&worker| self.queued[worker])
            .unwrap_or_default();
        let promise = Promise::new(&mut |resolve, reject| {
            self.pending.insert(
                id,
                Request {
                    worker,
                    bytes: data.len(),
                    resolve,
                    reject,
                },
            );
        });
        self.queued[worker] += data.len();
        let bytes = Uint8Array::from(data);
        let message = Object::new();
        let sent = Reflect::set(&message, &"id".into(), &id.into())
            .and_then(|_| Reflect::set(&message, &"bytes".into(), &bytes))
            .and_then(|_| {
                self.workers[worker]
                    .post_message_with_transfer(&message, &Array::of1(&bytes.buffer()))
            });
        if sent.is_err()
            && let Some(request) = self.pending.remove(&id)
        {
            self.queued[worker] -= request.bytes;
            let _ = request.reject.call0(&JsValue::NULL);
        }
        promise
    }
}
