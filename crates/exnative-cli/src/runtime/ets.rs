use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TableHandle {
    Reference(u64),
    Named(&'static str),
}

#[derive(Clone, Copy)]
pub enum Protection {
    Private,
    Protected,
    Public,
}

#[derive(Debug, Eq, PartialEq)]
pub enum TableError {
    NameTaken,
    InvalidObject,
    UnknownTable,
    Access,
    SystemLimit,
}

pub(super) struct Tables<K, V> {
    entries: BTreeMap<u64, OwnedTable<K, V>>,
    names: BTreeMap<&'static str, u64>,
    owners: BTreeMap<u64, BTreeSet<u64>>,
}

pub(super) struct OwnedTable<K, V> {
    name: &'static str,
    owner: u64,
    handle: TableHandle,
    protection: Protection,
    data: Table<K, V>,
}

pub(super) struct NewTable {
    pub keypos: usize,
    pub identity: u64,
    pub owner: u64,
    pub name: &'static str,
    pub named: bool,
    pub kind: TableKind,
    pub protection: Protection,
}

impl<K: Ord, V: PartialEq> Tables<K, V> {
    pub(super) fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            names: BTreeMap::new(),
            owners: BTreeMap::new(),
        }
    }

    pub(super) fn create(&mut self, new: NewTable) -> Result<TableHandle, TableError> {
        assert!(
            !self.entries.contains_key(&new.identity),
            "table identity reused"
        );
        let handle = if new.named {
            let name = new.name;
            if self.names.contains_key(name) {
                return Err(TableError::NameTaken);
            }
            self.names.insert(name, new.identity);
            TableHandle::Named(name)
        } else {
            TableHandle::Reference(new.identity)
        };
        self.entries.insert(
            new.identity,
            OwnedTable {
                name: new.name,
                handle,
                owner: new.owner,
                protection: new.protection,
                data: Table::new(new.kind, new.keypos),
            },
        );
        self.owners
            .entry(new.owner)
            .or_default()
            .insert(new.identity);
        Ok(handle)
    }

    pub(super) fn read(
        &self,
        handle: TableHandle,
        caller: u64,
    ) -> Result<&Table<K, V>, TableError> {
        let id = self.identity(handle)?;
        let table = &self.entries[&id];
        if caller != table.owner && matches!(table.protection, Protection::Private) {
            return Err(TableError::Access);
        }
        Ok(&table.data)
    }

    pub(super) fn write(
        &mut self,
        handle: TableHandle,
        caller: u64,
    ) -> Result<&mut Table<K, V>, TableError> {
        let id = self.writable_id(handle, caller)?;
        Ok(&mut self.entries.get_mut(&id).expect("table resolved by identity").data)
    }

    fn writable_id(&self, handle: TableHandle, caller: u64) -> Result<u64, TableError> {
        let id = self.identity(handle)?;
        let table = &self.entries[&id];
        if caller != table.owner && !matches!(table.protection, Protection::Public) {
            return Err(TableError::Access);
        }
        Ok(id)
    }

    pub(super) fn delete(
        &mut self,
        handle: TableHandle,
        caller: u64,
    ) -> Result<OwnedTable<K, V>, TableError> {
        let id = self.writable_id(handle, caller)?;
        let owner = self.entries[&id].owner;
        let owned = self.owners.get_mut(&owner).expect("live table has an owner");
        owned.remove(&id);
        if owned.is_empty() {
            self.owners.remove(&owner);
        }
        Ok(self.detach(id))
    }

    fn detach(&mut self, id: u64) -> OwnedTable<K, V> {
        let table = self.entries.remove(&id).expect("owned table exists");
        if let TableHandle::Named(name) = table.handle {
            self.names.remove(name);
        }
        table
    }

    pub(super) fn remove_owner(&mut self, owner: u64) -> Vec<OwnedTable<K, V>> {
        let Some(identities) = self.owners.remove(&owner) else {
            return Vec::new();
        };
        identities.into_iter().map(|id| self.detach(id)).collect()
    }

    pub(super) fn info(&self, handle: TableHandle) -> Option<(u64, usize, usize, &'static str)> {
        let identity = self.identity(handle).ok()?;
        let table = &self.entries[&identity];
        Some((table.owner, table.data.len(), table.data.keypos, table.name))
    }

    fn identity(&self, handle: TableHandle) -> Result<u64, TableError> {
        match handle {
            TableHandle::Reference(identity) if self.entries.contains_key(&identity) => {
                Ok(identity)
            }
            TableHandle::Named(name) => self
                .names
                .get(name)
                .copied()
                .ok_or(TableError::UnknownTable),
            TableHandle::Reference(_) => Err(TableError::UnknownTable),
        }
    }
}

