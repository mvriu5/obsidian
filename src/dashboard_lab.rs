//! An explicitly started local sandbox, separate from the live server.
//! All polling on the simulation thread is nonblocking.
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
};

struct Instance {
    child: Child,
    ready: Receiver<()>,
}

#[derive(Default)]
pub struct Lab {
    instance: Option<Instance>,
    state: Phase,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Starting,
    Running,
    Stopping,
    Failed,
}

impl Lab {
    fn poll(&mut self) {
        let Some(instance) = &mut self.instance else {
            return;
        };
        match instance.child.try_wait() {
            Ok(Some(_)) => {
                self.instance = None;
                self.state = if self.state == Phase::Stopping {
                    Phase::Idle
                } else {
                    Phase::Failed
                };
            }
            Ok(None) if self.state == Phase::Starting && instance.ready.try_recv().is_ok() => {
                self.state = Phase::Running;
            }
            Ok(None) => {}
            Err(e) => eprintln!("Lab status: {e}"),
        }
    }

    pub fn status(&mut self) -> &'static str {
        self.poll();
        match self.state {
            Phase::Idle => "idle",
            Phase::Starting => "starting",
            Phase::Running => "running",
            Phase::Stopping => "stopping",
            Phase::Failed => "failed",
        }
    }

    pub fn running(&mut self) -> bool {
        self.poll();
        self.state == Phase::Running
    }

    pub fn start(&mut self, port: u16) -> Result<(), String> {
        self.poll();
        if self.instance.is_some() {
            return Err("Das Lab läuft bereits oder wechselt gerade den Zustand.".into());
        }
        let script = std::path::Path::new("tools/lab/main.mjs");
        if !script.is_file() {
            return Err("tools/lab/main.mjs fehlt. Obsidian im Projektordner starten.".into());
        }
        for port in [8765, 8767, 25566] {
            TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).map_err(|_| {
                format!("Port {port} ist belegt. Ein separat gestartetes Lab oder den Online-Test zuerst beenden.")
            })?;
        }
        let mut cmd = Command::new("node");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let mut child = cmd
            .arg(script)
            .args(["--launch", "--managed"])
            .env("OBSIDIAN_DASHBOARD_PORT", port.to_string())
            .env(
                "OBSIDIAN_LAB_EXE",
                std::env::current_exe().map_err(|e| e.to_string())?,
            )
            .env_remove("OBSIDIAN_VELOCITY_SECRET")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Lab benötigt Node.js 22 oder neuer. {e}"))?;
        let out = child.stdout.take().expect("piped Lab stdout");
        let (tx, ready) = mpsc::sync_channel(1);
        let reader = thread::Builder::new()
            .name("lab-output".into())
            .spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if line == "OBSIDIAN_LAB_READY" {
                        let _ = tx.try_send(());
                    }
                }
            });
        self.instance = Some(Instance { child, ready });
        self.state = Phase::Starting;
        if let Err(e) = reader {
            self.stop()?;
            return Err(format!("Lab-Ausgabe konnte nicht geöffnet werden. {e}"));
        }
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), String> {
        self.poll();
        let Some(instance) = &mut self.instance else {
            return Err("Kein vom Dashboard gestartetes Lab aktiv.".into());
        };
        // Node closes all test clients and sends 'obsidian stop' to its sandbox.
        drop(instance.child.stdin.take());
        self.state = Phase::Stopping;
        Ok(())
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        if let Some(mut instance) = self.instance.take() {
            drop(instance.child.stdin.take());
            // Only on server shutdown, never on a simulation tick.
            let _ = instance.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unmanaged_process_is_never_stopped() {
        let mut lab = Lab::default();
        assert_eq!(lab.status(), "idle");
        assert!(!lab.running());
        assert!(lab.stop().is_err());
    }
}
