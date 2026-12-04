use std::{cmp::Reverse, sync::Mutex};

use super::{DatabaseError, DatabaseFuture, DatabaseResult};

type TransactionCallback = Box<dyn FnOnce() -> DatabaseFuture<'static, DatabaseResult<()>> + Send>;

#[derive(Default)]
struct TransactionRecord {
    level: u32,
    callbacks: Vec<TransactionCallback>,
    rollback_callbacks: Vec<TransactionCallback>,
    committed_children: Vec<TransactionRecord>,
}

impl TransactionRecord {
    fn stage(mut self, records: &mut Vec<Self>) {
        for child in std::mem::take(&mut self.committed_children) {
            child.stage(records);
        }
        records.push(self);
    }

    fn collect_rollback_callbacks(mut self, callbacks: &mut Vec<TransactionCallback>) {
        Self::rollback_children(self.committed_children, callbacks);
        callbacks.append(&mut self.rollback_callbacks);
    }

    fn rollback_children(mut children: Vec<Self>, callbacks: &mut Vec<TransactionCallback>) {
        for child in &mut children {
            Self::rollback_children(std::mem::take(&mut child.committed_children), callbacks);
        }
        for mut child in children {
            callbacks.append(&mut child.rollback_callbacks);
        }
    }
}

/// Associates transaction callbacks with one transaction's savepoints.
#[derive(Default)]
pub struct DatabaseTransactionsManager {
    pending: Mutex<Vec<TransactionRecord>>,
}

impl DatabaseTransactionsManager {
    fn records(&self) -> std::sync::MutexGuard<'_, Vec<TransactionRecord>> {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn record_at(records: &mut Vec<TransactionRecord>, level: u32) -> &mut TransactionRecord {
        let index = records.partition_point(|record| record.level < level);
        if records
            .get(index)
            .is_none_or(|record| record.level != level)
        {
            records.insert(
                index,
                TransactionRecord {
                    level,
                    ..Default::default()
                },
            );
        }
        &mut records[index]
    }

    pub(super) fn add(&self, level: u32, callback: TransactionCallback) -> DatabaseResult<()> {
        if level == 0 {
            return Err(DatabaseError::TransactionClosed);
        }
        Self::record_at(&mut self.records(), level)
            .callbacks
            .push(callback);
        Ok(())
    }

    pub(super) fn add_at_level(&self, level: u32, callback: TransactionCallback) {
        Self::record_at(&mut self.records(), level)
            .callbacks
            .push(callback);
    }

    pub(super) fn add_rollback(
        &self,
        level: u32,
        callback: TransactionCallback,
    ) -> DatabaseResult<()> {
        if level == 0 {
            return Err(DatabaseError::TransactionClosed);
        }
        Self::record_at(&mut self.records(), level)
            .rollback_callbacks
            .push(callback);
        Ok(())
    }

    pub(super) fn discard_after(&self, level: u32) {
        self.records().retain(|record| record.level <= level);
    }

    pub(super) async fn rollback(&self, level: u32) -> DatabaseResult<()> {
        let mut discarded = {
            let mut records = self.records();
            let keep = records.partition_point(|record| record.level <= level);
            records.split_off(keep)
        };
        let mut callbacks = Vec::new();
        if level == 0 {
            let mut staged = Vec::new();
            for record in &mut discarded {
                for child in std::mem::take(&mut record.committed_children) {
                    child.stage(&mut staged);
                }
            }
            staged.extend(discarded.into_iter().rev());
            staged.sort_by_key(|record| Reverse(record.level));
            for mut record in staged {
                callbacks.append(&mut record.rollback_callbacks);
            }
        } else {
            for record in discarded.into_iter().rev() {
                record.collect_rollback_callbacks(&mut callbacks);
            }
        }
        for callback in callbacks {
            callback().await.map_err(|source| match source {
                DatabaseError::AfterRollback { .. } => source,
                source => DatabaseError::AfterRollback {
                    source: Box::new(source),
                },
            })?;
        }
        Ok(())
    }

    pub(super) async fn commit(&self, level: u32) -> DatabaseResult<()> {
        let record = {
            let mut records = self.records();
            if records.last().is_none_or(|record| record.level != level) {
                return Ok(());
            }
            let record = records.pop().expect("active transaction record");
            if level > 1 {
                Self::record_at(&mut records, level - 1)
                    .committed_children
                    .push(record);
                return Ok(());
            }
            record
        };
        let mut staged = Vec::new();
        record.stage(&mut staged);
        for callback in staged.into_iter().flat_map(|record| record.callbacks) {
            callback().await.map_err(|source| match source {
                DatabaseError::AfterCommit { .. } => source,
                source => DatabaseError::AfterCommit {
                    source: Box::new(source),
                },
            })?;
        }
        Ok(())
    }
}
