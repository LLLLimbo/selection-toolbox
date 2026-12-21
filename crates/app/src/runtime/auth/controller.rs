use super::{
    provider::{Provider, Renewal},
    vault::Vault,
    AuthError, Command, LoginState, Refresh, Verified,
};
use crate::runtime::{
    background::{self, AppRuntime},
    restore::Staged,
};
use chrono::Utc;
use ozon_sel_core::{
    error::CoreError, images::ImageCache, service::AppService, session::Session, workspace::Binding,
};
use ozon_sel_mcp::dispatcher::McpAccess;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};

#[cfg(test)]
#[path = "controller_tests.rs"]
mod tests;

pub(super) struct Controller {
    pub vault: Vault,
    pub rx: mpsc::UnboundedReceiver<Command>,
    pub changes: watch::Sender<LoginState>,
    pub access: McpAccess,
    pub provider: Result<Provider, AuthError>,
}

enum Next {
    Resume,
    Interactive,
    Idle(Option<AuthError>),
    Quit,
}

enum End {
    Quit,
    SignOut,
    Reject(AuthError),
    Expired,
    Restore(Staged),
}

impl Controller {
    fn publish(&self, state: LoginState) {
        self.changes.send_replace(state);
    }

    pub async fn run(&mut self) {
        let mut next = Next::Resume;
        let mut choose = false;
        loop {
            next = match next {
                Next::Idle(error) => {
                    self.publish(LoginState::SignedOut(error));
                    match self.rx.recv().await {
                        Some(Command::SignIn) => Next::Interactive,
                        Some(Command::Retry) => Next::Resume,
                        Some(Command::SignOut) => {
                            choose = true;
                            Next::Idle(self.vault.clear().await.err())
                        }
                        Some(Command::Quit) | None => Next::Quit,
                        _ => Next::Idle(error),
                    }
                }
                Next::Resume => {
                    self.publish(LoginState::Checking);
                    match self.provider.clone() {
                        Err(err) => Next::Idle(Some(err)),
                        Ok(provider) => match self.vault.load().await {
                            Err(AuthError::Invalid) => self.reject(AuthError::Invalid).await,
                            Err(err) => Next::Idle(Some(err)),
                            Ok((None, previously_signed_out)) => {
                                choose = previously_signed_out;
                                Next::Idle(None)
                            }
                            Ok((Some(saved), _)) => {
                                choose = true;
                                tokio::select! {
                                    biased;
                                    msg=self.rx.recv()=>self.interrupted(msg).await,
                                    result=provider.refresh(&saved)=>match result {
                                        Ok(Renewal::Verified(verified))=>self.operate(&provider,verified,false).await,
                                        Ok(Renewal::AwaitingProfile(grant))=>{
                                            match self.vault.save(Some(&grant), false).await {
                                                Ok(()) => Next::Idle(Some(AuthError::Network)),
                                                Err(err) => self.reject(err).await,
                                            }
                                        }
                                        Err(AuthError::Network)=>Next::Idle(Some(AuthError::Network)),
                                        Err(err)=>self.reject(err).await,
                                    }
                                }
                            }
                        },
                    }
                }
                Next::Interactive => {
                    let Ok(provider) = self.provider.clone() else {
                        next = Next::Idle(Some(AuthError::Config));
                        continue;
                    };
                    self.publish(LoginState::Browser);
                    let force = choose;
                    choose = true;
                    tokio::select! {
                        biased;
                        msg=self.rx.recv()=>self.interrupted(msg).await,
                        result=provider.sign_in(force)=>match result {
                            Ok(verified)=>self.operate(&provider,verified,true).await,
                            Err(err)=>Next::Idle(Some(err)),
                        }
                    }
                }
                Next::Quit => break,
            };
        }
        self.access.lock();
        self.publish(LoginState::Stopped);
    }

    async fn interrupted(&self, msg: Option<Command>) -> Next {
        match msg {
            Some(Command::Quit) | None => Next::Quit,
            Some(Command::SignOut) => Next::Idle(self.vault.clear().await.err()),
            Some(Command::SignIn) => Next::Interactive,
            _ => Next::Idle(None),
        }
    }

