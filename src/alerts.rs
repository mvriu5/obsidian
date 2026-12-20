//! Optional operator notifications. Only fixed lifecycle events leave this process.
use std::{
    sync::{
        OnceLock,
        mpsc::{SyncSender, sync_channel},
    },
    thread,
    time::Duration,
};
static EVENTS: OnceLock<SyncSender<Event>> = OnceLock::new();
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Event {
    Ready,
    Interrupted,
    Stall,
    Shutdown,
    Restart,
    Failed,
}
fn payload(event: Event) -> String {
    let message = match event {
        Event::Ready => "Server ready",
        Event::Interrupted => "Unclean shutdown detected. Check the recovery report.",
        Event::Stall => "Tick watchdog alert. Check the local server log.",
        Event::Shutdown => "Server stopped",
        Event::Restart => "Restart requested",
        Event::Failed => "Runtime stopped unexpectedly",
    };
    serde_json::json!({"content":format!("Obsidian · {message}"),"allowed_mentions":{"parse":[]}})
        .to_string()
}
fn valid(url: &str) -> bool {
    let Some((id, token)) = url
        .strip_prefix("https://discord.com/api/webhooks/")
        .and_then(|u| u.split_once('/'))
    else {
        return false;
    };
    (1..=20).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_digit())
        && (16..=256).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
pub(crate) fn notify(e: Event) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.try_send(e);
    }
}
pub(crate) struct Alerts(Option<thread::JoinHandle<()>>);
impl Alerts {
    pub(crate) fn start() -> Self {
        let Ok(url) = std::env::var("OBSIDIAN_DISCORD_WEBHOOK") else {
            return Self(None);
        };
        if !valid(&url) {
            eprintln!("Invalid Discord webhook. Alerts disabled.");
            return Self(None);
        }
        let (tx, rx) = sync_channel(8);
        let job = thread::Builder::new()
            .name("operator-alerts".into())
            .spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .redirects(0)
                    .timeout(Duration::from_secs(3))
                    .build();
                while let Ok(event) = rx.recv() {
                    if !agent
                        .post(&url)
                        .set("Content-Type", "application/json")
                        .send_string(&payload(event))
                        .is_ok_and(|r| (200..300).contains(&r.status()))
                    {
                        eprintln!("Discord notification failed ({event:?})")
                    }
                    if matches!(event, Event::Shutdown | Event::Restart | Event::Failed) {
                        break;
                    }
                }
            });
        match job {
            Ok(handle) => {
                let _ = EVENTS.set(tx);
                Self(Some(handle))
            }
            Err(_) => {
                eprintln!("Alerts worker unavailable");
                Self(None)
            }
        }
    }
    pub(crate) fn finish(self, event: Event) {
        if let Some(job) = self.0 {
            if let Some(tx) = EVENTS.get() {
                let _ = tx.send(event);
            }
            let _ = job.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_origin_only() {
        let url = "https://discord.com/api/webhooks/42/abcdefghijklmnop";
        assert!(valid(url));
        for other in [
            url.replace("discord.com", "discord.com.example"),
            format!("{url}?redirect=true"),
            format!("{url}/extra"),
            url.replace("https:", "http:"),
        ] {
            assert!(!valid(&other))
        }
    }
    #[test]
    fn no_mentions_or_server_data() {
        let v: serde_json::Value = serde_json::from_str(&payload(Event::Stall)).unwrap();
        assert!(
            v["allowed_mentions"]["parse"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(v.as_object().unwrap().len(), 2);
    }
}
