use super::text_edit::TextEdit;
use super::widgets::Tween;
use super::{AppEvent, Application, Card, Control, HISTORY_LINES, PARTIAL_AFTER, Purpose, Run};
use crate::actions;
use crate::actions::TransientPlan;
use crate::job;
use crate::job::{Job, Outcome};
use crate::tree::NodeKind;
use std::sync::{Arc, Mutex};
use std::time::Instant;

impl Application {
    pub(super) fn start_download(&mut self) {
        if self.downloads.zonetool {
            return;
        }
        self.downloads.zonetool = true;
        self.downloads.zonetool_fault = None;
        let base = self.folder.clone();
        self.worker(move || AppEvent::Zonetool(crate::download::zonetool(&base)));
    }

    pub(super) fn discover(&mut self) {
        self.worker(|| AppEvent::Discovered(crate::steam::installed_games()));
    }

    pub(super) fn start_job(&mut self, job: Result<Job, String>) {
        let job = match job {
            Ok(job) => job,
            Err(message) => {
                return self.open_card(Card::Message {
                    title: "Error".into(),
                    text: message,
                });
            }
        };
        self.save();
        self.log_pane.selection = None;
        self.log_pane.follow = true;
        self.log_pane.unseen = 0;
        self.result = None;
        self.log_pane.file = None;
        let title = job.title.clone();
        let proxy = Mutex::new(self.proxy.lock().unwrap().clone());
        let running = job::start(job, move || {
            let _ = proxy.lock().unwrap().send_event(AppEvent::Wake);
        });
        self.run = Some(Run {
            started: running.started,
            heard: running.started,
            running: Some(running),
            step: title,
            partial: None,
        });
        self.motion.strip_at = Instant::now();
        if self
            .input
            .focus
            .is_some_and(|focused| !self.enabled(focused))
        {
            self.input.focus = None;
        }
        self.request_redraw();
    }

    pub(super) fn take_inbox(&mut self) {
        let Some(run) = self.run.as_mut() else { return };
        let Some(running) = run.running.as_ref() else {
            return;
        };
        let inbox = running.take_inbox();
        let added = inbox.lines.len();
        for line in inbox.lines {
            self.log.push(line);
        }
        run.step = inbox.step.clone();
        if added > 0 || inbox.partial != run.partial {
            run.heard = Instant::now();
        }
        run.partial = inbox.partial.clone();
        if inbox.log_file.is_some() {
            self.log_pane.file = inbox.log_file.clone();
        }
        if !self.log_pane.follow {
            self.log_pane.unseen += added;
        }
        self.update_provisional();
        if let Some((outcome, after)) = inbox.finished {
            let elapsed = self.elapsed();
            let text = match outcome {
                Outcome::Done => format!("Done in {}", job::elapsed_text(elapsed)),
                Outcome::Failed => "Failed".into(),
                Outcome::Stopped => "Stopped".into(),
            };
            self.result = Some((outcome, text));
            self.run = None;
            self.log.provisional = None;
            self.save_history();
            for game in after.refresh {
                self.refresh_tree(game);
            }
            if let Some((game, path)) = after.select {
                self.tree.pending_select = Some((game, path));
                self.switch_tab(game);
                self.refresh_tree(game);
            }
            if let Some(path) = after.reveal {
                crate::platform::reveal(&path);
            }
            if outcome == Outcome::Done {
                self.tree.info = self.compute_info();
            }
            return self.request_redraw();
        }
        self.request_log_redraw();
    }

    pub(super) fn update_provisional(&mut self) {
        let shown = self
            .run
            .as_ref()
            .and_then(|run| run.partial.as_ref())
            .filter(|(_, at)| at.elapsed() >= PARTIAL_AFTER)
            .and_then(|(text, _)| crate::log::unfinished_message(text))
            .map(str::to_string);
        if shown != self.log.provisional {
            self.log.provisional = shown;
            self.log.revision += 1;
        }
    }

    pub(super) fn stop(&mut self) {
        if let Some(running) = self.run.as_ref().and_then(|run| run.running.as_ref()) {
            running.stop();
        }
    }