    async fn reject(&self, err: AuthError) -> Next {
        Next::Idle(Some(self.vault.clear().await.err().unwrap_or(err)))
    }

    async fn revoke(&self, provider: &Provider, refresh: Option<&Refresh>) {
        if let Some(refresh) = refresh {
            let _ = timeout(Duration::from_secs(3), provider.revoke(refresh)).await;
        }
    }

    async fn operate(
        &mut self,
        provider: &Provider,
        mut user: Verified,
        interactive: bool,
    ) -> Next {
        let path = self.vault.dir.join("ozon_selection.db");
        let binding = match user.owner.probe(&path, self.vault.store.clone()).await {
            Ok(value) => value,
            Err(err) => {
                self.revoke(provider, user.refresh.as_ref()).await;
                let error = workspace_error(err);
                return if interactive {
                    Next::Idle(Some(error))
                } else {
                    self.reject(error).await
                };
            }
        };
        if let Ok(msg) = self.rx.try_recv() {
            self.revoke(provider, user.refresh.as_ref()).await;
            return self.interrupted(Some(msg)).await;
        }
        let mut confirmed = None;
        if binding != Binding::Matched {
            if !interactive {
                return self.reject(AuthError::Mismatch).await;
            }
            if !user.account.identifiable {
                self.revoke(provider, user.refresh.as_ref()).await;
                return Next::Idle(Some(AuthError::MissingIdentifier));
            }
            self.publish(LoginState::Confirm {
                label: user.account.label.clone(),
                legacy: binding == Binding::Legacy,
            });
            let until = (user.expires - Utc::now()).to_std().unwrap_or_default();
            let msg = tokio::select! {
                msg=self.rx.recv()=>msg,
                _=sleep(until)=>{
                    self.revoke(provider,user.refresh.as_ref()).await;
                    return Next::Idle(Some(AuthError::Expired));
                }
            };
            if !matches!(msg, Some(Command::Confirm)) {
                self.revoke(provider, user.refresh.as_ref()).await;
                return self.interrupted(msg).await;
            }
            confirmed = Some(binding);
        }
        let mut takeover = false;
        let mut save = true;
        loop {
            self.publish(LoginState::Opening);
            let session = Session::until(user.expires);
            if !session.active() {
                return Next::Idle(Some(AuthError::Expired));
            }
            let db = match user
                .owner
                .open(&path, self.vault.store.clone(), confirmed.take())
                .await
            {
                Ok(db) => db,
                Err(err) => return Next::Idle(Some(workspace_error(err))),
            };
            if save {
                if let Err(err) = self.vault.save(user.refresh.as_ref(), interactive).await {
                    db.pool().close().await;
                    self.revoke(provider, user.refresh.as_ref()).await;
                    return self.reject(err).await;
                }
                save = false;
            }
            let images = ImageCache::new(self.vault.dir.join("images")).ok();
            let service = AppService::new(db, self.vault.store.clone(), images, session.clone());
            let (send, receive) = mpsc::channel(1);
            let runtime =
                background::workspace(service, self.vault.dir.clone(), user.owner.clone(), send);
            let init = session
                .run(background::check_drive_lock(&runtime, takeover))
                .await;
            if init.is_err() || self.access.activate(runtime.service.clone()).is_err() {
                session.drain().await;
                runtime.service.db().pool().close().await;
                return Next::Idle(Some(AuthError::Expired));
            }
            background::spawn_background_services(runtime.clone());
            self.publish(LoginState::Ready {
                runtime: runtime.clone(),
                account: user.account.clone(),
            });
            let end = self.active(provider, &mut user, &runtime, receive).await;
            if matches!(end, End::Quit) && runtime.service.ensure_writable().is_ok() {
                self.publish(LoginState::Closing);
                let _ = timeout(
                    Duration::from_secs(12),
                    session.run(background::run_drive_snapshot_backup(&runtime, "daily")),
                )
                .await;
            }
            self.access.lock();
            self.publish(if matches!(end, End::Restore(_)) {
                LoginState::Opening
            } else {
                LoginState::Closing
            });
            let clear = if matches!(end, End::SignOut | End::Reject(_)) {
                self.vault.clear().await.err()
            } else {
                None
            };
            let paused = runtime.service.pause_workspace().await;
            runtime.service.db().pool().close().await;
            if paused.is_err() {
                tracing::warn!("工作区未能完整释放调研租约");
            }
            match end {
                End::Quit => return Next::Quit,
                End::SignOut => {
                    self.revoke(provider, user.refresh.as_ref()).await;
                    return Next::Idle(clear);
                }
                End::Reject(err) => return Next::Idle(Some(clear.unwrap_or(err))),
                End::Expired => return Next::Idle(Some(AuthError::Expired)),
                End::Restore(staged) => {
                    takeover = staged.takeover;
                    if paused.is_err()
                        || staged
                            .install(&path, &user.owner, self.vault.store.clone())
                            .await
                            .is_err()
                    {
                        return Next::Idle(Some(AuthError::Workspace));
                    }
                }
            }
        }
    }

