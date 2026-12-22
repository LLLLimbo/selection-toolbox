use ozon_sel_core::{
    credentials::generate_random_token,
    error::{CoreError, CoreResult},
    integrations::{Assistant, Connectors},
    service::AppService,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, RwLock},
};
use subtle::ConstantTimeEq;

struct Active {
    service: AppService,
    links: Arc<Connectors>,
    tickets: BTreeMap<Assistant, String>,
}

/// An unbound transport, old ticket, or another account's connector can
/// never resolve a business service. Tickets rotate on every activation.
#[derive(Default, Clone)]
pub struct McpAccess(Arc<RwLock<Option<Active>>>);

impl McpAccess {
    pub fn activate(&self, service: AppService, links: Arc<Connectors>) -> CoreResult<()> {
        let mut slot = self.0.write().map_err(|_| CoreError::AuthRequired)?;
        service.session().check()?;
        if slot.is_some() {
            return Err(CoreError::Conflict("已有活动工作区".into()));
        }
        let tickets = Assistant::ALL
            .into_iter()
            .map(|a| (a, generate_random_token(48)))
            .collect();
        *slot = Some(Active {
            service,
            links,
            tickets,
        });
        Ok(())
    }

    pub fn lock(&self) {
        if let Ok(mut slot) = self.0.write() {
            if let Some(active) = slot.take() {
                active.service.session().revoke();
            }
        }
    }

    fn verified<T>(
        &self,
        caller: &str,
        id: &str,
        proof: &str,
        f: impl FnOnce(&AppService, &str) -> CoreResult<T>,
    ) -> CoreResult<T> {
        let assistant = Assistant::from_caller(caller).ok_or(CoreError::AuthRequired)?;
        let guard = self.0.read().map_err(|_| CoreError::AuthRequired)?;
        let active = guard.as_ref().ok_or(CoreError::AuthRequired)?;
        active.service.session().check()?;
        active.links.verify(assistant, id, proof)?;
        f(&active.service, &active.tickets[&assistant])
    }

    pub(crate) fn bind(&self, caller: &str, id: &str, proof: &str) -> CoreResult<String> {
        self.verified(caller, id, proof, |_, ticket| Ok(ticket.to_owned()))
    }

    pub(crate) fn admit(
        &self,
        caller: &str,
        id: &str,
        proof: &str,
        ticket: &str,
    ) -> CoreResult<AppService> {
        self.verified(caller, id, proof, |service, expected| {
            if !bool::from(expected.as_bytes().ct_eq(ticket.as_bytes())) {
                return Err(CoreError::AuthRequired);
            }
            Ok(service.clone())
        })
    }
}