pub type TableKeyOrder = fn(&[u8], &[u8]) -> std::cmp::Ordering;

#[derive(Clone, Copy)]
pub enum TableKind {
    Set,
    OrderedSet(TableKeyOrder),
    Bag,
    DuplicateBag,
}

pub(super) struct Table<K, V> {
    pub(super) keypos: usize,
    kind: TableKind,
    keys: BTreeMap<K, Vec<V>>,
    object_count: usize,
}

impl<K: Ord, V: PartialEq> Table<K, V> {
    fn new(kind: TableKind, keypos: usize) -> Self {
        Self {
            kind,
            keypos,
            keys: BTreeMap::new(),
            object_count: 0,
        }
    }

    pub(super) fn insert(&mut self, key: K, object: V) {
        let objects = self.keys.entry(key).or_default();
        if matches!(self.kind, TableKind::Set | TableKind::OrderedSet(_)) {
            if let Some(previous) = objects.first_mut() {
                *previous = object;
                return;
            }
        }
        if matches!(self.kind, TableKind::Bag) && objects.contains(&object) {
            return;
        }
        objects.push(object);
        self.object_count += 1;
    }

    pub(super) fn insert_new(&mut self, rows: Vec<(K, V)>) -> bool {
        // The whole batch succeeds or fails under the table owner's lock.
        if rows.iter().any(|(key, _)| self.keys.contains_key(key)) {
            return false;
        }
        for (key, object) in rows {
            self.insert(key, object);
        }
        true
    }

    pub(super) fn lookup<Q: Ord + ?Sized>(&self, key: &Q) -> &[V]
    where
        K: Borrow<Q>,
    {
        self.keys.get(key).map_or(&[], Vec::as_slice)
    }

    pub(super) fn take<Q: Ord + ?Sized>(&mut self, key: &Q) -> Vec<V>
    where
        K: Borrow<Q>,
    {
        let objects = self.keys.remove(key).unwrap_or_default();
        self.object_count -= objects.len();
        objects
    }

    pub(super) fn delete_object(&mut self, key: &K, object: &V) {
        self.delete_matching(key, |entry| entry == object);
    }

    pub(super) fn delete_matching<Q: Ord + ?Sized>(&mut self, key: &Q, matches: impl Fn(&V) -> bool)
    where
        K: Borrow<Q>,
    {
        if let Some(objects) = self.keys.get_mut(key) {
            let old_count = objects.len();
            objects.retain(|entry| !matches(entry));
            self.object_count -= old_count - objects.len();
            if objects.is_empty() {
                self.keys.remove(key);
            }
        }
    }

    pub(super) fn len(&self) -> usize {
        self.object_count
    }

    pub(super) fn kind(&self) -> TableKind {
        self.kind
    }

    pub(super) fn objects(&self) -> impl Iterator<Item = &V> {
        self.keys.values().flatten()
    }