    async fn active(
        &mut self,
        provider: &Provider,
        user: &mut Verified,
        runtime: &AppRuntime,
        mut restores: mpsc::Receiver<Staged>,
    ) -> End {
        let session = runtime.service.session();
        let mut delay = refresh_delay(user);
        loop {
            tokio::select! {
                biased;
                msg=self.rx.recv()=>match msg {
                    Some(Command::Quit)|None=>return End::Quit,
                    Some(Command::SignOut)=>return End::SignOut,
                    _=>continue,
                },
                _=session.ended()=>return End::Expired,
                Some(staged)=restores.recv()=>return End::Restore(staged),
                _=sleep(delay), if user.refresh.is_some()=>{}
            }
            let Some(saved) = user.refresh.as_ref() else {
                continue;
            };
            // A single owner task serializes refresh, keyring rotation and sign-out.
            let refreshed = tokio::select! {
                biased;
                msg=self.rx.recv()=>match msg{
                    Some(Command::Quit)|None=>return End::Quit,
                    Some(Command::SignOut)=>return End::SignOut,
                    _=>continue,
                },
                _=session.ended()=>return End::Expired,
                result=provider.refresh(saved)=>result,
            };
            match refreshed {
                Ok(Renewal::Verified(fresh)) if fresh.owner == user.owner => {
                    if let Err(err) = self.vault.save(fresh.refresh.as_ref(), false).await {
                        return End::Reject(err);
                    }
                    if session.renew(fresh.expires).is_err() {
                        return End::Expired;
                    }
                    if fresh.account != user.account {
                        self.changes.send_if_modified(|state| {
                            if let LoginState::Ready { account, .. } = state {
                                account.clone_from(&fresh.account);
                                return true;
                            }
                            false
                        });
                    }
                    *user = fresh;
                    delay = refresh_delay(user);
                }
                Ok(Renewal::Verified(_)) => return End::Reject(AuthError::Invalid),
                Ok(Renewal::AwaitingProfile(grant)) => {
                    // Keep only the next recovery credential. The current
                    // session still ends at its last verified deadline.
                    if let Err(err) = self.vault.save(Some(&grant), false).await {
                        return End::Reject(err);
                    }
                    user.refresh = Some(grant);
                    delay = Duration::from_secs(10);
                }
                Err(AuthError::Network) => delay = Duration::from_secs(10),
                Err(err) => return End::Reject(err),
            }
        }
    }
}

fn workspace_error(err: CoreError) -> AuthError {
    match err {
        CoreError::OwnerMismatch => AuthError::Mismatch,
        CoreError::Internal(_) => AuthError::Keyring,
        _ => AuthError::Workspace,
    }
}

fn refresh_delay(user: &Verified) -> Duration {
    let remaining = (user.expires - Utc::now()).to_std().unwrap_or_default();
    remaining.saturating_sub((remaining / 4).min(Duration::from_secs(90)))
}
