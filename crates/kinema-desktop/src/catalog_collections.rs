//! Collections: named sets of titles the user filled, and the titles removed
//! from Continue watching. Every change commits with its transaction.
use super::*;
use kinema_core::library::{
    CollectionId, CollectionKey, collection_name, reserved_collection_name, same_collection_name,
};

/// Bounds one page read and one delete; far above real use.
const MAX_COLLECTIONS: usize = 200;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Collection {
    pub id: i64,
    pub key: CollectionKey,
    /// Custom collections only.
    pub name: Option<String>,
    pub created_at: i64,
    pub count: usize,
}

/// Membership of one title.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Collected {
    pub key: CollectionKey,
    pub added_at: i64,
}

/// Fixture membership: only in the Watchlist, since `added_at`.
#[cfg(any(test, feature = "ui-probe"))]
pub(crate) fn watchlisted(added_at: Option<i64>) -> Vec<Collected> {
    added_at
        .map(|added_at| Collected {
            key: CollectionKey::Watchlist,
            added_at,
        })
        .into_iter()
        .collect()
}

/// Everything needed to put a deleted collection back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DeletedCollection {
    pub id: CollectionId,
    pub name: String,
    pub created_at: i64,
    /// By external identity where there is one: rows may merge meanwhile.
    pub items: Vec<(TitleRef, i64)>,
}

pub(super) fn key_of(id: i64, builtin: Option<&str>) -> Result<CollectionKey, CatalogError> {
    match builtin {
        Some("watchlist") => Ok(CollectionKey::Watchlist),
        Some("favorites") => Ok(CollectionKey::Favorites),
        Some(_) => Err(CatalogError::InvalidCache),
        None => CollectionId::new(id)
            .map(CollectionKey::Custom)
            .ok_or(CatalogError::InvalidCache),
    }
}

/// Built-ins first, then the user's own by creation.
pub(super) fn all(tx: &Transaction<'_>) -> Result<Vec<Collection>, CatalogError> {
    let mut stmt = tx.prepare(
        "SELECT c.id,c.builtin,c.name,c.created_at,(SELECT count(*) FROM collection_items i WHERE i.collection_id=c.id)
         FROM collections c ORDER BY c.builtin IS NULL,CASE c.builtin WHEN 'watchlist' THEN 0 ELSE 1 END,c.created_at,c.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, u32>(4)?,
        ))
    })?;
    rows.map(|row| {
        let (id, builtin, name, created_at, count) = row?;
        Ok(Collection {
            id,
            key: key_of(id, builtin.as_deref())?,
            name,
            created_at,
            count: count as usize,
        })
    })
    .collect()
}

pub(super) fn row_id(tx: &Transaction<'_>, key: CollectionKey) -> Result<i64, CatalogError> {
    let found = match key {
        CollectionKey::Watchlist => tx.query_row(
            "SELECT id FROM collections WHERE builtin='watchlist'",
            [],
            |r| r.get(0),
        ),
        CollectionKey::Favorites => tx.query_row(
            "SELECT id FROM collections WHERE builtin='favorites'",
            [],
            |r| r.get(0),
        ),
        CollectionKey::Custom(id) => tx.query_row(
            "SELECT id FROM collections WHERE id=?1 AND builtin IS NULL",
            [id.get()],
            |r| r.get(0),
        ),
    };
    found.optional()?.ok_or(CatalogError::MissingCollection)
}

/// Adds or removes a title; returns when it had been added before.
pub(super) fn set(
    tx: &Transaction<'_>,
    title: i64,
    key: CollectionKey,
    saved: bool,
    added_at: i64,
) -> Result<Option<i64>, CatalogError> {
    let collection = row_id(tx, key)?;
    let previous = tx
        .query_row(
            "SELECT added_at FROM collection_items WHERE collection_id=?1 AND title_id=?2",
            [collection, title],
            |r| r.get(0),
        )
        .optional()?;
    if saved {
        tx.execute(
            "INSERT INTO collection_items(collection_id,title_id,added_at) VALUES (?1,?2,?3) ON CONFLICT(collection_id,title_id) DO NOTHING",
            [collection, title, added_at],
        )?;
    } else {
        tx.execute(
            "DELETE FROM collection_items WHERE collection_id=?1 AND title_id=?2",
            [collection, title],
        )?;
    }
    Ok(previous)
}

