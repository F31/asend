mod assets;
mod assistant;
mod config;
mod entry;
mod files_api;
mod hosting_api;
mod http;
mod messages_api;
mod notices_api;
mod pairing_api;
mod preferences;
mod prelude;
mod projections;
mod relay_api;
mod requests;
mod routes;
mod runtime;
mod server;
mod state;
mod util;

pub(crate) use assets::*;
pub(crate) use assistant::*;
pub(crate) use config::*;
pub(crate) use files_api::*;
pub(crate) use hosting_api::*;
pub(crate) use http::*;
pub(crate) use messages_api::*;
pub(crate) use notices_api::*;
pub(crate) use pairing_api::*;
pub(crate) use preferences::*;
pub(crate) use projections::*;
pub(crate) use relay_api::*;
pub(crate) use requests::*;
pub(crate) use routes::*;
pub(crate) use runtime::*;
pub(crate) use server::*;
pub(crate) use state::*;
pub(crate) use util::*;

fn main() {
    let worker = std::thread::Builder::new()
        .name("asend-desktop-main".to_string())
        .stack_size(asend_kernel::config::RUNTIME_THREAD_STACK_BYTES)
        .spawn(|| {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_stack_size(asend_kernel::config::RUNTIME_THREAD_STACK_BYTES)
                .build()
                .expect("build asend-desktop runtime");
            runtime.block_on(entry::run_cli());
        })
        .expect("spawn asend-desktop main thread");
    if let Err(payload) = worker.join() {
        std::panic::resume_unwind(payload);
    }
}
