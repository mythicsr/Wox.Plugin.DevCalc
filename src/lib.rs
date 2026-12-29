pub mod eval;
pub mod functions;
pub mod highlight;
pub mod lexer;
pub mod parser;
pub mod sheet;
pub mod value;

mod launcher;
mod state;
mod window;

use wox_plugin::*;

#[derive(Default)]
pub struct DevCalc;

impl WoxPlugin for DevCalc {
    fn query(&mut self, ctx: &Context, api: &WoxApi, query: Query) -> PluginResult<QueryResponse> {
        Ok(launcher::query(ctx, api, &query))
    }
}

export_wox_plugin!(DevCalc);
