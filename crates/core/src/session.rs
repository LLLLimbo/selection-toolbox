//! A session belongs to exactly one open workspace. A later login always gets a
//! new instance so an old handle can never regain access.
use crate::error::{CoreError, CoreResult};
use chrono::{DateTime, Utc};
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{watch, RwLock};

#[derive(Clone, Copy)]
struct Deadline {
    expires: DateTime<Utc>,
    started: Instant,
    valid_for: Duration,
}

impl Deadline {
    fn new(expires: DateTime<Utc>) -> Self {
        Self {
            expires,
            started: Instant::now(),
            valid_for: (expires - Utc::now()).to_std().unwrap_or_default(),
        }
    }

    // Wall time catches sleep/resume. Monotonic time prevents a backwards
    // clock adjustment from extending an already-issued session.
    fn remaining(self) -> Duration {
        self.valid_for
            .saturating_sub(self.started.elapsed())
            .min((self.expires - Utc::now()).to_std().unwrap_or_default())
    }
}

#[derive(Clone)]
pub struct Session {
    deadline: watch::Sender<Option<Deadline>>,
    jobs: Arc<RwLock<()>>,
}

impl Session {
    pub fn until(expires: DateTime<Utc>) -> Self {
        Self {
            deadline: watch::channel(Some(Deadline::new(expires))).0,
            jobs: Arc::default(),
        }
    }

    pub fn active(&self) -> bool {
        self.deadline
            .borrow()
            .is_some_and(|d| !d.remaining().is_zero())
    }

    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.jobs, &other.jobs)
    }

    pub fn check(&self) -> CoreResult<()> {
        self.active().then_some(()).ok_or(CoreError::AuthRequired)
    }

    pub fn renew(&self, expires: DateTime<Utc>) -> CoreResult<()> {
        let changed = self.deadline.send_if_modified(|old| {
            let next = Deadline::new(expires);
            if old.is_none_or(|d| d.remaining().is_zero()) || next.remaining().is_zero() {
                return false;
            }
            *old = Some(next);
            true
        });
        changed.then_some(()).ok_or(CoreError::AuthRequired)
    }

    pub fn revoke(&self) {
        self.deadline.send_replace(None);
    }

    /// Timer-free signal for foreground executors. Expiration also ends in
    /// revoke() when the login controller takes the workspace offline.
    pub async fn revoked(&self) {
        let mut updates = self.deadline.subscribe();
        let _ = updates.wait_for(Option::is_none).await;
    }

    pub async fn ended(&self) {
        let mut updates = self.deadline.subscribe();
        loop {
            let left = updates
                .borrow_and_update()
                .map(Deadline::remaining)
                .unwrap_or_default();
            if left.is_zero() {
                return;
            }
            tokio::select! {
                _ = tokio::time::sleep(left.min(Duration::from_secs(1))) => {}
                _ = updates.changed() => {}
            }
        }
    }

    /// Cancel all work belonging to this session, including requests admitted
    /// on a connection established before logout. Discard any racing result.
    pub async fn run<T>(&self, work: impl Future<Output = T>) -> CoreResult<T> {
        self.check()?;
        let _job = self.jobs.read().await;
        self.check()?;
        tokio::select! {
            biased;
            _ = self.ended() => Err(CoreError::AuthRequired),
            output = work => self.check().map(|_| output),
        }
    }

    /// A started blocking job cannot be aborted. Keep it in the drain barrier
    /// even if the async caller is canceled while waiting for it.
    pub async fn blocking<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> CoreResult<T> + Send + 'static,
    ) -> CoreResult<T> {
        self.check()?;
        let guard = self.jobs.clone().read_owned().await;
        let session = self.clone();
        let result = tokio::task::spawn_blocking(move || {
            let _guard = guard;
            session.check()?;
            job()
        })
        .await
        .map_err(|_| CoreError::Internal("后台任务中断".into()))?;
        self.check()?;
        result
    }

    pub async fn drain(&self) {
        self.revoke();
        drop(self.jobs.write().await);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    #[tokio::test]
    async fn revoked_handle_cannot_refresh_or_deliver_late_work() {
        let session = Session::until(Utc::now() + TimeDelta::minutes(5));
        let other = session.clone();
        let job = session.run(async move {
            other.revoke();
            42
        });
        assert!(matches!(job.await, Err(CoreError::AuthRequired)));
        assert!(session.renew(Utc::now() + TimeDelta::days(1)).is_err());
        session.drain().await;
        assert!(session
            .run(async { panic!("must never start") })
            .await
            .is_err());
    }

    #[tokio::test]
    async fn drain_waits_for_started_blocking_jobs_and_rejects_their_output() {
        let session = Session::until(Utc::now() + TimeDelta::minutes(5));
        let (entered, started) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let worker = session.clone();
        let task = tokio::spawn(async move {
            worker
                .blocking(move || {
                    entered.send(()).unwrap();
                    wait.recv_timeout(Duration::from_secs(5)).unwrap();
                    Ok(42)
                })
                .await
        });
        started.await.unwrap();
        session.revoke();
        assert!(
            tokio::time::timeout(Duration::from_millis(30), session.drain())
                .await
                .is_err()
        );
        release.send(()).unwrap();
        session.drain().await;
        assert!(matches!(task.await.unwrap(), Err(CoreError::AuthRequired)));
        assert!(session.blocking::<()>(|| panic!("revoked")).await.is_err());
    }

    #[tokio::test]
    async fn renewal_replaces_the_previous_deadline_and_expiry_is_terminal() {
        let session = Session::until(Utc::now() + TimeDelta::seconds(60));
        session
            .renew(Utc::now() + TimeDelta::milliseconds(50))
            .unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            session.run(std::future::pending::<()>()),
        )
        .await
        .unwrap();
        assert!(matches!(result, Err(CoreError::AuthRequired)));
        assert!(session.renew(Utc::now() + TimeDelta::days(1)).is_err());
    }
}