/// The clean form of `input`, unless another collection already has that name.
fn free_name(
    tx: &Transaction<'_>,
    input: &str,
    except: Option<CollectionId>,
) -> Result<String, CatalogError> {
    let name = collection_name(input).ok_or(CatalogError::InvalidCollectionName)?;
    let taken = all(tx)?.iter().any(|collection| {
        (except.is_none() || collection.key.custom() != except)
            && collection
                .name
                .as_deref()
                .is_some_and(|taken| same_collection_name(taken, &name))
    });
    if taken || reserved_collection_name(&name) {
        return Err(CatalogError::CollectionExists);
    }
    Ok(name)
}

pub(super) fn create(
    tx: &Transaction<'_>,
    name: &str,
    now: i64,
) -> Result<CollectionId, CatalogError> {
    if all(tx)?.len() >= MAX_COLLECTIONS {
        return Err(CatalogError::TooManyCollections);
    }
    let name = free_name(tx, name, None)?;
    tx.execute(
        "INSERT INTO collections(name,created_at) VALUES (?1,?2)",
        params![name, now],
    )?;
    CollectionId::new(tx.last_insert_rowid()).ok_or(CatalogError::Storage)
}

pub(super) fn rename(
    tx: &Transaction<'_>,
    id: CollectionId,
    name: &str,
) -> Result<(), CatalogError> {
    let row = row_id(tx, CollectionKey::Custom(id))?;
    let name = free_name(tx, name, Some(id))?;
    tx.execute(
        "UPDATE collections SET name=?2 WHERE id=?1",
        params![row, name],
    )?;
    Ok(())
}

pub(super) fn delete(
    tx: &Transaction<'_>,
    id: CollectionId,
) -> Result<DeletedCollection, CatalogError> {
    let row = row_id(tx, CollectionKey::Custom(id))?;
    let (name, created_at) = tx.query_row(
        "SELECT name,created_at FROM collections WHERE id=?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut stmt = tx.prepare(
        "SELECT i.title_id,i.added_at,t.kind,x.namespace,x.external_id FROM collection_items i
         JOIN titles t ON t.id=i.title_id
         LEFT JOIN title_identifiers x ON x.title_id=i.title_id
          AND x.namespace=(SELECT min(namespace) FROM title_identifiers WHERE title_id=i.title_id)
         WHERE i.collection_id=?1 ORDER BY i.title_id",
    )?;
    let items = stmt
        .query_map([row], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?
        .map(|item| {
            let (title, added_at, kind, namespace, external_id) = item?;
            let reference = match namespace.zip(external_id) {
                Some((namespace, external_id)) => TitleRef::External {
                    kind: super::kind_of(&kind)?,
                    identifier: ExternalIdentifier {
                        namespace,
                        external_id,
                    },
                },
                None => TitleRef::Canonical(TitleId::new(title).ok_or(CatalogError::InvalidCache)?),
            };
            Ok((reference, added_at))
        })
        .collect::<Result<_, CatalogError>>()?;
    tx.execute("DELETE FROM collection_items WHERE collection_id=?1", [row])?;
    tx.execute("DELETE FROM collections WHERE id=?1", [row])?;
    Ok(DeletedCollection {
        id,
        name,
        created_at,
        items,
    })
}

/// Undo of a delete. The collection keeps its ID unless that was reused.
pub(super) fn restore(
    tx: &Transaction<'_>,
    deleted: &DeletedCollection,
) -> Result<CollectionId, CatalogError> {
    let name = free_name(tx, &deleted.name, None)?;
    tx.execute(
        "INSERT INTO collections(id,name,created_at) VALUES ((SELECT ?1 WHERE NOT EXISTS(SELECT 1 FROM collections WHERE id=?1)),?2,?3)",
        params![deleted.id.get(), name, deleted.created_at],
    )?;
    let id = CollectionId::new(tx.last_insert_rowid()).ok_or(CatalogError::Storage)?;
    for (title, added_at) in &deleted.items {
        set(
            tx,
            title_id(tx, title)?,
            CollectionKey::Custom(id),
            true,
            *added_at,
        )?;
    }
    Ok(id)
}

pub(super) fn set_hidden(
    tx: &Transaction<'_>,
    title: i64,
    hidden: bool,
) -> Result<(), CatalogError> {
    if hidden {
        // Later than all activity, so only newer activity brings it back.
        let now = mutation_time(tx)?;
        tx.execute(
            "INSERT INTO continue_hidden(title_id,hidden_at) VALUES (?1,?2) ON CONFLICT(title_id) DO UPDATE SET hidden_at=excluded.hidden_at",
            [title, now],
        )?;
    } else {
        tx.execute("DELETE FROM continue_hidden WHERE title_id=?1", [title])?;
    }
    Ok(())
}