    pub(super) fn export(&mut self, typed: Option<String>) {
        let Some(environment) = self.environment() else {
            return;
        };
        let bulk = self.bulk_zones();
        let sources = match (typed, self.tree.info.kind) {
            (Some(zone), _) => vec![zone],
            (None, _) if !bulk.is_empty() => bulk,
            (None, Some(NodeKind::Zone)) => vec![self.tree.info.argument.clone()],
            (None, Some(NodeKind::Usermap)) => {
                let Some(row) = self.tree.selected.and_then(|index| self.rows().get(index)) else {
                    return;
                };
                let load = crate::zone::load_zone(&row.label);
                let load_file = row.path.join(crate::zone::fastfile(&load));
                let mut zones = vec![row.argument()];
                if load_file.is_file() {
                    zones.push(if row.loose {
                        crate::platform::path_text(&load_file)
                    } else {
                        load
                    });
                }
                zones
            }
            _ => return self.prompt(Purpose::Export),
        };
        let converts = self.settings.auto_convert && self.target != self.tab;
        let convert = if converts || self.tab.requires_relay(self.target) {
            actions::auto_convert
        } else {
            actions::export
        };
        let job = convert(
            &self.settings,
            &environment,
            self.tab,
            self.target,
            &sources,
        );
        self.start_job(job);
    }

    pub(super) fn prompt(&mut self, purpose: Purpose) {
        let title = match purpose {
            Purpose::Export => "Export Zone".to_string(),
            Purpose::DumpMap => "Dump Map".to_string(),
            Purpose::PortWeapon => "Quick Port Weapon".to_string(),
            Purpose::Transient => "Build Transient Zones".to_string(),
            Purpose::Tool(tool) => tool.title().to_string(),
        };
        let label = match purpose {
            Purpose::PortWeapon => "IW7 weapon name, then an optional display name:".to_string(),
            Purpose::DumpMap => format!("{} map name:", self.tab.label()),
            Purpose::Transient => "Mod CSV in zone_source:".to_string(),
            _ => format!("{} zone name:", self.tab.label()),
        };
        self.open_card(Card::Prompt {
            title,
            label,
            edit: TextEdit::default(),
            purpose,
        });
        self.input.focus = Some(Control::PromptField);
    }

    pub(super) fn run_tool(&mut self, purpose: Purpose, zone: String) {
        let Some(environment) = self.environment() else {
            return;
        };
        let job = match purpose {
            Purpose::Export => return self.export(Some(zone)),
            Purpose::Transient => return self.plan_transient(zone),
            Purpose::DumpMap => {
                actions::dump_map(&self.settings, &environment, self.tab, self.target, &zone)
            }
            Purpose::PortWeapon => actions::port_weapon(&self.settings, &environment, &zone),
            Purpose::Tool(tool) => {
                actions::run_tool(&self.settings, &environment, self.tab, tool, &zone)
            }
        };
        self.start_job(job);
    }

    pub(super) fn plan_transient(&mut self, zone: String) {
        let settings = self.settings.clone();
        let game = self.tab;
        self.worker(move || {
            let plan = actions::plan_transient(&settings, game, &zone);
            AppEvent::Transient(game, plan.map(Arc::new))
        });
    }

    pub(super) fn show_transient_plan(&mut self, plan: Result<Arc<TransientPlan>, String>) {
        self.open_card(match plan {
            Ok(plan) => Card::Transient(plan),
            Err(text) => Card::Message {
                title: "Build Transient Zones".into(),
                text,
            },
        });
    }

    pub(super) fn build_transient(&mut self, plan: Arc<TransientPlan>) {
        let Some(environment) = self.environment() else {
            return;
        };
        let job = actions::build_transient(&self.settings, &environment, plan);
        self.start_job(job);
    }

    pub(super) fn open_logs(&self) {
        let logs = crate::storage::log_folder(&self.folder);
        let _ = std::fs::create_dir_all(&logs);
        crate::platform::open(&logs);
    }

    pub(super) fn clear_log(&mut self) {
        self.log.clear();
        self.log_pane.selection = None;
        self.log_pane.find_hit = None;
        self.result = None;
        self.log_pane.scroll = Tween::settled(0.0);
        self.log_pane.horizontal_scroll = 0.0;
        self.log_pane.follow = true;
        self.log_pane.unseen = 0;
        self.save_history();
    }

    pub(super) fn save_history(&self) {
        if let Some(writer) = self.writer.as_ref() {
            writer.save_history(self.log.history_text(HISTORY_LINES));
        }
    }
}