    pub(super) fn delete_matches(&mut self, matches: impl Fn(&V) -> bool) -> usize {
        let mut removed = 0;
        self.keys.retain(|_, rows| {
            let count = rows.len();
            rows.retain(|row| !matches(row));
            removed += count - rows.len();
            !rows.is_empty()
        });
        self.object_count -= removed;
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::{NewTable, Protection, Table, TableError, TableHandle, TableKind, Tables};

    fn spec(identity: u64, name: Option<&'static str>, protection: Protection) -> NewTable {
        NewTable {
            identity,
            name: name.unwrap_or("anonymous"),
            named: name.is_some(),
            owner: 1,
            keypos: 1,
            kind: TableKind::Set,
            protection,
        }
    }

    #[test]
    fn public_delete_does_not_remove_a_reused_name_on_owner_exit() {
        let mut tables = Tables::<u8, u8>::new();
        let handle = tables.create(spec(1, Some("items"), Protection::Public)).unwrap();
        let private = tables.create(spec(2, None, Protection::Private)).unwrap();
        assert!(matches!(tables.delete(private, 2), Err(TableError::Access)));
        tables.delete(handle, 2).unwrap();
        assert!(matches!(tables.delete(handle, 1), Err(TableError::UnknownTable)));
        let mut replacement = spec(3, Some("items"), Protection::Protected);
        replacement.owner = 2;
        tables.create(replacement).unwrap();
        assert_eq!(tables.remove_owner(1).len(), 1);
        assert_eq!(tables.info(handle), Some((2, 0, 1, "items")));
        tables.delete(handle, 2).unwrap();
        assert!(tables.owners.is_empty());
    }

    #[test]
    fn anonymous_tables_keep_their_name_without_registering_it() {
        let mut tables = Tables::<u8, u8>::new();
        let first = tables.create(spec(1, None, Protection::Private)).unwrap();
        let second = tables.create(spec(2, None, Protection::Private)).unwrap();
        assert_ne!(first, second);
        assert_eq!(tables.info(first), Some((1, 0, 1, "anonymous")));
        assert_eq!(tables.info(TableHandle::Named("anonymous")), None);
    }

    #[test]
    fn table_access_and_name_lifetime_follow_the_owner() {
        let mut tables = Tables::new();
        let named = tables
            .create(spec(1, Some("registry"), Protection::Protected))
            .unwrap();
        let private = tables.create(spec(2, None, Protection::Private)).unwrap();
        let public = tables.create(spec(3, None, Protection::Public)).unwrap();
        assert_eq!(
            tables.create(spec(4, Some("registry"), Protection::Public)),
            Err(TableError::NameTaken)
        );
        tables.write(named, 1).unwrap().insert("key", 12);
        assert_eq!(tables.read(named, 2).unwrap().lookup(&"key"), [12]);
        assert!(matches!(tables.write(named, 2), Err(TableError::Access)));
        assert!(matches!(tables.read(private, 2), Err(TableError::Access)));
        tables.write(public, 2).unwrap().insert("key", 13);
        assert_eq!(tables.read(public, 2).unwrap().lookup(&"key"), [13]);

        assert_eq!(tables.remove_owner(1).len(), 3);
        assert!(matches!(
            tables.read(named, 1),
            Err(TableError::UnknownTable)
        ));
        assert!(matches!(
            tables.read(private, 1),
            Err(TableError::UnknownTable)
        ));
        assert_eq!(
            tables.create(spec(5, Some("registry"), Protection::Public)),
            Ok(TableHandle::Named("registry"))
        );
        assert_eq!(tables.read(named, 2).unwrap().len(), 0);
    }

    #[test]
    fn set_replaces_objects_and_checks_the_entire_insert_new_batch() {
        let mut table = Table::new(TableKind::Set, 1);
        table.insert("reserved", 1);
        table.insert("reserved", 2);
        assert_eq!(table.lookup(&"reserved"), [2]);
        assert_eq!(table.len(), 1);

        assert!(!table.insert_new(vec![("fresh", 3), ("reserved", 4)]));
        assert!(table.lookup(&"fresh").is_empty());
        assert_eq!(table.lookup(&"reserved"), [2]);
        assert!(table.insert_new(vec![("fresh", 3)]));
        assert_eq!(table.take(&"reserved"), [2]);
        assert!(table.take(&"reserved").is_empty());
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn bags_preserve_order_and_remove_all_exact_duplicates() {
        for (kind, expected) in [
            (TableKind::Bag, &[4, 2, 8][..]),
            (TableKind::DuplicateBag, &[4, 2, 4, 8][..]),
        ] {
            let mut table = Table::new(kind, 1);
            for value in [4, 2, 4, 8] {
                table.insert("key", value);
            }
            assert_eq!(table.lookup(&"key"), expected);
            assert_eq!(table.len(), expected.len());
            table.delete_object(&"key", &4);
            assert_eq!(table.lookup(&"key"), [2, 8]);
            assert_eq!(table.len(), 2);
            assert_eq!(table.take(&"key"), [2, 8]);
            assert_eq!(table.len(), 0);
            assert!(table.insert_new(vec![("key", 6)]));
        }
    }
}
