use super::*;
use crate::{console, dashboard, dashboard_lab::Lab};
use serde_json::json;

pub(super) struct Admin {
    http: dashboard::Dashboard,
    standalone_lab: bool,
    history: dashboard_state::History,
    lab: Lab,
    sample: Instant,
    refresh: Instant,
}
impl Admin {
    pub(super) fn open(port: u16) -> Option<Self> {
        if std::env::var_os("OBSIDIAN_NO_DASHBOARD").is_some() {
            return None;
        }
        let http = dashboard::start(port)?;
        console::log("DASH", "Lokale Verwaltung gestartet");
        Some(Self {
            http,
            standalone_lab: std::env::var_os("OBSIDIAN_STANDALONE_LAB").is_some(),
            history: Default::default(),
            lab: Default::default(),
            sample: Instant::now(),
            refresh: Instant::now(),
        })
    }
    pub(super) fn tick(&mut self, players: &mut [Player], rt: &mut Runtime, m: &Metrics) {
        let now = Instant::now();
        let mut changed = false;
        if let Some((v, reply)) = self.http.poll() {
            let kind = v["action"].as_str().unwrap_or("");
            let result = match kind {
                "labStart" | "labStop" if self.standalone_lab => {
                    Err("Dieses Lab wird über Start-Lab.cmd verwaltet.".into())
                }
                "labStart" => self
                    .lab
                    .start(rt.cfg.network.dashboard_port)
                    .map(|()| "Lab startet.".to_string()),
                "labStop" => self.lab.stop().map(|()| "Lab wird beendet.".to_string()),
                _ => dashboard_actions::run(&v, players, rt, m),
            };
            let response = match result {
                Ok(msg) => {
                    changed = true;
                    console::log("ADMIN", &format!("Dashboard · {kind}"));
                    json!({"ok":true,"message":msg})
                }
                Err(msg) => json!({"ok":false,"error":msg}),
            };
            let _ = reply.try_send(response);
        }
        if now >= self.sample {
            self.history.sample(players, rt, m);
            self.sample = now + Duration::from_secs(1);
        }
        if (changed || now >= self.refresh) && self.http.wanted() {
            let mut state = self.history.snapshot(players, rt, m);
            state["standaloneLab"] = json!(self.standalone_lab);
            state["labRunning"] = json!(self.standalone_lab || self.lab.running());
            state["labStatus"] = json!(if self.standalone_lab {
                "running"
            } else {
                self.lab.status()
            });
            state["log"] = console::recent();
            self.http.publish(state);
            self.refresh =
                now + Duration::from_millis(if rt.matches.is_empty() { 750 } else { 300 });
        }
    }
}
