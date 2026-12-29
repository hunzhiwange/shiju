use super::{PostgresSessionStore, Result};
use crate::store::{
    collaboration::{HISTORY, HistoryQuery},
    scope_params,
};

impl PostgresSessionStore {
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
