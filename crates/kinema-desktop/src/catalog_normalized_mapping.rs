//! Retained TMDB → IMDb mappings for Browse cards.
//!
//! TMDB list endpoints carry no IMDb ID, so a TMDB Discover card cannot be
//! enriched by IMDb (Cinemeta) until its mapping is known. A title's mapping is
//! *settled* when an IMDb identifier is retained, or when a successful TMDB
//! resource that states external IDs (`external_ids` or the title details) has
//! been fetched for it. Settled titles never cause another lookup; only an
//! explicit details refresh observes TMDB again.
use super::normalized::*;
use super::*;
use crate::catalog_worker::ImdbMapping;
use kinema_core::catalog_normalized::{ExternalIdentifier, Quality, TitleObservation};
use rusqlite::Transaction;

/// Most TMDB titles in one mapping batch (the visible-card cap).
pub(crate) const MAP_BATCH: usize = 20;

fn tmdb_identifier(id: u64) -> ExternalIdentifier {
    ExternalIdentifier {
        namespace: "tmdb".into(),
        external_id: id.to_string(),
    }
}

/// Successful TMDB resources whose answer includes the title's external IDs.
fn mapping_resources(kind: MediaKind, id: u64) -> Result<[String; 2], CatalogError> {
    Ok([
        crate::tmdb::external_ids_identity(kind, id),
        crate::tmdb::cache_query_identity(&crate::tmdb::TmdbQuery::Details { kind, id })
            .map_err(CatalogError::Tmdb)?,
    ])
}

/// `Some(mapping)` when the title's mapping is settled, `None` when unknown.
/// A title that is not stored at all is unknown, too.
fn settled(
    tx: &Transaction<'_>,
    kind: MediaKind,
    id: u64,
) -> Result<Option<(i64, Option<ImdbId>)>, CatalogError> {
    let Some(title) = title_id(tx, kind, "tmdb", &id.to_string())? else {
        return Ok(None);
    };
    let imdb: Option<String> = tx
        .query_row(
            "SELECT external_id FROM title_identifiers WHERE title_id=?1 AND namespace='imdb'",
            params![title],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(imdb) = imdb {
        let imdb = ImdbId::new(imdb).map_err(|_| CatalogError::InvalidCache)?;
        return Ok(Some((title, Some(imdb))));
    }
    let [external, details] = mapping_resources(kind, id)?;
    let answered: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM metadata_fetches WHERE title_id=?1 AND provider='tmdb' AND resource_key IN (?2,?3) AND locale='en-US' AND fetched_at IS NOT NULL)",
        params![title, external, details],
        |r| r.get(0),
    )?;
    Ok(answered.then_some((title, None)))
}

fn validate(tmdb: &[u64]) -> Result<(), CatalogError> {
    if tmdb.is_empty() || tmdb.len() > MAP_BATCH || tmdb.contains(&0) {
        return Err(CatalogError::InvalidMetadata);
    }
    Ok(())
}

impl CatalogService {
    /// Stored TMDB titles of the batch whose IMDb mapping is still unknown.
    pub(super) fn unmapped_tmdb(
        &mut self,
        kind: MediaKind,
        tmdb: &[u64],
    ) -> Result<Vec<u64>, CatalogError> {
        validate(tmdb)?;
        let tx = self.connection.transaction()?;
        let mut pending = Vec::new();
        for &id in tmdb {
            if pending.contains(&id)
                || title_id(&tx, kind, "tmdb", &id.to_string())?.is_none()
                || settled(&tx, kind, id)?.is_some()
            {
                continue;
            }
            pending.push(id);
        }
        Ok(pending)
    }

    /// Retains each answer (an IMDb identifier, or an honest "TMDB has none"),
    /// one transaction per title so a conflict never loses the others, then
    /// returns every settled title of the batch with its canonical card facts.
    pub(super) fn save_imdb_mappings(
        &mut self,
        kind: MediaKind,
        tmdb: &[u64],
        answers: Vec<(u64, Option<ImdbId>)>,
    ) -> Result<Vec<ImdbMapping>, CatalogError> {
        validate(tmdb)?;
        for (id, imdb) in answers {
            if !tmdb.contains(&id) {
                return Err(CatalogError::InvalidResponse);
            }
            self.ensure_active()?;
            match self.save_imdb_mapping(kind, id, imdb.as_ref()) {
                Ok(()) => (),
                Err(CatalogError::Canceled) => return Err(CatalogError::Canceled),
                Err(category) => {
                    tracing::debug!(?category, tmdb_id = id, "TMDB IMDb mapping not retained");
                }
            }
        }
        self.ensure_active()?;
        let tx = self.connection.transaction()?;
        let mut mappings = Vec::new();
        for &id in tmdb {
            if mappings.iter().any(|m: &ImdbMapping| m.tmdb == id) {
                continue;
            }
            let Some((title, imdb)) = settled(&tx, kind, id)? else {
                continue;
            };
            let record = Self::title_record(&tx, title)?;
            mappings.push(ImdbMapping {
                tmdb: id,
                imdb,
                display: Self::display_facts(&record),
            });
        }
        Ok(mappings)
    }

    fn save_imdb_mapping(
        &mut self,
        kind: MediaKind,
        id: u64,
        imdb: Option<&ImdbId>,
    ) -> Result<(), CatalogError> {
        let (_, time) = super::metadata::timestamp_now()?;
        let priority = self.provider_priority.clone();
        let cancellation = self.cancellation.clone();
        let resource = crate::tmdb::external_ids_identity(kind, id);
        let tx = self.connection.transaction()?;
        if title_id(&tx, kind, "tmdb", &id.to_string())?.is_none() {
            // Only titles already shown are mapped; never create one here.
            return Ok(());
        }
        let mut observation = TitleObservation {
            kind,
            identifiers: vec![tmdb_identifier(id)],
            fields: vec![],
            ratings: vec![],
        };
        if let Some(imdb) = imdb {
            observation.identifiers.push(ExternalIdentifier {
                namespace: "imdb".into(),
                external_id: imdb.as_str().into(),
            });
        }
        // An explicit TMDB-stated IMDb ID may prove two local rows are one title;
        // `resolve_title` reconciles them or fails on any contradiction.
        let title = resolve_title(&tx, &observation, time, &priority)?;
        let fetch_id = fetch(
            &tx,
            Target::Title(title),
            "tmdb",
            &resource,
            Quality::Summary,
            imdb.is_none(),
            time,
        )?;
        // The TMDB identifier is already retained; only the new IMDb one is written.
        for identifier in observation.identifiers.iter().skip(1) {
            super::normalized::identifier(
                &tx,
                Target::Title(title),
                Some(kind),
                identifier,
                fetch_id,
                time,
            )?;
        }
        check_cancellation(cancellation.as_deref())?;
        tx.commit()?;
        Ok(())
    }
}
