use super::{Router, backup_dir, router, routing, write_backup};
use crate::router::Version;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Default)]
pub struct State {
    pub router: Option<Arc<Router>>,
    pub version: Option<Arc<Version>>,
    pub config: Vec<String>,
    pub ifname: Option<String>,
    pub pending: Option<Pending>,
    pub generation: u64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Operation {
    Server,
    Routing,
}

pub enum Changes {
    Server(Vec<String>),
    Routing {
        batches: Vec<routing::Batch>,
        partial: bool,
    },
}

pub struct Pending {
    pub snapshot: Vec<String>,
    changes: Changes,
    pub next: usize,
}

impl State {
    pub fn prepare(&mut self, changes: Changes, snapshot: Vec<String>) -> u64 {
        self.generation += 1;
        self.pending = Some(Pending {
            snapshot,
            changes,
            next: 0,
        });
        self.generation
    }

    pub fn take_step(&mut self, body: &Value, operation: Operation) -> Result<Pending, String> {
        let err = match operation {
            Operation::Server => tr!(
                "План устарел, нажмите «Показать изменения» ещё раз.",
                "Plan expired. Select Preview Changes again."
            ),
            Operation::Routing => tr!(
                "План устарел, нажмите «Проверить изменения» ещё раз.",
                "Plan expired. Select Check for Updates again."
            ),
        };
        let pending = self.pending.as_ref().ok_or(err)?;
        let valid = match &pending.changes {
            Changes::Server(cmds) => operation == Operation::Server && pending.next < cmds.len(),
            Changes::Routing { batches, .. } => {
                operation == Operation::Routing && pending.next < batches.len()
            }
        };
        if !valid
            || body["planId"].as_u64() != Some(self.generation)
            || body["index"].as_u64() != Some(pending.next as u64)
        {
            return Err(err.into());
        }
        if pending.next == 0
            && matches!(pending.changes, Changes::Routing { partial: true, .. })
            && body["acceptSkipped"] != true
        {
            return Err(tr!(
                "Подтвердите обновление с пропущенными доменами.",
                "Confirm the update with skipped domains."
            )
            .into());
        }
        self.pending.take().ok_or_else(|| err.into())
    }

    pub fn execute(&mut self, body: &Value, operation: Operation) -> Result<Value, String> {
        // Only reinsert the plan after a confirmed, non-final step.
        let mut op = self.take_step(body, operation)?;
        let router = router(self)?;
        let backup = if op.next == 0 {
            Some(write_backup(&backup_dir(), &op.snapshot)?)
        } else {
            None
        };
        let (errors, total, stage, checkpoint) = match &op.changes {
            Changes::Server(commands) => {
                (router.run(&commands[op.next])?, commands.len(), "", false)
            }
            Changes::Routing { batches, .. } => {
                let batch = &batches[op.next];
                (
                    router.run_batch(&batch.cmds)?,
                    batches.len(),
                    batch.stage.as_str(),
                    batch.checkpoint,
                )
            }
        };
        let result = json!({"ok":errors.is_empty(),"errors":errors,"backup":backup,"stage":stage,"checkpoint":checkpoint});
        op.next += 1;
        if errors.is_empty() && op.next < total {
            self.pending = Some(op);
        }
        Ok(result)
    }

    pub fn stop(&mut self, body: &Value) -> Result<(), String> {
        let paused = self.pending.as_ref().is_some_and(|p| {
            matches!(&p.changes, Changes::Routing{batches,..}
            if p.next>0 && batches[p.next-1].checkpoint)
        });
        if !paused || body["planId"].as_u64() != Some(self.generation) {
            return Err(tr!("Нет приостановленного обновления.", "No update is paused.").into());
        }
        self.pending = None;
        Ok(())
    }
}
