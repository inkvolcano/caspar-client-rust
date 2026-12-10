//! `RundownHttpGetWidget.cpp` and `RundownHttpPostWidget.cpp`: one request to
//! a URL. The two widgets differ only in `sendGet` versus `sendPost`.

use super::{mark_used, trigger_execute, Context, ControlEffect, Effect, ItemBase};
use crate::effect::Scheduler;
use crate::PlayoutType;

/// GET or POST.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// `GET`.
    Get,
    /// `POST`.
    Post,
}

/// The fields `HttpGetCommand` / `HttpPostCommand` give the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct HttpItem {
    /// HTTP method.
    pub method: Method,
    /// State every command or item shares.
    pub base: ItemBase,
    /// URL.
    pub url: String,
    /// `getHttpData()`: the rows as query items, in order. Whoever sends the
    /// request puts them in a `QUrlQuery` (`caspar_web::UrlQuery`), as the
    /// original's command does.
    pub http_data: Vec<(String, String)>,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
}

impl HttpItem {
    /// `executeCommand`. A delayed play needs a URL; Play Now sends even
    /// with an empty one, as the original does.
    pub fn execute(&self, kind: PlayoutType, ctx: &Context) -> Vec<Effect> {
        trigger_execute(
            &self.base,
            self.trigger_on_next,
            kind,
            || !self.url.is_empty(),
            || self.execute_play(ctx),
            || self.execute_stop(),
        )
    }

    /// `executePlay`.
    pub fn execute_play(&self, ctx: &Context) -> Vec<Effect> {
        let (url, data) = (self.url.clone(), self.http_data.clone());
        let mut effects = vec![match self.method {
            Method::Get => ControlEffect::HttpGet { url, data },
            Method::Post => ControlEffect::HttpPost { url, data },
        }
        .into()];
        mark_used(ctx, &mut effects);
        effects
    }

    /// `executeStop`: only cancels the timers.
    pub fn execute_stop(&self) -> Vec<Effect> {
        vec![Effect::Cancel(Scheduler::Main)]
    }
}
