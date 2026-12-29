use super::{PostgresSessionStore, Result};
use crate::store::{
    collaboration::{HISTORY, HistoryQuery},
    scope_params,
};

impl PostgresSessionStore {
    pub(in crate::store) fn recent_collaboration_events(
        &self,
        scope: &super::ProjectScope,
        principal: &str,
        run_id: &str,
        seq: i64,
    ) -> Result<Vec<String>> {
        let (p, c, u, j) = scope_params(scope);
        self.database
            .connect_postgres()?
            .query(
                crate::store::collaboration::RECENT_EVENTS,
                &[&p, &c, &u, &j, &principal, &run_id, &seq],
            )?
            .into_iter()
            .map(|row| Ok(row.try_get(0)?))
            .collect()
    }

    pub(in crate::store) fn collaboration_history(
        &self,
        q: &HistoryQuery<'_>,
    ) -> Result<Vec<String>> {
        let (platform, company, user, project) = scope_params(q.scope);
        self.database
            .connect_postgres()?
            .query(
                HISTORY,
                &[
                    &platform,
                    &company,
                    &user,
                    &project,
                    &q.principal,
                    &q.session,
                    &q.message,
                    &q.run,
                    &q.before,
                    &q.before_id,
                    &q.limit,
                ],
            )?
            .into_iter()
            .map(|row| Ok(row.try_get(0)?))
            .collect()
    }
}

impl PostgresSessionStore {
    pub(in crate::store) fn collaboration_transaction<T>(
        &self,
        operation: impl FnOnce(&mut crate::store::collaboration::WriteTransaction<'_, '_>) -> Result<T>,
    ) -> Result<T> {
        let mut client = self.database.connect_postgres()?;
        let mut tx = client.transaction()?;
        let result =
            operation(&mut crate::store::collaboration::WriteTransaction::Postgres(&mut tx))?;
        tx.commit()?;
        Ok(result)
    }
}
