//! What bindaru refuses before anything runs, worded for this system: an install while upgrades
//! are waiting (bindleUP's job first), and a removal the system would not start without.
use bindaru_core::failure::Explained;
use bindaru_core::plan::Plan;
use bindaru_core::protocol::Request;
use bindaru_core::{guard, keep};
use std::path::Path;

/// bindleUP is installed (it comes with Bindle): the place a system upgrade is sent to.
pub fn has_bindleup() -> bool {
    ["/usr/bin/bindleup", "/usr/local/bin/bindleup"]
        .iter()
        .any(|p| Path::new(p).exists())
}

/// A reason that names bindleUP only where there is one.
pub fn worded(why: Explained) -> Explained {
    if has_bindleup() {
        why
    } else {
        why.without_bindleup()
    }
}

/// Why this plan can't run now, or `None`.
pub fn refusal(plan: &Plan) -> Option<Explained> {
    match plan.action {
        "install" => guard::partial_upgrade(&crate::sys::waiting_upgrades()).map(worded),
        "remove" => {
            let names: Vec<String> = plan
                .steps
                .iter()
                .filter_map(|s| match &s.request {
                    Some(Request::Remove { names, .. }) => Some(names.clone()),
                    _ => None,
                })
                .flatten()
                .collect();
            let typed: Vec<String> = plan
                .steps
                .iter()
                .filter_map(|s| match &s.request {
                    Some(Request::Remove { typed, .. }) => Some(typed.clone()),
                    _ => None,
                })
                .flatten()
                .collect();
            let held = keep::held(&crate::sys::held_packages(), &names);
            let have = crate::sys::installed_names().ok();
            let stop = have
                .and_then(|h| keep::not_installed(&names, &h))
                .or_else(|| keep::refuses(&names, &crate::sys::kernels()))
                .or_else(|| keep::needs_typing(&held, &typed));
            stop.map(|message| Explained {
                message,
                needs_upgrade: false,
            })
        }
        _ => None,
    }
}
